//! What has been happening, in a Crown plaque at the top left under the
//! resources: citizens and militia trained or lost, buildings finished or
//! destroyed, a workplace's first load of its resource, cities founded,
//! research done and ages reached. Each line fades after a while.
//!
//! Presentation only: the client tells what happened by comparing each new
//! snapshot with the last one it looked at, for the local player. Lines age
//! only while the match runs (a local match paused, they wait), and the log
//! is cleared out of a match.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, Color32};
use shared::{BuildingType, EntityId, EntityType, PlayerId, ResourceBundle, WorldSnapshot};

use super::theme::{self, palette};
use crate::cities::CityNames;
use crate::session::SimSession;
use crate::settings::Settings;
use crate::sound::{Cue, Told};

/// The most lines shown at once.
const LINES: usize = 6;
/// Seconds a line stays before it is gone.
const SHOWN: f32 = 14.0;
/// Seconds it takes to fade at the end.
const FADE: f32 = 3.0;
/// Goals and pins take this much of the right edge, including their inset.
pub(super) use super::goals_panel::RIGHT_RESERVE;
/// Open ground left of that column for the reconnect warning.
const WARNING_CHANNEL: f32 = 216.0;
/// Widest the plaque grows, so a wide monitor keeps it under the resources.
const LOG_MAX: f32 = 372.0;

/// What kind of thing happened: it picks the line's colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happening {
    /// A city of the player's own, its town center finished.
    Founded,
    Built,
    Trained,
    Gain,
    Research,
    Loss,
    /// Something the game did by itself, said in passing (an autosave).
    Note,
}

impl Happening {
    fn color(self) -> Color32 {
        match self {
            Happening::Founded | Happening::Built => palette::GOLD_BRIGHT,
            Happening::Trained => palette::PARCHMENT,
            Happening::Gain => palette::BONUS,
            Happening::Research => palette::KNOWLEDGE,
            Happening::Loss => palette::DANGER,
            Happening::Note => palette::PARCHMENT_DIM,
        }
    }

    /// What it sounds like, wherever the camera is. Research and ages have
    /// their chimes, and a loss in battle has been heard already.
    fn cue(self) -> Option<Cue> {
        match self {
            Happening::Founded => Some(Cue::Founded),
            Happening::Built => Some(Cue::Built),
            Happening::Trained => Some(Cue::Trained),
            _ => None,
        }
    }

    /// Diamond on the line: losses read first, notes stay quiet.
    fn mark(self) -> f32 {
        match self {
            Happening::Loss => 3.1,
            Happening::Note => 2.0,
            _ => 2.6,
        }
    }
}

/// Outer width of the plaque. It stays left of the goals column, and on a
/// roomy window it also leaves a channel for the reconnect warning.
pub(super) fn column_width(screen_width: f32) -> f32 {
    let clear = (screen_width - RIGHT_RESERVE - 10.0).max(0.0);
    let beside = (screen_width - RIGHT_RESERVE - WARNING_CHANNEL - 12.0).max(0.0);
    let width = beside.min(LOG_MAX).min(clear);
    if width >= 96.0 {
        width
    } else {
        clear.min(168.0)
    }
}

/// First line to draw so the newest lines fit in `budget`. A single line
/// that is itself too tall is still returned; the caller skips it.
fn visible_from(heights: &[f32], spacing: f32, budget: f32) -> usize {
    let mut used = 0.0;
    let mut start = heights.len();
    for (index, height) in heights.iter().enumerate().rev() {
        let step = if start == heights.len() {
            *height
        } else {
            *height + spacing
        };
        if start != heights.len() && used + step > budget {
            break;
        }
        used += step;
        start = index;
    }
    start
}

/// What the log last saw of the local player's things.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// Units, by id, with their type.
    units: HashMap<EntityId, EntityType>,
    /// Buildings, by id: their type, and whether they were finished.
    buildings: HashMap<EntityId, (BuildingType, bool)>,
    techs: Vec<String>,
    age: String,
    /// What they had in store.
    stock: ResourceBundle,
    /// The rare resources they held.
    rares: Vec<shared::Rare>,
    /// Everything they had taken as loot.
    looted: ResourceBundle,
    /// Units and buildings someone else holds: one that passes between
    /// players (a captured city) was taken, not built, trained or
    /// destroyed.
    others: HashSet<EntityId>,
    /// They resigned: everything of theirs left the map, and none of it
    /// was destroyed or lost.
    resigned: bool,
}

