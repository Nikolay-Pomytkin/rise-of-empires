//! Freeze the player's highlights at the outcome, even if the match goes on.
//! The banner uses the same sheet, paintings and controls as the tutorial.
use bevy::prelude::{Handle, Image};
use bevy_egui::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Stroke, TextureId, Ui};
use protocol::history::MatchId;
use shared::{PlayerId, PlayerStatus, VictoryCondition};

use super::{ending_words, Ending};
use crate::session::{MatchRoster, SimSession};
use crate::ui::{
    guide_card::{self, MUTED, PALE, TEXT},
    land_race,
    main_menu::Scene,
    play_menu::frame,
    theme::{self, palette},
    top_bar,
};

pub(super) struct Report {
    pub outcome: Ending,
    pub title: &'static str,
    pub reason: String,
    pub stats: [(&'static str, String); 4],
    pub painting: Option<Handle<Image>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Watch,
    Leave,
    /// How the borders moved ([`super::borders`]).
    Map,
    Results(MatchId),
}

impl Report {
    pub fn new(
        outcome: Ending,
        session: &SimSession,
        roster: &MatchRoster,
        me: PlayerId,
        by_wonders: Option<PlayerId>,
    ) -> Self {
        let info = session.info.as_ref();
        let players = session
            .current
            .as_ref()
            .map_or(&[][..], |s| s.players.as_slice());
        let mine = players.iter().find(|p| p.id == me);
        let resigned = mine.is_some_and(|p| p.resigned);
        let (title, mut reason) =
            ending_words(outcome, by_wonders, resigned, |id| roster.empire_name(id));
        // A territory game can also end with one player left standing.
        // Never credit the land unless its countdown is what won.
        if info.is_some_and(|i| i.victory() == VictoryCondition::Territory)
            && !(outcome == Ending::Defeat && resigned)
        {
            if let Some(by_land) = land_race::won_by_land(players, me, |id| roster.empire_name(id))
            {
                reason = by_land;
            }
        }

        if info.is_some_and(|i| i.victory() == VictoryCondition::Classic)
            && !(outcome == Ending::Defeat && resigned)
        {
            if let Some((id, route)) = players.iter().find_map(|p| Some((p.id, p.classic_win()?))) {
                let who = if id == me {
                    "You".to_owned()
                } else {
                    super::capitalised(&roster.empire_name(id))
                };
                let how = match route {
                    VictoryCondition::Territory => "by holding the land lead for three minutes",
                    VictoryCondition::Wonders => "with a three-wonder lead for three minutes",
                    _ => "as the last empire standing",
                };
                reason = format!("{who} won {how}.");
            }
        }

        // Unlike population and cities, these survive defeat and resignation.
        let clock = top_bar::clock_label(session.tick() / u64::from(session.tick_rate.max(1)));
        let age = mine
            .and_then(|p| info?.tech_tree().get_age(&p.current_age.0))
            .map_or("—", |age| &age.name);
        let techs = mine.map_or_else(|| "—".into(), |p| p.researched_techs.len().to_string());
        let last = if info.is_some_and(|info| !info.goals().is_empty()) {
            (
                "Goals reached",
                mine.map_or_else(|| "—".into(), |p| p.goals.len().to_string()),
            )
        } else {
            (
                "Loot taken",
                mine.map_or_else(|| "—".into(), |p| p.looted.total().to_string()),
            )
        };
        Self {
            outcome,
            title,
            reason,
            stats: [
                ("Match time", clock),
                ("Age reached", age.to_owned()),
                ("Technologies", techs),
                last,
            ],
            painting: None,
        }
    }

    pub fn scene(&self) -> Scene {
        match self.outcome {
            Ending::Victory => Scene::Rome,
            Ending::Defeat => Scene::Lantern,
            Ending::Draw | Ending::FinishedDraw | Ending::Finished { .. } => Scene::Harbor,
        }
    }

    // The report freezes the player's stats, but the match can end while
    // the defeat screen is open. Check the live snapshot for this action.
    fn can_watch(&self, session: &SimSession) -> bool {
        let Some(snapshot) = &session.current else {
            return false;
        };
        let playing = snapshot
            .players
            .iter()
            .filter(|p| p.status == PlayerStatus::Playing)
            .count();
        self.outcome == Ending::Defeat && playing >= 2 && !crate::history::decided(snapshot)
    }

    /// Whether the player may look back on everyone's borders: once nobody
    /// still playing could be told of them, if they ever moved.
    fn can_look_back(session: &SimSession) -> bool {
        let over = session
            .current
            .as_ref()
            .is_some_and(crate::history::decided);
        let told = session.info.as_ref().map(|info| info.chronicle());
        (over || !session.remote) && told.is_some_and(|told| told.moved())
    }

    pub fn show(
        &self,
        ctx: &egui::Context,
        sheet: Option<TextureId>,
        picture: Option<TextureId>,
        session: &SimSession,
        entry: Option<MatchId>,
    ) -> Option<Action> {
        let id = egui::Id::new("match_end");
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
                    .constrain(false)
                    .fade_in(false),
            )
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_rgba_unmultiplied(4, 12, 22, 164))
            .show(ctx, |ui| {
                let screen = ctx.content_rect();
                ui.set_min_size(screen.size());
                let layout = Layout::new(screen, session.remote && entry.is_some());
                self.paint(ui, &layout, sheet, picture);
                self.actions(ui, &layout, session, entry, sheet)
            })
            .inner
    }

