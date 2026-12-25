//! The match HUD over a real town, for reviewing the lower panels.
//!
//!   `cargo run -p client -- --dev-capture hud_citizen+library+army out.png 1440x757`
//!
//! Plays a match between computer opponents to ROE_CAPTURE_TICK (default
//! 12 minutes), gives one of them a few orders of a player's, and looks at
//! that moment through its eyes. Each subject named in the scene is selected
//! in turn and photographed: `out_citizen.png`, `out_library.png` and so on.
//!
//! A subject is a unit or a building by its name in the code (`Library`,
//! `library` and `town_center` all do) or one of the groups in [`select`].
//! ROE_HUD=classic, ROE_UI=1.5 and ROE_PANELS=1.2,0.85 set the layout, the
//! interface size and the sizes of the command and selection panels.
//! ROE_POINTER=x,y rests the pointer on a point of the interface, after
//! ROE_CLICKS=x,y;x,y has clicked some. ROE_GIFT=800 gives that much of
//! everything every minute, for a look at a later age, and ROE_GROUPS=1 puts
//! the army and the citizens in the first two control groups.
//! ROE_OPPONENTS=7 fills the map with players (two of them otherwise).
//!
//! Two subjects are screens instead: `end` is the end-of-match screen, and
//! `borders` the map opened from it, at the match's end or, as `borders-60`,
//! that many hundredths of the way there.

use bevy_egui::egui;
use shared::{
    BuildingType, EntityId, EntitySnapshot, EntityType, GameCommand, PlayerId, ResourceBundle,
    ResourceType, TechId, UnitType, WorldSnapshot,
};

/// The opponent whose eyes the match is seen through.
pub(crate) const VIEWER: PlayerId = PlayerId::PLAYER_2;

/// Minutes of play before the shot, unless ROE_CAPTURE_TICK says otherwise.
const MINUTES: u64 = 12;
/// The orders given at the end get this long to show.
const SETTLE_SECONDS: u64 = 8;

/// Whether `scene` is played in a real match, and seen through an opponent's
/// eyes.
pub(crate) fn in_a_match(scene: &str) -> bool {
    scene.starts_with("hud_") || scene.starts_with("air_")
}

/// What a `hud_` scene photographs, in order, or an `air_` one.
pub(super) fn subjects(scene: &str) -> Option<Vec<&str>> {
    let list: Vec<&str> = scene
        .strip_prefix("hud_")
        .or_else(|| scene.strip_prefix("air_"))?
        .split('+')
        .filter(|subject| !subject.is_empty())
        .collect();
    (!list.is_empty()).then_some(list)
}

/// `subject` without where the pointer is ([`pointer`]).
pub(super) fn named(subject: &str) -> &str {
    subject.split('@').next().unwrap_or(subject)
}

/// How many computer opponents play the match, the viewer's empire among
/// them.
pub(super) fn opponents() -> u8 {
    number("ROE_OPPONENTS").map_or(2, |count| count as u8)
}

/// The player's own choices don't belong in a review picture.
pub(super) fn settings() -> crate::settings::Settings {
    let mut settings = crate::settings::Settings {
        check_for_updates: false,
        share_usage: false,
        match_history: false,
        // The afternoon, whatever minute the match is at.
        day_night_cycle: false,
        ..Default::default()
    };
    if std::env::var("ROE_HUD").is_ok_and(|hud| hud == "classic") {
        settings.hud_layout = crate::settings::HudLayout::Classic;
    }
    if let Some(scale) = number("ROE_UI") {
        settings.ui_scale = scale;
    }
    if let Some((commands, selection)) = pair("ROE_PANELS") {
        settings.command_panel_size = commands;
        settings.selection_panel_size = selection;
    }
    settings
}

/// What the pointer does in the `frame`th frame of a shot of `subject`, in
/// the interface's points: the clicks one after the other, then its rest. An
/// `@x,y;x,y` after the subject says so for that one alone, its last point
/// being the rest.
pub(super) fn pointer(subject: &str, frame: usize) -> Vec<egui::Event> {
    const EACH: usize = 6;
    let points = |text: &str| text.split(';').filter_map(point).collect::<Vec<_>>();
    let (clicks, rest) = match subject.split_once('@') {
        Some((_, own)) => {
            let mut clicks = points(own);
            let rest = clicks.pop();
            (clicks, rest)
        }
        None => {
            let clicks = points(&std::env::var("ROE_CLICKS").unwrap_or_default());
            (clicks, pair("ROE_POINTER"))
        }
    };
    let event = |(x, y): (f32, f32), pressed: Option<bool>| {
        let pos = egui::pos2(x, y);
        pressed.map_or(egui::Event::PointerMoved(pos), |pressed| {
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }
        })
    };
    let Some(&at) = clicks.get(frame / EACH) else {
        // Once there it keeps still, or no tooltip would come up.
        let arriving = frame / EACH == clicks.len();
        // One left from the picture before goes away.
        let rest = rest.or(clicks.last().copied());
        let rest = rest.map_or(egui::Event::PointerGone, |at| event(at, None));
        return arriving.then_some(rest).into_iter().collect();
    };
    let mut events = vec![event(at, None)];
    match frame % EACH {
        2 => events.push(event(at, Some(true))),
        3 => events.push(event(at, Some(false))),
        _ => {}
    }
    events
}