impl Seen {
    /// `player`'s things in `snapshot`.
    pub fn of(snapshot: &WorldSnapshot, player: PlayerId) -> Self {
        let mut seen = Seen::default();
        for entity in &snapshot.entities {
            if entity.owner != Some(player) {
                if !matches!(entity.entity_type, EntityType::ResourceNode(_)) {
                    seen.others.insert(entity.id);
                }
                continue;
            }
            match entity.entity_type {
                EntityType::Unit(_) => {
                    seen.units.insert(entity.id, entity.entity_type);
                }
                // A wall goes up a piece at a time: no line for each.
                EntityType::Building(building) if building.is_wall() => {}
                EntityType::Building(building) => {
                    seen.buildings
                        .insert(entity.id, (building, entity.construction.is_none()));
                }
                EntityType::ResourceNode(_) => {}
            }
        }
        if let Some(me) = snapshot.players.iter().find(|p| p.id == player) {
            seen.techs = me.researched_techs.clone();
            seen.age = me.current_age.0.clone();
            seen.stock = me.resources;
            seen.rares = me.rares.clone();
            seen.looted = me.looted;
            seen.resigned = me.resigned;
        }
        seen
    }
}

/// How to name things in the log lines.
pub struct Names<'a> {
    pub unit: &'a dyn Fn(shared::UnitType) -> String,
    pub building: &'a dyn Fn(BuildingType) -> String,
    /// A finished building's first load: (resource, amount), of which only
    /// what there was room for in store arrives.
    pub first_load: &'a dyn Fn(BuildingType) -> Option<(shared::ResourceType, u32)>,
    pub tech: &'a dyn Fn(&str) -> String,
    pub age: &'a dyn Fn(&str) -> String,
    pub city: &'a dyn Fn(EntityId) -> Option<String>,
    pub rare: &'a dyn Fn(shared::Rare) -> String,
    /// The foundations the player took back.
    pub taken_back: &'a BTreeSet<EntityId>,
}