    fn paint(
        &self,
        ui: &Ui,
        layout: &Layout,
        sheet: Option<TextureId>,
        picture: Option<TextureId>,
    ) {
        let p = ui.painter();
        let s = layout.scale;
        let r = layout.panel;
        let inner = r.shrink2(vec2(INSET * s, 0.));
        let y = r.top() + layout.banner;
        guide_card::frame(p, r, s, sheet);
        let mut banner = r.shrink(2. * s);
        banner.max.y = y;
        if let Some(texture) = picture {
            guide_card::panorama(p, texture, banner, self.scene(), s);
        } else {
            theme::paint_compass_rose(
                p,
                banner.right_center() - vec2(125. * s, 0.),
                banner.height() * 0.4,
                0.,
            );
        }
        theme::paint_diamond(
            p,
            r.center_top() + vec2(0., s),
            6. * s,
            palette::GOLD_BRIGHT,
        );
        let title_color = match self.outcome {
            Ending::Victory => PALE,
            Ending::Defeat => Color32::from_rgb(255, 174, 146),
            Ending::Draw | Ending::FinishedDraw | Ending::Finished { .. } => TEXT,
        };
        let reason = theme::wrapped_galley(
            ui,
            &self.reason,
            FontId::proportional(18. * s),
            TEXT,
            inner.width(),
            usize::MAX,
        );
        let reason_at = pos2(inner.left(), y - 19. * s - reason.size().y);
        let title = theme::display_galley(ui, self.title, 48. * s, 1.5 * s, title_color);
        let title_at = reason_at - vec2(0., 3. * s + title.size().y);
        for (at, text, ink) in [(title_at, title, title_color), (reason_at, reason, TEXT)] {
            p.galley_with_override_text_color(
                at + vec2(0., 2. * s),
                text.clone(),
                Color32::from_black_alpha(190),
            );
            p.galley(at, text, ink);
        }

        let line = Stroke::new(1., palette::GOLD.gamma_multiply(0.36));
        p.hline(inner.x_range(), y, line);
        p.hline(inner.x_range(), y + STATS * s, line);
        let mut left = inner.left();
        // Reserve enough space for "Enlightenment Age".
        for ((label, value), width) in self.stats.iter().zip([125., 202., 147., 146.]) {
            let x = left + width * 0.5 * s;
            let center = pos2(x, y + STATS * 0.5 * s);
            let heading = theme::display_galley(ui, label, 13. * s, 0.6 * s, palette::GOLD_BRIGHT);
            p.galley(
                center - vec2(0., 15. * s) - heading.size() * 0.5,
                heading,
                palette::GOLD_BRIGHT,
            );
            p.text(
                center + vec2(0., 11. * s),
                Align2::CENTER_CENTER,
                value,
                FontId::proportional(19. * s),
                TEXT,
            );
            left += width * s;
            if left < inner.right() - s {
                p.vline(left, y + 20. * s..=y + (STATS - 20.) * s, line);
            }
        }
    }