/// The control groups to show tabs for.
pub(super) fn groups(world: &WorldSnapshot) -> Vec<Vec<EntityId>> {
    if std::env::var_os("ROE_GROUPS").is_none() {
        return Vec::new();
    }
    ["army", "citizens"].map(|who| select(who, world)).into()
}

fn number(name: &str) -> Option<f32> {
    std::env::var(name).ok()?.parse().ok()
}

fn pair(name: &str) -> Option<(f32, f32)> {
    point(&std::env::var(name).ok()?)
}

fn point(text: &str) -> Option<(f32, f32)> {
    let (a, b) = text.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// Which of the match's last screens `subject` is, if it is one, and for
/// the map how far along, 0..1.
pub(super) fn last_screen(subject: &str) -> Option<Option<f64>> {
    match subject.split_once('-') {
        None if subject == "end" => Some(None),
        None if subject == "borders" => Some(Some(1.)),
        Some(("borders", percent)) => Some(Some(percent.parse::<f64>().ok()? / 100.)),
        _ => None,
    }
}

/// Play the match to its moment. The opponents play it as they would any
/// other; only the last few seconds hold orders of ours. `look` is shown the
/// match every few seconds of it.
pub(crate) fn play(runtime: &mut sim::SimRuntime, mut look: impl FnMut(&WorldSnapshot)) {
    let rate = u64::from(runtime.tick_rate());
    let end = std::env::var("ROE_CAPTURE_TICK")
        .ok()
        .and_then(|tick| tick.parse().ok())
        .unwrap_or(MINUTES * 60 * rate);
    let settle = (SETTLE_SECONDS * rate).min(end);
    let gift = number("ROE_GIFT").map(|each| {
        let mut resources = ResourceBundle::ZERO;
        for resource in ResourceType::ALL {
            resources.set(resource, each as u32);
        }
        GameCommand::GrantResources { resources }
    });
    for tick in 0..end - settle {
        if tick % (60 * rate) == 0 {
            runtime.enqueue_for_next_tick(VIEWER, 0, gift.iter().cloned().collect());
        }
        runtime.step();
        if tick % (5 * rate) == 0 {
            runtime.capture_snapshot();
            runtime.get_snapshot().into_iter().for_each(&mut look);
        }
    }
    runtime.capture_snapshot();
    if let Some(world) = runtime.get_snapshot().cloned() {
        let orders = orders(&world, runtime.tech_tree());
        runtime.enqueue_for_next_tick(VIEWER, 0, orders);
    }
    for _ in 0..settle {
        runtime.step();
    }
    runtime.capture_snapshot();
}

/// What a player might have ordered just now: two things to research, a few
/// citizens and a few soldiers. The sim refuses what they can't pay for.
fn orders(world: &WorldSnapshot, tree: &sim::TechTree) -> Vec<GameCommand> {
    let mut orders = Vec::new();
    let Some(player) = world.players.iter().find(|p| p.id == VIEWER) else {
        return orders;
    };
    let building = |kind| {
        own(world)
            .find(|e| e.entity_type == EntityType::Building(kind) && e.construction.is_none())
            .map(|e| e.id)
    };
    if let Some(library) = building(BuildingType::Library) {
        let known = &player.researched_techs;
        orders.extend(
            tree.techs
                .iter()
                .filter(|tech| tech.researched_at == BuildingType::Library)
                .filter(|tech| !known.contains(&tech.id))
                .filter(|tech| {
                    tree.locked_because(&tech.id, &player.current_age.0, known)
                        .is_none()
                })
                .take(2)
                .map(|tech| GameCommand::ResearchTech {
                    building: library,
                    tech_id: TechId::new(tech.id.clone()),
                }),
        );
    }
    for (kind, unit) in [
        (BuildingType::TownCenter, UnitType::Citizen),
        (BuildingType::Barracks, UnitType::Infantry),
        (BuildingType::Barracks, UnitType::Archer),
    ] {
        if let Some(building) = building(kind) {
            orders.extend((0..2).map(|_| GameCommand::QueueUnit {
                building,
                unit_type: unit,
            }));
        }
    }
    orders
}

fn own(world: &WorldSnapshot) -> impl Iterator<Item = &EntitySnapshot> {
    world.entities.iter().filter(|e| e.owner == Some(VIEWER))
}

/// What `subject` selects: nothing for one the match doesn't have.
pub(super) fn select(subject: &str, world: &WorldSnapshot) -> Vec<EntityId> {
    let ids = |found: Vec<&EntitySnapshot>| found.into_iter().map(|e| e.id).collect::<Vec<_>>();
    let soldier = |e: &&EntitySnapshot| match e.entity_type {
        EntityType::Unit(unit) => unit.is_military_or_scout() && e.inside.is_none(),
        EntityType::Building(_) | EntityType::ResourceNode(_) => false,
    };
    match named(subject) {
        "none" => Vec::new(),
        "army" => ids(own(world).filter(soldier).take(40).collect()),
        "squad" => ids(own(world).filter(soldier).take(6).collect()),
        "citizens" => ids(own(world)
            .filter(|e| e.entity_type == EntityType::Unit(UnitType::Citizen))
            .take(12)
            .collect()),
        "rival" => ids(rivals(world)
            .filter(|e| matches!(e.entity_type, EntityType::Unit(unit) if unit.is_military()))
            .take(1)
            .collect()),
        "rival_city" => ids(rivals(world)
            .filter(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter))
            .take(1)
            .collect()),
        "foundation" => ids(own(world)
            .filter(|e| e.construction.is_some())
            .take(1)
            .collect()),
        name => {
            let wanted = plain(name);
            let of_kind = || {
                own(world).filter(|e| match e.entity_type {
                    EntityType::Unit(unit) => plain(&format!("{unit:?}")) == wanted,
                    EntityType::Building(kind) => plain(&format!("{kind:?}")) == wanted,
                    EntityType::ResourceNode(_) => false,
                })
            };
            // One that is busy says more than one that isn't.
            let busy = |e: &&EntitySnapshot| {
                let queue = e.production_queue.as_ref();
                queue.is_some_and(|queue| !queue.items.is_empty()) || e.trade.is_some()
            };
            let standing = |e: &&EntitySnapshot| e.construction.is_none() && e.inside.is_none();
            of_kind()
                .filter(standing)
                .find(busy)
                .or_else(|| of_kind().find(standing))
                .or_else(|| of_kind().next())
                .map(|e| e.id)
                .into_iter()
                .collect()
        }
    }
}

