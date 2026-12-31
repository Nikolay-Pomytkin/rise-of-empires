use protocol::feedback::{
    self, CameraView, Context, GameContext, MenuContext, MenuMode, Mode, Receipt, Report,
    SelectedEntity,
};
use shared::EntityType;

use crate::fog::FogOfWar;
use crate::game_state::GameSetupData;
use crate::http::{self, Method, Outcome, Pending, Request};
use crate::session::SimSession;

pub(in crate::ui) struct View<'a> {
    pub setup: &'a GameSetupData,
    pub selected: &'a [shared::EntityId],
    pub camera: Option<CameraView>,
}

fn platform() -> String {
    if cfg!(target_arch = "wasm32") {
        "web"
    } else {
        std::env::consts::OS
    }
    .to_owned()
}

pub(super) fn menu_context(mode: MenuMode) -> Context {
    Context::Menu(MenuContext {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        protocol_version: protocol::PROTOCOL_VERSION,
        platform: platform(),
        mode,
    })
}

impl<'a> View<'a> {
    pub fn new(
        setup: &'a GameSetupData,
        selected: &'a [shared::EntityId],
        camera: Option<(&bevy::prelude::Transform, &crate::camera::CameraState)>,
    ) -> Self {
        Self {
            setup,
            selected,
            camera: camera.map(|(transform, state)| CameraView {
                grid: crate::iso::screen_to_grid(transform.translation.truncate()).to_array(),
                zoom: state.zoom,
            }),
        }
    }

    pub(super) fn capture(
        &self,
        session: &SimSession,
        fog: Option<&FogOfWar>,
    ) -> Option<GameContext> {
        if session.remote || session.watching() {
            return None;
        }
        let info = session.info.as_ref()?;
        let snapshot = session.current.as_ref()?;
        let player = snapshot.players.iter().find(|p| p.id == session.player)?;
        let setup = info.setup();
        let selected = self
            .selected
            .iter()
            .take(feedback::MAX_SELECTION)
            .filter_map(|&id| {
                let (kind, owner, position, health, construction) = if let Ok(index) = snapshot
                    .entities
                    .binary_search_by_key(&id, |entity| entity.id)
                {
                    let entity = &snapshot.entities[index];
                    if entity.inside.is_some() {
                        return None;
                    }
                    (
                        entity.entity_type,
                        entity.owner,
                        entity.position,
                        entity.health,
                        entity.construction,
                    )
                } else {
                    let node = info.node(id)?;
                    (
                        EntityType::ResourceNode(node.resource),
                        None,
                        node.position,
                        None,
                        None,
                    )
                };
                let [x, _, z] = position;
                let visible = owner == Some(session.player)
                    || fog.is_some_and(|fog| fog.shows(session.player, owner, x, z));
                visible.then_some(SelectedEntity {
                    id,
                    kind,
                    owner,
                    grid: [x, z],
                    health,
                    construction,
                })
            })
            .collect();

        Some(GameContext {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            protocol_version: protocol::PROTOCOL_VERSION,
            platform: platform(),
            mode: if self.setup.tutorial {
                Mode::Tutorial
            } else if session.loaded {
                Mode::Loaded
            } else if self.setup.quick_battle {
                Mode::QuickBattle
            } else {
                Mode::Skirmish
            },
            seed: session.seed,
            map: setup.map,
            opening: setup.opening,
            opponents: setup.ai_count(),
            difficulty: setup.difficulty,
            victory: setup.victory,
            requirements: setup.requirements,
            goals: setup.goals,
            tick: snapshot.tick,
            tick_rate: session.tick_rate,
            age: player.current_age.0.clone(),
            ruler: player.ruler.clone(),
            resources: player.resources,
            population: player.population,
            population_cap: player.population_cap,
            camera: self.camera,
            selected,
        })
    }
}

/// Keep the exact request for a manual retry, even if the reply was lost
/// after the server saved the report or the player has since changed matches.
pub(in crate::ui) struct Delivery {
    id: String,
    request: Request,
    pending: Option<Pending>,
}

impl Delivery {
    pub fn new(
        message: String,
        view: Option<View<'_>>,
        session: &SimSession,
        fog: Option<&FogOfWar>,
    ) -> Result<Self, &'static str> {
        let context = view
            .and_then(|view| view.capture(session, fog))
            .ok_or("Feedback needs an active single-player match.")?;
        Self::prepare(message, Context::Match(context), None)
    }

    pub(super) fn prepare(
        message: String,
        context: Context,
        screenshot: Option<String>,
    ) -> Result<Self, &'static str> {
        let url = crate::account::api_url(feedback::PATH)
            .ok_or("This build has no feedback server address.")?;
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(|_| "Could not create a feedback report ID.")?;
        let id = format!("{:032x}", u128::from_be_bytes(random));
        let report = Report {
            id: id.clone(),
            message,
            context,
            screenshot,
        };
        report.validate()?;
        let json = serde_json::to_string(&report)
            .map_err(|_| "Could not prepare feedback for sending.")?;
        if json.len()
            > feedback::MAX_METADATA_BYTES + report.screenshot.as_ref().map_or(0, String::len)
        {
            return Err("This feedback report is too large to send.");
        }
        Ok(Self {
            id,
            request: Request {
                method: Method::Post,
                url,
                bearer: None,
                json: Some(json),
            },
            pending: None,
        })
    }

    pub fn sending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn send(&mut self) {
        self.pending = Some(http::send(self.request.clone()));
    }

    pub fn poll(&mut self) -> Option<Result<&str, String>> {
        let result = self.pending.as_ref()?.take()?;
        self.pending = None;
        Some(confirmed(result, &self.id).map(|()| self.id.as_str()))
    }
}