    fn actions(
        &self,
        ui: &Ui,
        layout: &Layout,
        session: &SimSession,
        entry: Option<MatchId>,
        sheet: Option<TextureId>,
    ) -> Option<Action> {
        let s = layout.scale;
        let r = layout.panel;
        let y = r.top() + layout.banner + (STATS + FOOTER * 0.5) * s;
        let gap = 12. * s;
        let leave = if session.remote {
            "Leave Match"
        } else {
            "Main Menu"
        };
        let map = Self::can_look_back(session);
        let watch = self.can_watch(session);
        let choices: Vec<(&str, Action)> = [
            Some((leave, Action::Leave)),
            map.then_some(("Map", Action::Map)),
            entry.map(|id| ("Results", Action::Results(id))),
            watch.then_some(("Keep Watching", Action::Watch)),
        ]
        .into_iter()
        .flatten()
        .collect();
        // The way on: to watch, else to the results, else out.
        let primary = choices
            .iter()
            .rposition(|(_, action)| *action != Action::Map)
            .unwrap_or(0);
        let count = choices.len() as f32;
        // A lone exit stays centered at the two-button width.
        let columns = count.max(2.);
        let width = (r.width() - 2. * INSET * s - (columns - 1.) * gap) / columns;
        let mut chosen = None;
        for (index, (name, action)) in choices.into_iter().enumerate() {
            let x = r.center().x + (index as f32 - (count - 1.) * 0.5) * (width + gap);
            let rect = Rect::from_center_size(pos2(x, y), vec2(width, 44. * s));
            if frame::action_button(ui, rect, name, sheet, index == primary, true) {
                chosen = Some(action);
            }
            let about = match action {
                Action::Map => "See how the borders moved",
                Action::Results(_) => "Leave the match for its results and graphs",
                Action::Leave | Action::Watch => continue,
            };
            if let Some(response) = ui.ctx().read_response(ui.id().with(name)) {
                response.on_hover_text(about);
            }
        }
        // The server only confirms replay availability in the match record.
        if session.remote && entry.is_some() {
            ui.painter().text(
                r.center_bottom() - vec2(0., 22. * s),
                Align2::CENTER_CENTER,
                "Open Results to watch or download a replay when available.",
                FontId::proportional(14. * s),
                MUTED,
            );
        }
        chosen
    }
}

const INSET: f32 = 28.;
const STATS: f32 = 84.;
const FOOTER: f32 = 86.;

struct Layout {
    panel: Rect,
    scale: f32,
    banner: f32,
}