fn rivals(world: &WorldSnapshot) -> impl Iterator<Item = &EntitySnapshot> {
    world
        .entities
        .iter()
        .filter(|e| e.owner.is_some_and(|o| o != VIEWER && !o.is_neutral()))
}

/// "town_center" and "TownCenter" as one word.
fn plain(name: &str) -> String {
    name.replace('_', "").to_lowercase()
}

/// Look at the middle of what is selected, or at the town with nothing
/// selected, kept above the panels.
pub(super) fn focus(selected: &[EntityId], world: &WorldSnapshot) -> (f32, f32) {
    let picked: Vec<&EntitySnapshot> = world
        .entities
        .iter()
        .filter(|e| selected.contains(&e.id))
        .collect();
    let town = own(world)
        .find(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter))
        .into_iter()
        .collect();
    let shown: Vec<&EntitySnapshot> = if picked.is_empty() { town } else { picked };
    let n = shown.len().max(1) as f32;
    let sum = shown
        .iter()
        .fold((0., 0.), |(x, z), e| (x + e.position[0], z + e.position[2]));
    // Both axes point up the screen, so this lifts the subject.
    (sum.0 / n - 1.5, sum.1 / n - 1.5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_capture::{scene_piece, scene_player};

    #[test]
    fn a_hud_scene_lists_its_subjects() {
        assert_eq!(subjects("hud_city+army"), Some(vec!["city", "army"]));
        assert_eq!(subjects("hud_"), None);
        assert_eq!(subjects("streets"), None);
    }

    #[test]
    fn subjects_are_the_viewers_own_unless_they_ask_for_a_rival() {
        let mut world = WorldSnapshot::new(1);
        world.players.push(scene_player(VIEWER, "classical_age"));
        let rival = PlayerId::PLAYER_1;
        for (i, (owner, kind)) in [
            (rival, EntityType::Building(BuildingType::TownCenter)),
            (VIEWER, EntityType::Building(BuildingType::TownCenter)),
            (rival, EntityType::Unit(UnitType::Infantry)),
            (VIEWER, EntityType::Unit(UnitType::Infantry)),
            (VIEWER, EntityType::Unit(UnitType::Citizen)),
        ]
        .into_iter()
        .enumerate()
        {
            let id = EntityId(i as u64 + 1);
            world.entities.push(scene_piece(id, owner, kind, 0., 0.));
        }
        for (subject, want) in [
            ("town_center", 2),
            ("TownCenter", 2),
            ("army", 4),
            ("citizen", 5),
            ("rival", 3),
            ("rival_city", 1),
        ] {
            assert_eq!(select(subject, &world), vec![EntityId(want)], "{subject}");
        }
        assert!(select("none", &world).is_empty());
        assert!(select("castle", &world).is_empty());
    }
}