fn confirmed(outcome: Outcome, id: &str) -> Result<(), String> {
    let answer = outcome?;
    match answer.status {
        200 if answer
            .json::<Receipt>()
            .is_some_and(|receipt| receipt.id == id) =>
        {
            Ok(())
        }
        200..=299 => Err("The server didn't confirm this report.".to_owned()),
        404 | 405 => Err("This server doesn't accept feedback yet.".to_owned()),
        413 => Err("This server refused the report size. Try sending without an image.".to_owned()),
        _ => Err(answer.refusal().message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{Answer, UNREACHABLE};

    #[test]
    fn captures_only_bounded_single_player_context_and_retries_the_original_request() {
        let mut session = SimSession::default();
        let setup = GameSetupData::default();
        session.start_skirmish(20, 17, &setup.skirmish_setup());
        let camera = Some(CameraView {
            grid: [12.0, -3.0],
            zoom: 1.25,
        });
        let snapshot = session.current.as_ref().unwrap();
        let local = snapshot
            .entities
            .iter()
            .find(|e| e.owner == Some(session.player))
            .unwrap()
            .id;
        let hidden = snapshot
            .entities
            .iter()
            .find(|e| e.owner.is_some_and(|owner| owner != session.player))
            .unwrap()
            .id;
        let mut selected = vec![hidden];
        selected.extend(std::iter::repeat_n(local, feedback::MAX_SELECTION + 2));
        let view = || View {
            setup: &setup,
            selected: &selected,
            camera,
        };
        let mut delivery = Delivery::new(
            "Keep the Rally marker".to_owned(),
            Some(view()),
            &session,
            None,
        )
        .unwrap();
        let original = delivery.request.clone();
        assert_eq!(original.method, Method::Post);
        assert!(original.bearer.is_none());
        let stored: Report = serde_json::from_str(original.json.as_ref().unwrap()).unwrap();
        assert_eq!(stored.message, "Keep the Rally marker");
        assert!(!original.json.as_ref().unwrap().contains("screenshot"));
        let Context::Match(context) = stored.context else {
            panic!("expected a match")
        };
        assert_eq!(context.seed, 17);
        assert_eq!(context.tick, snapshot.tick);
        assert_eq!(context.camera, camera);
        assert_eq!(context.selected.len(), feedback::MAX_SELECTION - 1);
        assert!(context.selected.iter().all(|entry| entry.id == local));

        delivery.pending = Some(Pending::failed(UNREACHABLE));
        assert_eq!(delivery.poll(), Some(Err(UNREACHABLE.to_owned())));
        assert!(!delivery.sending());
        delivery.send();
        assert!(delivery.sending());
        assert_eq!(delivery.request, original);

        session.remote = true;
        assert!(view().capture(&session, None).is_none());
    }

    #[test]
    fn menu_can_send_without_a_match_or_identity_and_retries_the_approved_attachment() {
        let mut delivery = Delivery::prepare(
            "Improve menu contrast".into(),
            menu_context(MenuMode::MainMenu),
            Some("AAEC".into()),
        )
        .unwrap();
        let original = delivery.request.clone();
        assert!(original.bearer.is_none());
        let json: serde_json::Value =
            serde_json::from_str(original.json.as_ref().unwrap()).unwrap();
        assert_eq!(json["context"]["mode"], "main_menu");
        assert_eq!(json["context"].as_object().unwrap().len(), 4);
        assert_eq!(json["screenshot"], "AAEC");
        assert_eq!(json.as_object().unwrap().len(), 4);
        delivery.pending = Some(Pending::failed(UNREACHABLE));
        assert!(delivery.poll().unwrap().is_err());
        delivery.send();
        assert_eq!(delivery.request, original);
        assert_eq!(json["id"], delivery.id);
    }

    #[test]
    fn a_matching_receipt_is_required_to_show_saved() {
        let id = "ad8f1ee4793b414abaea546ba3095390";
        let answer = |status, id: &str| {
            Ok(Answer {
                status,
                body: serde_json::to_vec(&Receipt { id: id.to_owned() }).unwrap(),
            })
        };
        assert_eq!(confirmed(answer(200, id), id), Ok(()));
        assert!(confirmed(answer(200, "another-report"), id).is_err());
        assert!(confirmed(answer(204, id), id).is_err());
        assert!(confirmed(answer(503, id), id).is_err());
        assert!(confirmed(Err(UNREACHABLE.to_owned()), id).is_err());
    }
}