/// What happened between `before` and `now`, in the order it is logged.
pub fn happenings(before: &Seen, now: &Seen, names: &Names) -> Vec<(String, Happening)> {
    // A resignation takes everything off the map at once: one line for it,
    // not a loss for every unit and building.
    if now.resigned {
        return if before.resigned {
            Vec::new()
        } else {
            vec![("You resigned the match".to_owned(), Happening::Note)]
        };
    }
    let mut out = Vec::new();
    let mut ids: Vec<&EntityId> = now.buildings.keys().collect();
    ids.sort();
    for id in ids {
        let (building, finished) = now.buildings[id];
        let was_finished = before.buildings.get(id).is_some_and(|(_, done)| *done);
        if finished && !was_finished && !before.others.contains(id) {
            match (building, (names.city)(*id)) {
                (BuildingType::TownCenter, Some(city)) => {
                    out.push((format!("{city} founded"), Happening::Founded));
                }
                _ => out.push((
                    format!("{} completed", (names.building)(building)),
                    Happening::Built,
                )),
            }
            // What arrived: the store's rise, up to the load (none at all if
            // the store was full).
            let first_load = (names.first_load)(building).map(|(resource, amount)| {
                let rise = now
                    .stock
                    .get(resource)
                    .saturating_sub(before.stock.get(resource));
                (resource, amount.min(rise))
            });
            if let Some((resource, amount)) = first_load.filter(|&(_, amount)| amount > 0) {
                out.push((
                    format!(
                        "{}: +{amount} {}",
                        (names.building)(building),
                        resource.word()
                    ),
                    Happening::Gain,
                ));
            }
        }
    }
    let mut lost: Vec<(&EntityId, &(BuildingType, bool))> = before
        .buildings
        .iter()
        .filter(|(id, _)| !now.buildings.contains_key(id) && !now.others.contains(id))
        .collect();
    lost.sort_by_key(|(id, _)| **id);
    for (id, (building, finished)) in lost {
        let what = (names.building)(*building);
        out.push(if *finished {
            (format!("{what} destroyed"), Happening::Loss)
        } else if names.taken_back.contains(id) {
            (format!("{what} foundation taken back"), Happening::Note)
        } else {
            (format!("{what} foundation removed"), Happening::Loss)
        });
    }
    let mut ids: Vec<&EntityId> = now.units.keys().collect();
    ids.sort();
    for id in ids {
        let new = !before.units.contains_key(id) && !before.others.contains(id);
        if let (EntityType::Unit(unit), true) = (now.units[id], new) {
            out.push((
                format!("{} trained", (names.unit)(unit)),
                Happening::Trained,
            ));
        }
    }
    let mut gone: Vec<(&EntityId, &EntityType)> = before
        .units
        .iter()
        .filter(|(id, _)| !now.units.contains_key(id) && !now.others.contains(id))
        .collect();
    gone.sort_by_key(|(id, _)| **id);
    for (_, kind) in gone {
        if let EntityType::Unit(unit) = kind {
            out.push((format!("{} lost", (names.unit)(*unit)), Happening::Loss));
        }
    }
    for tech in now.techs.iter().filter(|t| !before.techs.contains(t)) {
        out.push((
            format!("Researched {}", (names.tech)(tech)),
            Happening::Research,
        ));
    }
    for &rare in now.rares.iter().filter(|r| !before.rares.contains(r)) {
        out.push((
            format!("{} held: a merchant camps by it", (names.rare)(rare)),
            Happening::Gain,
        ));
    }
    for &rare in before.rares.iter().filter(|r| !now.rares.contains(r)) {
        out.push((
            format!("{} no longer held", (names.rare)(rare)),
            Happening::Loss,
        ));
    }
    let loot: Vec<String> = shared::ResourceType::ALL
        .into_iter()
        .filter_map(|resource| {
            let rise = now
                .looted
                .get(resource)
                .saturating_sub(before.looted.get(resource));
            (rise > 0).then(|| format!("+{rise} {}", resource.word()))
        })
        .collect();
    if !loot.is_empty() {
        out.push((format!("Loot: {}", loot.join(", ")), Happening::Gain));
    }
    if now.age != before.age && !now.age.is_empty() {
        out.push((
            format!("{} reached", (names.age)(&now.age)),
            Happening::Research,
        ));
    }
    out
}

/// The log: its lines, with when each was added, and what it last saw.
#[derive(Resource, Default)]
pub struct EventLog {
    lines: VecDeque<(String, Happening, f64)>,
    /// The match (seed), tick and things last looked at.
    seen: Option<(u64, u64, Seen)>,
    /// Seconds the match has run while the log watched it: a local match
    /// paused doesn't count, so its lines wait with it.
    clock: f64,
}

impl EventLog {
    /// Compare the next snapshot with nothing: a replay jumped, and what
    /// changed meanwhile is no news. The lines shown stay.
    pub fn start_over(&mut self) {
        self.seen = None;
    }

    /// Add a line that no snapshot tells of: something the game did by
    /// itself, or (`bad`) could not do.
    pub fn note(&mut self, text: impl Into<String>, bad: bool) {
        let kind = if bad {
            Happening::Loss
        } else {
            Happening::Note
        };
        let at = self.clock;
        self.lines.push_back((text.into(), kind, at));
        while self.lines.len() > LINES {
            self.lines.pop_front();
        }
    }

    /// The newest line and whether it is bad news.
    #[cfg(test)]
    pub fn newest(&self) -> Option<(&str, bool)> {
        let (text, kind, _) = self.lines.back()?;
        Some((text, *kind == Happening::Loss))
    }
}

/// Clear the log out of a match.
pub fn reset_event_log(mut log: ResMut<EventLog>) {
    *log = EventLog::default();
}