impl Layout {
    fn new(screen: Rect, replay_note: bool) -> Self {
        let width = 620. + 2. * INSET;
        let fixed = STATS + FOOTER + if replay_note { 28. } else { 0. };
        let available = (screen.height() - 30.).max(1.);
        // Shorten the painting first, then scale everything together.
        let scale = ((screen.width() - 24.) / width)
            .min(available / (fixed + 160.))
            .clamp(0.05, 1.);
        let banner = (available / scale - fixed).clamp(160., 250.);
        let size = vec2(width, banner + fixed) * scale;
        Self {
            panel: Rect::from_center_size(screen.center(), size),
            scale,
            banner: banner * scale,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2};

    use super::super::tests::world;
    use PlayerStatus::{Defeated, Playing, Won};

    #[test]
    fn missile_draw_is_final_even_for_someone_who_was_watching() {
        let mut session = SimSession::default();
        let me = PlayerId(1);
        let draw = PlayerStatus::Draw;
        let snapshot = world(200, &[(me, draw), (PlayerId(2), draw)]);
        assert!(crate::history::decided(&snapshot));
        session.current = Some(snapshot);
        let report = Report::new(Ending::Draw, &session, &MatchRoster::default(), me, None);
        assert_eq!(report.title, "Draw");
        assert!(!report.can_watch(&session));
    }

    #[test]
    fn a_resigned_player_can_only_watch_while_two_rivals_are_still_playing() {
        let me = PlayerId(1);
        let mut session = SimSession::default();
        let mut snapshot = world(
            10,
            &[
                (me, Defeated),
                (PlayerId(2), Playing),
                (PlayerId(3), Playing),
            ],
        );
        snapshot.players[0].resigned = true;
        session.current = Some(snapshot.clone());
        let report = Report::new(Ending::Defeat, &session, &MatchRoster::default(), me, None);
        assert!(report.can_watch(&session));

        // The button must disappear even before a winner is named.
        snapshot.tick += 1;
        snapshot.players[1].status = Defeated;
        session.current = Some(snapshot);
        assert!(!report.can_watch(&session));
    }

    #[test]
    fn the_modal_blocks_map_orders_and_only_retained_matches_have_results() {
        let me = PlayerId(1);
        let rival = PlayerId(2);
        let third = PlayerId(3);
        let id = MatchId(13);
        let leave = Some(Action::Leave);
        let results = Some(Action::Results(id));
        let watch = Some(Action::Watch);
        let over = [(me, Defeated), (rival, Won)];
        let ongoing = [(me, Defeated), (rival, Playing), (third, Playing)];
        for (outcome, players, remote, entry, size, [left, middle, right]) in [
            (
                Ending::Victory,
                &[(me, Won), (rival, Defeated)][..],
                false,
                Some(id),
                vec2(1280., 720.),
                [leave, None, results],
            ),
            (
                Ending::Defeat,
                &over,
                false,
                None,
                vec2(720., 480.),
                [None, leave, None],
            ),
            (
                Ending::Defeat,
                &ongoing,
                true,
                None,
                vec2(600., 400.),
                [leave, None, watch],
            ),
            (
                Ending::Defeat,
                &ongoing,
                false,
                Some(id),
                vec2(720., 480.),
                [leave, results, watch],
            ),
            (
                Ending::Finished { winner: rival },
                &over,
                true,
                Some(id),
                vec2(420., 340.),
                [leave, None, results],
            ),
        ] {
            let mut session = SimSession::default();
            session.current = Some(world(100, players));
            session.remote = remote;
            let report = Report::new(outcome, &session, &MatchRoster::default(), me, None);
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let layout = Layout::new(screen, session.remote && entry.is_some());
            assert!(screen.contains_rect(layout.panel));
            let pass = |events| {
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                });
                let action = report.show(&ctx, None, None, &session, entry);
                let blocked = crate::ui::ui_wants_pointer(&ctx);
                ctx.end_pass().drop_without_applying_deltas();
                (action, blocked)
            };
            pass(vec![]);
            pass(vec![]);
            assert!(crate::ui::blocks_shortcuts(&ctx));
            let y = layout.panel.top() + layout.banner + (STATS + FOOTER / 2.) * layout.scale;
            let x = layout.panel.center().x;
            let offset = 190. * layout.scale;
            for (pos, expected) in [
                (pos2(5., 5.), None),
                (pos2(x - offset, y), left),
                (pos2(x + offset, y), right),
                (pos2(x, y), middle),
            ] {
                let press = |pressed| {
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ]
                };
                pass(vec![Event::PointerMoved(pos)]);
                assert_eq!(pass(press(true)), (None, true));
                assert_eq!(
                    pass(press(false)).0,
                    expected,
                    "{outcome:?} {entry:?} {size:?}"
                );
            }
        }
    }
}