/// Add a line for whatever happened since the last snapshot looked at.
///
/// By the game's clock, which a stall moves by a moment at most: a match in a
/// background tab stands still, and its lines are there on coming back.
pub fn track_events(
    time: Res<Time>,
    state: Res<State<crate::game_state::GameState>>,
    session: NonSend<SimSession>,
    cities: Res<CityNames>,
    mut log: ResMut<EventLog>,
    mut told: MessageWriter<Told>,
) {
    let paused = *state.get() == crate::game_state::GameState::Paused && !session.remote;
    if !paused {
        log.clock += time.delta_secs_f64();
    }
    let (Some(snapshot), Some(info)) = (session.current.as_ref(), session.info.as_ref()) else {
        return;
    };
    let key = (session.seed, snapshot.tick);
    let last = log.seen.take();
    // Most frames show the snapshot of the one before: nothing to look at.
    if matches!(&last, Some((seed, tick, _)) if (*seed, *tick) == key) {
        log.seen = last;
        return;
    }
    let now = Seen::of(snapshot, session.player);
    let (previous_tick, before) = match last {
        Some((seed, tick, before)) if seed == key.0 && tick < key.1 => (tick, before),
        // A new match: start over.
        _ => {
            log.lines.clear();
            log.seen = Some((key.0, key.1, now));
            return;
        }
    };
    // The player's own units, by the tier they have them at.
    let unit = |unit: shared::UnitType| {
        info.unit_def_of(Some(session.player), unit)
            .map_or_else(|| format!("{unit:?}"), |def| def.name.clone())
    };
    let building = |building: BuildingType| {
        info.building_def(building)
            .map_or_else(|| format!("{building:?}"), |def| def.name.clone())
    };
    let first_load = |building: BuildingType| {
        let work = info.building_def(building)?.work?;
        (work.on_completion > 0).then_some((work.resource, work.on_completion))
    };
    let tech = |id: &str| {
        info.tech_tree()
            .get_tech(id)
            .map_or_else(|| id.to_owned(), |tech| tech.name.clone())
    };
    let age = |id: &str| {
        info.tech_tree()
            .get_age(id)
            .map_or_else(|| id.to_owned(), |age| age.name.clone())
    };
    let city = |id: EntityId| cities.of(id).map(str::to_owned);
    let rare = |rare: shared::Rare| {
        info.rare_def(rare)
            .map_or_else(|| format!("{rare:?}"), |def| def.name.clone())
    };
    let names = Names {
        unit: &unit,
        building: &building,
        first_load: &first_load,
        tech: &tech,
        age: &age,
        city: &city,
        rare: &rare,
        taken_back: &session.feedback.taken_back,
    };
    let at = log.clock;
    for (text, kind) in happenings(&before, &now, &names) {
        log.lines.push_back((text, kind, at));
        told.write_batch(kind.cue().map(Told));
    }
    for text in cache_notices(snapshot, session.player, previous_tick) {
        log.lines.push_back((text, Happening::Gain, at));
    }
    while log.lines.len() > LINES {
        log.lines.pop_front();
    }
    log.seen = Some((key.0, key.1, now));
}

/// A skipped update can span several pickups. Rejoining a match or
/// restoring a save starts from its current tick, with no old notices.
fn cache_notices(
    snapshot: &WorldSnapshot,
    player: PlayerId,
    since: u64,
) -> impl Iterator<Item = String> + '_ {
    snapshot.ruins.iter().filter_map(move |site| {
        let pickup = site.collected_since(player, since)?;
        Some(match (pickup.food, pickup.wood) {
            (0, 0) => "Ancient ruins · Storage full".into(),
            (food, 0) => format!("Ancient ruins · +{food} food"),
            (0, wood) => format!("Ancient ruins · +{wood} wood"),
            (food, wood) => format!("Ancient ruins · +{food} food, +{wood} wood"),
        })
    })
}

/// Show the log's lines under the resources, fading as they age.
pub fn ui_event_log(mut contexts: EguiContexts, settings: Res<Settings>, log: Res<EventLog>) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let now = log.clock;
    let shown: Vec<(&str, Happening, f32)> = log
        .lines
        .iter()
        .filter_map(|(text, kind, at)| {
            let age = (now - at) as f32;
            let alpha = ((SHOWN - age) / FADE).clamp(0.0, 1.0);
            (alpha > 0.0).then_some((text.as_str(), *kind, alpha))
        })
        .collect();
    if shown.is_empty() {
        return;
    }
    let screen = ctx.viewport_rect();
    let top = super::top_bar::height(ctx) + 8.0;
    // Above the command tabs in either HUD, so a short window clips the
    // oldest lines instead of covering the bar.
    let floor = super::hud_bar::bar_layout(screen, &settings).tabs.top() - 8.0;
    let budget = floor - top - 12.0;
    let outer = column_width(screen.width());
    if budget < 14.0 || outer < 72.0 {
        return;
    }
    let strongest = shown
        .iter()
        .map(|(_, _, alpha)| *alpha)
        .fold(0.0_f32, f32::max);
    egui::Area::new(egui::Id::new("event_log"))
        .order(egui::Order::Background)
        .interactable(false)
        // Against the screen's left edge, like the resource bar above it.
        .fixed_pos(pos2(0.0, top))
        .constrain(false)
        .show(ctx, |ui| {
            let limit = egui::Rect::from_min_max(pos2(0.0, top), pos2(outer, floor));
            ui.set_clip_rect(ui.clip_rect().intersect(limit));
            let inner = (outer - 22.0).max(64.0);
            let text_width = (inner - 16.0).max(48.0);
            let mut rows: Vec<(Happening, f32, _)> = shown
                .iter()
                .map(|(text, kind, alpha)| {
                    let color = kind.color().gamma_multiply(*alpha);
                    (*kind, *alpha, line_galley(ui, text, color, text_width))
                })
                .collect();
            let heights: Vec<f32> = rows.iter().map(|(_, _, galley)| galley.size().y).collect();
            let from = visible_from(&heights, 3.0, budget);
            let rows = rows.split_off(from);
            let tall = rows
                .iter()
                .map(|(_, _, galley)| galley.size().y)
                .sum::<f32>()
                + 3.0 * rows.len().saturating_sub(1) as f32;
            if rows.is_empty() || tall > budget + 2.0 {
                return;
            }
            paint_log(ui, inner, strongest, &rows);
        });
}

fn line_galley(
    ui: &egui::Ui,
    text: &str,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: theme::display_font(ui.ctx(), 13.0),
            extra_letter_spacing: 0.35,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: width,
        max_rows: 2,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

fn paint_log(
    ui: &mut egui::Ui,
    inner: f32,
    strongest: f32,
    rows: &[(Happening, f32, std::sync::Arc<egui::Galley>)],
) {
    let ink = theme::with_alpha(palette::INK, (188.0 * strongest) as u8);
    let brass = theme::with_alpha(palette::GOLD_DIM, (220.0 * strongest) as u8);
    let panel = egui::Frame::new()
        .fill(ink)
        .stroke(egui::Stroke::new(1.0, brass))
        .corner_radius(egui::CornerRadius {
            nw: 0,
            sw: 0,
            ne: 3,
            se: 3,
        })
        .inner_margin(egui::Margin {
            left: 12,
            right: 10,
            top: 6,
            bottom: 6,
        })
        .show(ui, |ui| {
            ui.set_width(inner);
            ui.spacing_mut().item_spacing.y = 3.0;
            for (kind, alpha, galley) in rows {
                paint_line(ui, *kind, *alpha, galley);
            }
        });
    let rect = panel.response.rect;
    let gold = theme::with_alpha(palette::GOLD, (200.0 * strongest) as u8);
    let painter = ui.painter();
    painter.hline(
        rect.x_range(),
        rect.top() + 1.0,
        egui::Stroke::new(1.0, gold),
    );
    theme::paint_diamond(painter, rect.right_top() + egui::vec2(-2.0, 2.0), 2.4, gold);
    theme::paint_diamond(
        painter,
        rect.right_bottom() + egui::vec2(-2.0, -2.0),
        2.4,
        gold,
    );
}

fn paint_line(
    ui: &mut egui::Ui,
    kind: Happening,
    alpha: f32,
    galley: &std::sync::Arc<egui::Galley>,
) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), galley.size().y),
        egui::Sense::hover(),
    );
    let painter = ui.painter().with_clip_rect(rect);
    if kind == Happening::Loss {
        painter.rect_filled(
            rect,
            2.0,
            theme::with_alpha(palette::DANGER, (42.0 * alpha) as u8),
        );
    }
    let color = kind.color().gamma_multiply(alpha);
    theme::paint_diamond(
        &painter,
        pos2(rect.left() + 7.0, rect.top() + 8.0),
        kind.mark(),
        color,
    );
    let at = pos2(rect.left() + 16.0, rect.top());
    painter.galley_with_override_text_color(
        at + egui::vec2(0.0, 1.0),
        galley.clone(),
        Color32::from_black_alpha((110.0 * alpha) as u8),
    );
    painter.galley(at, galley.clone(), color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{ResourceType, UnitType};

    /// Nothing was taken back.
    static NONE: BTreeSet<EntityId> = BTreeSet::new();

    fn names_for_tests<'a>() -> Names<'a> {
        Names {
            unit: &|unit| format!("{unit:?}"),
            building: &|building| format!("{building:?}"),
            first_load: &|building| {
                (building == BuildingType::Farm).then_some((ResourceType::Food, 30))
            },
            tech: &|id| format!("tech {id}"),
            age: &|id| format!("age {id}"),
            city: &|id| (id == EntityId::new(1)).then(|| "Moscow".to_owned()),
            rare: &|rare| format!("{rare:?}"),
            taken_back: &NONE,
        }
    }

    #[test]
    fn lines_wait_while_the_game_sleeps_in_a_background_tab() {
        use bevy::time::TimeUpdateStrategy;
        use std::time::Duration;
        let mut session = SimSession::default();
        session.start_skirmish(20, 31, &shared::SkirmishSetup::default());
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(State::new(crate::game_state::GameState::InGame))
            .insert_non_send(session)
            .init_resource::<CityNames>()
            .init_resource::<EventLog>()
            .add_message::<Told>()
            .add_systems(Update, track_events);
        let mut frame = |seconds: f32| {
            let passes = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(seconds));
            app.insert_resource(passes);
            app.update();
            let mut log = app.world_mut().resource_mut::<EventLog>();
            if log.lines.is_empty() {
                log.note("Match autosaved", false);
            }
            (log.clock - log.lines[0].2) as f32
        };
        frame(0.02);
        assert!((frame(0.1) - 0.1).abs() < 1e-3);
        // No frame is drawn for ten minutes, and the match stands still.
        let age = frame(600.0);
        assert!(age < SHOWN - FADE, "gone after {age} seconds");
    }

    #[test]
    fn a_foundation_taken_back_is_no_loss() {
        let site = |id| (id, BuildingType::Farm, false);
        let before = seen(&[], &[site(5), site(6)]);
        let now = seen(&[], &[]);
        let names = Names {
            taken_back: &BTreeSet::from([EntityId::new(6)]),
            ..names_for_tests()
        };
        assert_eq!(
            happenings(&before, &now, &names),
            [
                ("Farm foundation removed".to_owned(), Happening::Loss),
                ("Farm foundation taken back".to_owned(), Happening::Note),
            ]
        );
        // An order that came too late: finished, and brought down later.
        let finished = seen(&[], &[(6, BuildingType::Farm, true)]);
        assert_eq!(
            happenings(&finished, &now, &names),
            [("Farm destroyed".to_owned(), Happening::Loss)]
        );
    }

    fn seen(units: &[(u64, UnitType)], buildings: &[(u64, BuildingType, bool)]) -> Seen {
        Seen {
            units: units
                .iter()
                .map(|&(id, unit)| (EntityId::new(id), EntityType::Unit(unit)))
                .collect(),
            buildings: buildings
                .iter()
                .map(|&(id, building, done)| (EntityId::new(id), (building, done)))
                .collect(),
            techs: Vec::new(),
            age: "dark".to_owned(),
            stock: ResourceBundle::default(),
            rares: Vec::new(),
            looted: ResourceBundle::default(),
            others: Default::default(),
            resigned: false,
        }
    }

    #[test]
    fn ruins_only_report_new_local_gains_and_account_for_full_storage() {
        let mut world = WorldSnapshot::new(8);
        let me = PlayerId(1);
        world.ruins.push(shared::Ruin {
            tile: (1, 8),
            pickup: Some(shared::Pickup {
                player: me,
                tick: 6,
                food: 3,
                wood: 0,
                witnesses: 3,
            }),
        });
        assert_eq!(
            cache_notices(&world, me, 5).next().unwrap(),
            "Ancient ruins · +3 food"
        );
        assert_eq!(cache_notices(&world, me, 6).count(), 0);
        assert_eq!(cache_notices(&world, PlayerId(2), 5).count(), 0);
        world.ruins[0].pickup.as_mut().unwrap().food = 0;
        assert!(cache_notices(&world, me, 5)
            .next()
            .unwrap()
            .contains("Storage full"));
    }

    #[test]
    fn new_loot_is_logged_once() {
        let names = names_for_tests();
        let mut before = seen(&[], &[]);
        before.looted.wood = 40;
        let mut now = before.clone();
        now.looted.wood = 70;
        now.looted.stone = 12;
        assert_eq!(
            happenings(&before, &now, &names),
            vec![("Loot: +30 wood, +12 stone".to_owned(), Happening::Gain)]
        );
        assert!(happenings(&now, &now, &names).is_empty());
    }

    #[test]
    fn a_rare_held_and_lost_is_logged_and_a_wall_piece_is_not() {
        let names = names_for_tests();
        let mut before = seen(&[], &[]);
        let mut now = seen(&[], &[]);
        now.rares = vec![shared::Rare::Salt];
        assert_eq!(
            happenings(&before, &now, &names),
            vec![(
                "Salt held: a merchant camps by it".to_owned(),
                Happening::Gain
            )]
        );
        before.rares = vec![shared::Rare::Salt];
        now.rares.clear();
        assert_eq!(
            happenings(&before, &now, &names),
            vec![("Salt no longer held".to_owned(), Happening::Loss)]
        );
        // Pieces of wall, finished or gone, make no lines.
        let mut snapshot = WorldSnapshot::new(1);
        let mut piece = shared::MapNode {
            id: EntityId::new(7),
            resource: ResourceType::Wood,
            position: [0.0; 3],
        }
        .entity();
        piece.entity_type = EntityType::Building(BuildingType::Wall);
        piece.owner = Some(PlayerId::PLAYER_1);
        snapshot.entities.push(piece);
        assert!(Seen::of(&snapshot, PlayerId::PLAYER_1).buildings.is_empty());
    }

    #[test]
    fn a_resignation_is_one_line_and_no_losses() {
        let names = names_for_tests();
        let before = seen(
            &[(10, UnitType::Citizen), (11, UnitType::Infantry)],
            &[(1, BuildingType::TownCenter, true)],
        );
        let mut now = seen(&[], &[]);
        now.resigned = true;
        let lines: Vec<String> = happenings(&before, &now, &names)
            .into_iter()
            .map(|(text, _)| text)
            .collect();
        assert_eq!(lines, ["You resigned the match"]);
        // Said once.
        assert!(happenings(&now, &now, &names).is_empty());
    }

    #[test]
    fn a_city_changing_hands_is_not_built_or_destroyed() {
        let names = names_for_tests();
        let ids = |ids: &[u64]| ids.iter().map(|&id| EntityId::new(id)).collect();
        // A rival's city with a farm and a scholar becomes ours...
        let mut before = seen(&[(10, UnitType::Citizen)], &[]);
        before.others = ids(&[1, 5, 12]);
        let now = seen(
            &[(10, UnitType::Citizen), (12, UnitType::Scholar)],
            &[
                (1, BuildingType::TownCenter, true),
                (5, BuildingType::Farm, true),
            ],
        );
        assert!(happenings(&before, &now, &names).is_empty());
        // ...and ours becomes a rival's.
        let mut lost = seen(&[(10, UnitType::Citizen)], &[]);
        lost.others = ids(&[1, 5, 12]);
        assert!(happenings(&now, &lost, &names).is_empty());
    }

    #[test]
    fn finished_buildings_trained_units_and_losses_are_logged() {
        let names = names_for_tests();
        let before = seen(
            &[(10, UnitType::Citizen), (11, UnitType::Citizen)],
            &[
                (5, BuildingType::Farm, false),
                (6, BuildingType::Barracks, true),
            ],
        );
        let mut now = seen(
            &[(10, UnitType::Citizen), (12, UnitType::Infantry)],
            &[(5, BuildingType::Farm, true)],
        );
        // The farm's first load arrived in full.
        now.stock.set(ResourceType::Food, 30);
        let lines: Vec<String> = happenings(&before, &now, &names)
            .into_iter()
            .map(|(text, _)| text)
            .collect();
        assert_eq!(
            lines,
            [
                "Farm completed",
                "Farm: +30 food",
                "Barracks destroyed",
                "Infantry trained",
                "Citizen lost",
            ]
        );
        // Nothing changed: nothing logged.
        assert!(happenings(&now, &now, &names).is_empty());
    }

    #[test]
    fn a_first_load_is_logged_as_what_arrived() {
        let names = names_for_tests();
        let mut before = seen(&[], &[(5, BuildingType::Farm, false)]);
        let mut now = seen(&[], &[(5, BuildingType::Farm, true)]);
        let load = |before: &Seen, now: &Seen| -> Vec<String> {
            happenings(before, now, &names)
                .into_iter()
                .filter(|(_, kind)| *kind == Happening::Gain)
                .map(|(text, _)| text)
                .collect()
        };
        // Room for only 12 more food: +12.
        before.stock.set(ResourceType::Food, 488);
        now.stock.set(ResourceType::Food, 500);
        assert_eq!(load(&before, &now), ["Farm: +12 food"]);
        // The store full already: no line about food that never came.
        before.stock.set(ResourceType::Food, 500);
        assert!(load(&before, &now).is_empty());
        // Other food arriving too doesn't make it more than the load.
        before.stock.set(ResourceType::Food, 100);
        now.stock.set(ResourceType::Food, 140);
        assert_eq!(load(&before, &now), ["Farm: +30 food"]);
    }

    #[test]
    fn a_new_city_research_and_a_new_age_are_logged() {
        let names = names_for_tests();
        let before = seen(&[], &[(1, BuildingType::TownCenter, false)]);
        let mut now = seen(&[], &[(1, BuildingType::TownCenter, true)]);
        now.techs = vec!["masonry".to_owned()];
        now.age = "feudal".to_owned();
        let lines: Vec<(String, Happening)> = happenings(&before, &now, &names);
        assert_eq!(
            lines,
            [
                ("Moscow founded".to_owned(), Happening::Founded),
                ("Researched tech masonry".to_owned(), Happening::Research),
                ("age feudal reached".to_owned(), Happening::Research),
            ]
        );
    }

    #[test]
    fn the_plaque_stays_left_of_the_goals_column() {
        for width in [480.0, 640.0, 800.0, 999.0, 1000.0, 1280.0, 1920.0] {
            let log = column_width(width);
            assert!(log <= width - RIGHT_RESERVE - 8.0 + 0.5, "{width} -> {log}");
            assert!(log <= LOG_MAX);
            if width >= 800.0 {
                assert!(log >= 200.0, "{width} -> {log}");
            }
        }
    }

    #[test]
    fn a_short_window_keeps_the_newest_lines() {
        assert_eq!(visible_from(&[20.0, 20.0, 20.0], 4.0, 44.0), 1);
        assert_eq!(visible_from(&[20.0, 20.0, 20.0], 4.0, 200.0), 0);
        assert_eq!(visible_from(&[40.0], 4.0, 10.0), 0);
        assert_eq!(visible_from(&[], 4.0, 40.0), 0);
    }
}
