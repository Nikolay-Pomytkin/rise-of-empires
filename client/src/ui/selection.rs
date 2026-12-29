//! Selection details in the lower HUD, fed by snapshot fields.
//!
//! One selected entity shows its portrait beside its name and health, then a
//! line for each thing worth knowing. Several show a portrait each while they
//! fit, or a tile for each kind with how many there are; clicking one narrows
//! the selection to it.
//!
//! What is shown is laid out before the box is drawn ([`View`]), so in Crown
//! the box is just tall enough for it.

use std::sync::Arc;

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{pos2, vec2, Align2, Color32, FontId, Galley, Rect, Stroke};
use shared::{
    CitizenActivity, EntityId, EntitySnapshot, EntityType, GameCommand, PlayerId, QueueKind,
    ResourceType, UnitType,
};

use super::hud_bar::WELL_MARGIN;
use super::theme::{self, palette};
use super::tooltip;
use crate::input::SelectionState;
use crate::keys::{Action, Keys};
use crate::render::ArtAssets;
use crate::session::SimSession;

/// The portrait's share of the box's width, and its smallest and largest
/// side.
const PORTRAIT_SHARE: f32 = 0.285;
const PORTRAIT_SIDES: (f32, f32) = (50.0, 72.0);
/// The Classic bar's section can be wider than its contents need. Past this
/// there is only room to spare, not more to say.
const WIDEST: f32 = 300.0;
/// The longest health bar. It only has to show how healthy something is.
const HEALTH_BAR: f32 = 96.0;
/// Between the rows of the box, and between the portrait and what follows.
const ROW_GAP: f32 = 3.0;
const PART_GAP: f32 = 7.0;
/// The gap between the portraits of a group.
const GAP: f32 = 6.0;
/// The largest and smallest side of one unit's portrait in a group, and of a
/// tile that stands for every unit of its kind.
const EACH: (f32, f32) = (41.5, 34.0);
const KIND: (f32, f32) = (53.0, 40.0);
/// The strip under a portrait in a group that holds its health.
const HEALTH_STRIP: f32 = 7.0;
/// The line that says how many are selected.
const COUNT_LINE: f32 = 26.0;
/// The Delete button, in the panel's top right corner.
const DELETE_SIDE: f32 = 20.0;
/// The button that opens a city's overview, beside the city's size.
const OVERVIEW: egui::Vec2 = vec2(70.0, 20.0);
/// A box narrower than this, in a small window, has smaller type and a
/// smaller button, and runs its facts together.
const NARROW: f32 = 200.0;
/// What the tallest box in a low window holds. There it may stand taller
/// than the menu, if that takes no more than this share of the window.
const LOW_WINDOW: (f32, f32) = (180.0, 0.42);

pub fn ui_selection_panel(
    mut contexts: EguiContexts,
    mut selection: ResMut<SelectionState>,
    mut session: NonSendMut<SimSession>,
    art: Option<Res<ArtAssets>>,
    unit_icons: Res<super::UnitIcons>,
    build_icons: Res<super::BuildIcons>,
    images: Res<Assets<Image>>,
    cultures: Res<crate::game_state::PlayerCultures>,
    settings: Res<crate::settings::Settings>,
    cities: Res<crate::cities::CityNames>,
    roster: Res<crate::session::MatchRoster>,
    state: Res<State<crate::game_state::GameState>>,
    art_loading: Res<crate::render::MatchArtLoading>,
    tips: Res<super::Tips>,
    mut ledger: Local<Option<EntityId>>,
) {
    // The player's own units among them, which they may delete (none in a
    // replay, which takes no orders).
    let doomed = if session.watching() {
        Vec::new()
    } else {
        crate::input::own_units_selected(&session, &selection)
    };
    let selected: Vec<EntitySnapshot> = session
        .current
        .as_ref()
        .map(|snapshot| {
            selection
                .selected
                .iter()
                .filter_map(|id| snapshot.entities.iter().find(|entity| entity.id == *id))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    // Register portrait textures before borrowing the egui context.
    let portraits: Vec<Option<theme::Portrait>> = selected
        .iter()
        .map(|entity| {
            let culture = cultures.of(entity.owner);
            let shown = shown_as(entity);
            if let (EntityType::Unit(unit), Some(info)) = (shown, session.info.as_ref()) {
                if let crate::session::UnitLook::Signature(key) = info.unit_look(entity.owner, unit)
                {
                    let layers = art.as_ref()?.signature_portrait(key)?;
                    return Some(theme::Portrait::register(
                        &mut contexts,
                        layers,
                        entity.owner,
                    ));
                }
            }
            // Resolve by the selected owner's tier, including in replays.
            // Looking up an icon starts its download on the web. Let the
            // medallion show the compass until it arrives.
            let painted = match shown {
                EntityType::Unit(unit) => session
                    .info
                    .as_ref()
                    .and_then(|info| unit_icons.0.get(&(unit, info.tier_of(entity.owner, unit)))),
                EntityType::Building(building) => build_icons.0.get(&building),
                EntityType::ResourceNode(_) => None,
            };
            if let Some(image) = painted {
                return images.contains(image.id()).then(|| theme::Portrait {
                    base: contexts.add_image(EguiTextureHandle::Strong(Handle::clone(image))),
                    team: None,
                });
            }
            let era = match (shown, session.info.as_ref()) {
                (EntityType::Unit(unit), Some(info)) => info.look_era(entity.owner, unit),
                (_, Some(info)) => info.era_of(entity.owner),
                _ => 1,
            };
            let art = art.as_ref()?;
            let layers = if shown == EntityType::Building(shared::BuildingType::TownCenter) {
                let size = session.info.as_ref()?.city_size(entity.id, entity.owner);
                art.cultured_portrait(size.art(), culture, era)
                    .or_else(|| art.portrait(shown, culture, era))?
            } else {
                art.portrait(shown, culture, era)?
            };
            Some(theme::Portrait::register(
                &mut contexts,
                &layers,
                entity.owner,
            ))
        })
        .collect();

    // A town center goes by its city's name.
    let city_name = match selected.as_slice() {
        [one] => cities.of(one.id).map(str::to_owned),
        _ => None,
    };
    let trade = match selected.as_slice() {
        [one] if one.owner == Some(selection.active_player) || session.watching() => {
            air_line(&session, one, selection.active_player)
                .or_else(|| trade_line(&session, one, &cities))
        }
        _ => None,
    };
    let me = selection.active_player;
    let overview = match selected.as_slice() {
        [one] if !session.watching() => crate::planning::Overview::for_city(&session, me, one),
        _ => None,
    };
    let town_id = overview.as_ref().map(|_| selected[0].id);
    if *ledger != town_id {
        *ledger = None;
    }
    let city = match selected.as_slice() {
        [one] if one.owner == Some(me) || session.watching() => city_summary(
            &session,
            one,
            overview
                .as_ref()
                .filter(|_| ledger.is_none())
                .map(super::planning::jobs),
        ),
        _ => None,
    };
    // Growth for our cities, or instructions for an unseated scholar.
    let note = match selected.as_slice() {
        [one]
            if one.owner == Some(me)
                && one.entity_type == EntityType::Building(shared::BuildingType::TownCenter)
                && one.construction.is_none() =>
        {
            session.info.as_ref().map(|info| {
                info.city_size(one.id, one.owner)
                    .progress(info.city_types(one.id))
            })
        }
        [one] if one.owner == Some(me) => back_inside_note(&session, one),
        _ => None,
    };
    // What to do with something the menu has nothing to press for. The
    // Classic bar says it in the menu's own section.
    let crown = settings.hud_layout == crate::settings::HudLayout::Crown;
    let aside = match (selected.as_slice(), session.current.as_ref()) {
        ([_], Some(snapshot)) if crown && !session.watching() => {
            super::command_card::aside(snapshot, &selection, &session)
        }
        _ => Vec::new(),
    };
    // One of the player's own soldiers: its stance, and its patrol.
    let standing = match selected.as_slice() {
        [one] if one.owner == Some(me) => one.standing.map(standing_line),
        _ => None,
    };
    let (stats, fight) = match selected.as_slice() {
        [one] => (
            stats_line(&session, one),
            combat_line(one, session.tick_rate),
        ),
        _ => (None, None),
    };
    // By the name the standings and the notices give them.
    let rival = |entity: &EntitySnapshot| {
        let owner = entity.owner.filter(|o| *o != me && !o.is_neutral())?;
        let seat = roster.seats.iter().find(|seat| seat.player == owner);
        Some(seat.map_or_else(|| roster.empire_name(owner), |seat| seat.empire.clone()))
    };

    // Research ids to display names, from the tech tree.
    let tech_name = |id: &str| -> String {
        session
            .info
            .as_ref()
            .and_then(|info| {
                let tree = info.tech_tree();
                tree.get_tech(id)
                    .map(|t| t.name.clone())
                    .or_else(|| tree.get_age(id).map(|a| a.name.clone()))
            })
            .unwrap_or_else(|| id.to_owned())
    };
    // A unit by its owner's tier ("Pikeman"), a building by its name.
    let thing_name = |kind: EntityType, entity: &EntitySnapshot| -> String {
        if let (EntityType::Building(shared::BuildingType::TownCenter), Some(info)) =
            (kind, &session.info)
        {
            return info.city_size(entity.id, entity.owner).name().to_owned();
        }
        let owner = entity.owner;
        session
            .info
            .as_ref()
            .and_then(|info| info.name_of(kind, owner))
            .unwrap_or_else(|| kind_label(kind).to_owned())
    };
    let names = Names {
        tech: &tech_name,
        thing: &thing_name,
    };

    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let mode = settings.hud_layout;
    let hud = super::bar_layout(ctx.viewport_rect(), &settings);
    let width = hud.selection.width() - 2.0 * WELL_MARGIN.x;
    let watching = session.watching();
    let text = Type::new(ctx);
    // The box stays under the menu's top edge, except in a low window, and
    // for the overview the player asked for: its table is worth reading
    // whole.
    let screen = ctx.viewport_rect().height();
    let low = LOW_WINDOW
        .0
        .min(screen * LOW_WINDOW.1 - 2.0 * WELL_MARGIN.y);
    let mut most = hud.selection_room().max(low);
    let view = match selected.as_slice() {
        [_] if ledger.is_some() && overview.is_some() => {
            most = most.max(screen * 0.5);
            View::Ledger
        }
        [] => View::Empty(empty_state(&text, width, watching)),
        [one] => {
            let lines = Lines {
                city: city.as_deref(),
                overview: town_id.is_some(),
                city_name: city_name.as_deref(),
                stats,
                fight: fight.as_deref(),
                rival: rival(one),
                trade: trade.as_deref(),
                standing: standing.as_deref(),
                note: note.as_deref(),
                aside: &aside,
                queues: one.owner == Some(me)
                    && one.production_queue.is_some()
                    && one.assimilating.is_none(),
                deletable: !doomed.is_empty(),
            };
            View::One(Card::plan(&text, one, &names, lines, width))
        }
        many => View::Many(Group::plan(many, width, most - COUNT_LINE)),
    };
    let height = match (&view, &overview) {
        (View::Ledger, Some(report)) => {
            super::planning::overview_height(ctx, width, report, city.as_deref())
        }
        (view, _) => view.height(),
    };
    let well = hud.selection_box(height, most + 2.0 * WELL_MARGIN.y);

    let mut delete = false;
    super::hud_bar::show_panel(ctx, "selection_panel", well, mode, |ui, width| {
        match (&view, selected.as_slice()) {
            (View::Ledger, _) => {
                if let Some(report) = overview.as_ref() {
                    super::planning::city_overview(
                        ui,
                        width,
                        city_name.as_deref().unwrap_or(report.size.name()),
                        report,
                        city.as_deref(),
                    );
                }
                if super::planning::overview_button(ui, None) {
                    *ledger = None;
                }
                return;
            }
            (View::Empty(rows), _) => {
                scroll("no_selection").show(ui, |ui| show_rows(ui, rows, width));
            }
            (View::One(card), [one]) => {
                if card.show(ui, one, portraits[0]) {
                    *ledger = town_id;
                }
            }
            (View::Many(group), many) => {
                if let Some(ids) = group.show(ui, many, &portraits, &names, &session) {
                    selection.select(ids);
                }
            }
            (View::One(_), _) => {}
        }
        // Over what is under it, so it takes the pointer.
        if !doomed.is_empty() {
            delete = delete_button(ui, &settings.keys);
        }
    });
    // Behind the pause menu, or while a local match waits for its art or
    // its tips, it takes no orders (as the command card).
    let waiting = (art_loading.waiting() || tips.holds()) && !session.remote;
    let running = *state.get() == crate::game_state::GameState::InGame && !waiting;
    if delete && running {
        session.enqueue(GameCommand::Delete { entities: doomed });
    }
}

/// A small cross in the panel's top right corner, which deletes the
/// selected units of the player's own. Whether it was clicked.
fn delete_button(ui: &mut egui::Ui, keys: &Keys) -> bool {
    let corner = ui.max_rect().right_top();
    let rect = Rect::from_min_size(
        pos2(corner.x - DELETE_SIDE, corner.y),
        vec2(DELETE_SIDE, DELETE_SIDE),
    );
    let response = ui
        .interact(rect, ui.id().with("delete"), egui::Sense::click())
        .on_hover_ui(|ui| {
            tooltip::heading(ui, "Delete units", keys.cap(Action::Delete).as_deref());
            let about = "Immediately kill your selected units to free up population.";
            let backspace = if keys.is_usual(Action::Delete) {
                " Backspace also works."
            } else {
                ""
            };
            tooltip::line(ui, &format!("{about}{backspace}"), palette::PARCHMENT);
            tooltip::line(ui, "Nothing is refunded.", palette::DANGER);
        })
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let (ink, edge) = if response.hovered() {
        (palette::DANGER, palette::DANGER)
    } else {
        (palette::PARCHMENT_DIM, palette::GOLD_DIM)
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        3.0,
        palette::INK_DEEP,
        Stroke::new(1.0_f32, edge),
        egui::StrokeKind::Inside,
    );
    let arm = rect.shrink(6.0);
    let stroke = Stroke::new(1.8_f32, ink);
    painter.line_segment([arm.left_top(), arm.right_bottom()], stroke);
    painter.line_segment([arm.right_top(), arm.left_bottom()], stroke);
    response.clicked()
}

/// Text laid out before there is a panel to draw it in.
struct Type<'a> {
    ctx: &'a egui::Context,
    painter: egui::Painter,
}

impl<'a> Type<'a> {
    fn new(ctx: &'a egui::Context) -> Self {
        Self {
            ctx,
            painter: ctx.layer_painter(egui::LayerId::background()),
        }
    }

    fn lay(&self, parts: &[(&str, Color32)], font: &FontId, width: f32) -> Arc<Galley> {
        let mut job = egui::text::LayoutJob::default();
        for (text, color) in parts {
            job.append(text, 0.0, egui::TextFormat::simple(font.clone(), *color));
        }
        job.wrap.max_width = width;
        self.painter.layout_job(job)
    }

    /// A name on one line, as large as fits, or else on two.
    fn name(&self, text: &str, width: f32, color: Color32) -> Arc<Galley> {
        let lay = |size, width| {
            let font = theme::display_font(self.ctx, size);
            self.lay(&[(text, color)], &font, width)
        };
        let mut size = 18.5;
        while size >= 13.0 {
            let galley = lay(size, f32::INFINITY);
            if galley.size().x <= width {
                return galley;
            }
            size -= 0.5;
        }
        lay(15.0, width)
    }

    /// A line in full, on as many rows as it takes.
    fn line(&self, text: &str, color: Color32, width: f32) -> Row {
        Row::Text(self.lay(&[(text, color)], &type_for(width), width))
    }
}

fn type_for(width: f32) -> FontId {
    FontId::proportional(if width < NARROW { 12.0 } else { 13.0 })
}

/// A row of the box.
enum Row {
    Text(Arc<Galley>),
    /// A city's size, with room at the end for the overview's button.
    Size(Arc<Galley>),
    /// A short bar, and the numbers behind it.
    Health(u32, u32),
    /// How far along construction is, or the front of the queue.
    Progress(f32),
    /// Attack, armour, and range or sight, in even columns.
    Traits(UnitStats),
}

impl Row {
    fn height(&self) -> f32 {
        match self {
            Row::Text(text) => text.size().y,
            Row::Size(text) => text.size().y.max(OVERVIEW.y),
            Row::Health(..) => 15.0,
            Row::Progress(_) => 8.0,
            Row::Traits(_) => 31.0,
        }
    }

    fn paint(&self, painter: &egui::Painter, rect: Rect) {
        match self {
            Row::Text(text) | Row::Size(text) => {
                let at = pos2(rect.left(), rect.center().y - text.size().y / 2.0);
                painter.galley(at, text.clone(), palette::PARCHMENT);
            }
            Row::Health(current, max) => paint_health(painter, rect, *current, *max),
            Row::Progress(done) => theme::paint_meter(painter, rect.shrink(1.5), *done),
            Row::Traits(stats) => paint_traits(painter, rect, stats),
        }
    }
}

/// The height of `rows` one under the other.
fn stack(rows: &[Row]) -> f32 {
    let gaps = rows.len().saturating_sub(1) as f32 * ROW_GAP;
    rows.iter().map(Row::height).sum::<f32>() + gaps
}

fn show_rows(ui: &mut egui::Ui, rows: &[Row], width: f32) {
    let (area, _) = ui.allocate_exact_size(vec2(width, stack(rows)), egui::Sense::hover());
    paint_rows(ui.painter(), rows, area);
}

fn paint_rows(painter: &egui::Painter, rows: &[Row], area: Rect) {
    let mut top = area.top();
    for row in rows {
        let size = vec2(area.width(), row.height());
        row.paint(painter, Rect::from_min_size(pos2(area.left(), top), size));
        top += size.y + ROW_GAP;
    }
}

fn paint_health(painter: &egui::Painter, rect: Rect, current: u32, max: u32) {
    let numbers = painter.layout_no_wrap(
        format!("{current} / {max}"),
        FontId::proportional(12.5),
        palette::PARCHMENT,
    );
    let bar = (rect.width() - numbers.size().x - 9.0).min(HEALTH_BAR);
    let mut left = rect.left();
    if bar > 8.0 {
        let meter = Rect::from_min_size(pos2(left + 1.0, rect.center().y - 3.0), vec2(bar, 6.0));
        theme::paint_meter(painter, meter, current as f32 / max.max(1) as f32);
        left += bar + 9.0;
    }
    let at = pos2(left, rect.center().y - numbers.size().y / 2.0);
    painter.galley(at, numbers, palette::PARCHMENT);
}

/// What the box holds.
enum View {
    /// The city's overview, which `planning` draws.
    Ledger,
    Empty(Vec<Row>),
    One(Card),
    Many(Group),
}

impl View {
    fn height(&self) -> f32 {
        match self {
            View::Ledger => 0.0,
            View::Empty(rows) => stack(rows),
            View::One(card) => card.height(),
            View::Many(group) => group.height(),
        }
    }
}

/// What to do with nothing selected; a replay takes no orders, so there
/// only looking.
fn empty_state(text: &Type, width: f32, watching: bool) -> Vec<Row> {
    let hints: &[&str] = if watching {
        &[
            "Click a unit or building to look at it.",
            "Drag to select several.",
        ]
    } else {
        &[
            "Click a unit or building to select it.",
            "Drag to select several, Shift to add.",
            "Right-click to move, build or attack.",
        ]
    };
    let width = width.min(WIDEST);
    let title = text.name("Nothing Selected", width, palette::PARCHMENT_DIM);
    std::iter::once(Row::Text(title))
        .chain(
            hints
                .iter()
                .map(|hint| text.line(hint, palette::PARCHMENT_DIM, width)),
        )
        .collect()
}

/// Display names for what is selected.
struct Names<'a> {
    /// Research, by id: "Classical Age", "Militia Drill".
    tech: &'a dyn Fn(&str) -> String,
    /// A unit, by its owner's tier, or a building.
    thing: &'a dyn Fn(EntityType, &EntitySnapshot) -> String,
}

/// What there is to say of a single selection, where it applies.
struct Lines<'a> {
    /// A city of the player's own has an overview to open.
    overview: bool,
    /// A town center's city: its farms and improvements.
    city: Option<&'a str>,
    /// A town center's city: its name, which titles the panel.
    city_name: Option<&'a str>,
    /// Attack, armour and range.
    stats: Option<Stats>,
    /// Fighting, or settling in after capture.
    fight: Option<&'a str>,
    /// Whose it is, when it is a rival's.
    rival: Option<String>,
    /// A caravan's route.
    trade: Option<&'a str>,
    /// A soldier's stance and patrol.
    standing: Option<&'a str>,
    /// What the player can do with it that nothing else shows.
    note: Option<&'a str>,
    /// What the menu would say, while there is none for it.
    aside: &'a [String],
    /// It trains or researches for the player: an empty queue is news too,
    /// and the box stays as it is when the queue fills.
    queues: bool,
    /// Leave the corner to the Delete button.
    deletable: bool,
}

/// What an entity is shown as, by name and portrait: a citizen let out of
/// the building it worked inside goes by what it was (a scholar), and is a
/// citizen in the line below.
pub(crate) fn shown_as(entity: &EntitySnapshot) -> EntityType {
    match entity.vocation {
        Some(unit) => EntityType::Unit(unit),
        None => entity.entity_type,
    }
}

/// For a citizen let out of the building it worked inside: how to send it
/// back ("Right click a university to send it back in").
fn back_inside_note(session: &SimSession, entity: &EntitySnapshot) -> Option<String> {
    let was = entity.vocation?;
    let info = session.info.as_ref()?;
    let home = shared::BuildingType::ALL
        .into_iter()
        .filter_map(|kind| info.building_def(kind))
        .find(|def| def.work_inside().is_some_and(|work| work.workers == was))?;
    Some(format!(
        "Right-click a {} to send it back in.",
        home.name.to_lowercase()
    ))
}

/// Keep the name, health and Delete button fixed. In a small window or at a
/// large interface size the rows under them can need more room than there is.
fn scroll(salt: impl egui::AsIdSalt) -> egui::ScrollArea {
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .min_scrolled_height(0.)
        .auto_shrink([false, false])
}

/// One thing in full: the portrait, with its name and health beside it, then
/// a row for everything else.
struct Card {
    /// What it is, as its portrait's tooltip and stand-in name it.
    kind: String,
    title: String,
    /// The portrait's side, or nothing where the words need all of the box.
    portrait: f32,
    /// The width of what stands beside it.
    column: f32,
    width: f32,
    name: Arc<Galley>,
    beside: Vec<Row>,
    below: Vec<Row>,
    stats: Option<Stats>,
    activity: Option<String>,
    overview: egui::Vec2,
}

impl Card {
    fn plan(text: &Type, entity: &EntitySnapshot, names: &Names, lines: Lines, width: f32) -> Self {
        let width = width.min(WIDEST);
        let portrait = if width < 170.0 {
            0.0
        } else {
            (width * PORTRAIT_SHARE).clamp(PORTRAIT_SIDES.0, PORTRAIT_SIDES.1)
        };
        let column = if portrait > 0.0 {
            width - portrait - 10.0
        } else {
            width
        };
        let kind = (names.thing)(shown_as(entity), entity);
        let name = text.name(
            lines.city_name.unwrap_or(&kind),
            column
                - if lines.deletable {
                    DELETE_SIDE + 4.0
                } else {
                    0.0
                },
            palette::GOLD_BRIGHT,
        );

        let status = status_line(entity, names);
        let idle = lines.queues && status.is_none();
        let activity = status
            .as_deref()
            .or(lines.trade)
            .or(lines.standing)
            .or(idle.then_some("Idle"));
        // In a few words, the first that matter: whose it is, what it is
        // when its name doesn't say, whether it fights and what it does.
        // They share the line beside the portrait as long as they fit; the
        // rest get a line each.
        let is_a = match (lines.city_name, entity.vocation) {
            (Some(_), _) => Some(kind.clone()),
            (None, Some(_)) => Some((names.thing)(entity.entity_type, entity)),
            _ => None,
        };
        let mut words: Vec<(String, Color32)> = Vec::new();
        if let Some(owner) = lines.rival {
            words.push((owner, theme::team_color(entity.owner)));
        }
        if let Some(is_a) = is_a {
            words.push((is_a, palette::PARCHMENT));
        }
        if let Some(fight) = lines.fight {
            words.push((fight.to_owned(), palette::DANGER));
        }
        let small = type_for(width);
        let overview = if width < NARROW {
            vec2(54.0, 18.0)
        } else {
            OVERVIEW
        };
        let mut beside = Vec::new();
        let mut below = Vec::new();
        // A queue's row stays put whether it is empty or not.
        let mut held = None;
        if let Some(activity) = activity {
            let color = if idle {
                palette::PARCHMENT_DIM
            } else {
                palette::BONUS
            };
            if lines.queues {
                held = Some((activity, color));
            } else {
                words.push((activity.to_owned(), color));
            }
        }
        let room = column
            - if lines.overview {
                overview.x + 5.0
            } else {
                0.0
            };
        let mut line: Vec<(&str, Color32)> = Vec::new();
        let mut taken = 0;
        for (word, color) in &words {
            let mut longer = line.clone();
            if !longer.is_empty() {
                longer.push(("  ·  ", palette::PARCHMENT_DIM));
            }
            longer.push((word, *color));
            if text.lay(&longer, &small, f32::INFINITY).size().x > room {
                break;
            }
            line = longer;
            taken += 1;
        }
        if !line.is_empty() || lines.overview {
            let galley = text.lay(&line, &small, f32::INFINITY);
            beside.push(if lines.overview {
                Row::Size(galley)
            } else {
                Row::Text(galley)
            });
        }
        if let Some((current, max)) = entity.health {
            beside.push(Row::Health(current, max));
        }
        for (word, color) in &words[taken..] {
            below.push(text.line(word, *color, width));
        }
        if let Some((activity, color)) = held {
            below.push(text.line(activity, color, width));
        }
        if let Some(done) = production_progress(entity).or(lines.queues.then_some(0.0)) {
            below.push(Row::Progress(done));
        }
        let report = match &lines.stats {
            Some(Stats::Unit(stats, _)) if stats.attack > 0 => {
                below.push(Row::Traits(*stats));
                None
            }
            Some(Stats::Building(report)) => Some(report.as_str()),
            _ => None,
        };
        let facts: Vec<&str> = report.into_iter().chain(lines.city).collect();
        if width < NARROW && facts.len() > 1 {
            // "9/25 jobs" will do: with "filled" they need a second line.
            let facts = facts.join(" · ");
            let facts = facts.strip_suffix(" filled").unwrap_or(&facts);
            below.push(text.line(facts, palette::PARCHMENT, width));
        } else {
            let line = |fact: &&str| text.line(fact, palette::PARCHMENT, width);
            below.extend(facts.iter().map(line));
        }
        if let Some(note) = lines.note {
            below.push(text.line(note, palette::GOLD_BRIGHT, width));
        }
        for line in lines.aside {
            below.push(text.line(line, palette::PARCHMENT_DIM, width));
        }
        Self {
            title: match lines.city_name {
                Some(city) => format!("{city} · {kind}"),
                None => kind.clone(),
            },
            activity: activity.filter(|_| !idle).map(str::to_owned),
            stats: lines.stats,
            kind,
            portrait,
            column,
            width,
            name,
            beside,
            below,
            overview,
        }
    }

    /// The name and the rows beside the portrait.
    fn words(&self) -> f32 {
        let rows = if self.beside.is_empty() {
            0.0
        } else {
            ROW_GAP + stack(&self.beside)
        };
        self.name.size().y + rows
    }

    fn head(&self) -> f32 {
        self.words().max(self.portrait)
    }

    fn height(&self) -> f32 {
        let rest = if self.below.is_empty() {
            0.0
        } else {
            PART_GAP + stack(&self.below)
        };
        self.head() + rest
    }

    /// Draw it. Whether the city's overview was asked for.
    fn show(
        &self,
        ui: &mut egui::Ui,
        entity: &EntitySnapshot,
        portrait: Option<theme::Portrait>,
    ) -> bool {
        let area = ui.available_rect_before_wrap();
        let head = Rect::from_min_size(area.min, vec2(self.width, self.head()));
        let tooltip = |ui: &mut egui::Ui| {
            entity_tooltip(ui, entity, &self.title, self.stats.as_ref());
            if let Some(activity) = &self.activity {
                tooltip::line(ui, activity, palette::BONUS);
            }
        };
        ui.interact(head, ui.id().with("head"), egui::Sense::hover())
            .on_hover_ui(tooltip);
        let mut left = head.left();
        if self.portrait > 0.0 {
            let side = self.portrait;
            let center = pos2(left + side / 2.0, head.center().y);
            if let Some(face) = portrait.filter(|_| matches!(shown_as(entity), EntityType::Unit(_)))
            {
                unit_portrait(ui, center, side, face);
            } else if portrait.is_some_and(|p| p.team.is_some()) {
                // Gates have layered art rather than a painted command icon.
                paint_portrait(
                    ui.painter(),
                    Rect::from_center_size(center, vec2(side - 4.0, side - 4.0)),
                    entity,
                    portrait,
                    true,
                    &self.kind,
                );
            } else {
                theme::paint_medallion(
                    ui.painter(),
                    center,
                    side / 2.0 - 8.5,
                    portrait.map(|p| p.base),
                    false,
                );
            }
            if matches!(self.stats, Some(Stats::Unit(_, Some(_)))) {
                theme::paint_signature(
                    ui.painter(),
                    Rect::from_center_size(center, vec2(side, side)),
                );
            }
            left += side + 10.0;
        }
        let top = head.center().y - self.words() / 2.0;
        ui.painter()
            .galley(pos2(left, top), self.name.clone(), palette::GOLD_BRIGHT);
        let beside = Rect::from_min_size(
            pos2(left, top + self.name.size().y + ROW_GAP),
            vec2(self.column, stack(&self.beside)),
        );
        paint_rows(ui.painter(), &self.beside, beside);

        let mut rest = ui
            .new_child(egui::UiBuilder::new().max_rect(area.with_min_y(head.bottom() + PART_GAP)));
        rest.set_clip_rect(rest.max_rect());
        scroll(("details", entity.id.0)).show(&mut rest, |ui| {
            show_rows(ui, &self.below, self.width);
        });

        matches!(self.beside.first(), Some(Row::Size(_)))
            && super::planning::overview_button(
                ui,
                Some(Rect::from_min_size(
                    beside.right_top() - vec2(self.overview.x, 0.0),
                    self.overview,
                )),
            )
    }
}

/// A merchant's camp: "Camped at Salt · 22 food a minute", on its way to
/// one, or that it has none.
fn merchant_line(session: &SimSession, entity: &EntitySnapshot) -> Option<String> {
    let info = session.info.as_ref()?;
    let Some(camp) = entity.merchant else {
        return Some("Right-click a rare resource to camp at it".to_owned());
    };
    let site = info.rare_site(camp.site)?;
    let def = info.rare_def(site.rare)?;
    if !camp.deployed {
        return Some(format!("Setting out for the {}", def.name.to_lowercase()));
    }
    // What the sim pays it (`work_system`): more on its owner's land.
    let snapshot = session.current.as_ref()?;
    let owner = entity.owner?;
    let player = snapshot.players.iter().find(|p| p.id == owner)?;
    let mods = info.modifiers(player, snapshot);
    let at_home = info
        .territory()
        .owner_at(site.position[0], site.position[2])
        == Some(owner);
    let bonus = mods
        .gather_rate_bonus
        .get(&def.resource)
        .copied()
        .unwrap_or(0);
    let percent = shared::merchant_percent(at_home, mods.tax_percent, bonus);
    let ticks = u64::from(session.tick_rate.max(1)) * 60;
    let milli = u64::from(def.per_minute) * 1000 * u64::from(percent) / 100 / ticks;
    let per_minute =
        mods.worker_income(milli * u64::from(info.setup().rules.income_factor()), ticks);
    Some(format!(
        "Camped at the {} · {per_minute} {} a minute",
        def.name.to_lowercase(),
        def.resource.word()
    ))
}

/// What a squadron of `me`'s is about ("Covering · 32 s left"), or how the
/// squadrons of a base of theirs stand. Nothing of a rival's, but in a replay.
fn air_line(session: &SimSession, entity: &EntitySnapshot, me: PlayerId) -> Option<String> {
    let own = entity.owner == Some(me) || session.watching();
    let snapshot = session.current.as_ref().filter(|_| own)?;
    if let Some(air) = &entity.air {
        let (doing, left) = super::command_card::squadron_doing(air, session.tick_rate);
        return Some(if left.is_empty() {
            doing.to_owned()
        } else {
            format!("{doing} · {left}")
        });
    }
    entity.air_base?;
    super::command_card::squadrons_in_a_line(snapshot, entity.id)
}

/// Show both ends in travel order, even when a market is the actual post.
fn trade_line(
    session: &SimSession,
    entity: &EntitySnapshot,
    cities: &crate::cities::CityNames,
) -> Option<String> {
    let EntityType::Unit(unit) = entity.entity_type else {
        return None;
    };
    let info = session.info.as_ref()?;
    if info.unit_def(unit)?.exploits {
        return merchant_line(session, entity);
    }
    if !info.unit_def(unit)?.trades {
        return None;
    }
    let Some(trade) = entity.trade else {
        return Some("Waiting for a route".to_owned());
    };
    let snapshot = session.current.as_ref()?;
    let at = |id: EntityId| {
        snapshot
            .entities
            .iter()
            .find(|e| e.id == id)
            .map(|e| (e.position[0], e.position[2]))
    };
    let (home, away) = (at(trade.home)?, at(trade.away)?);
    // The Grand Bazaar's holder is paid more.
    let bonus = entity
        .owner
        .and_then(|owner| snapshot.players.iter().find(|p| p.id == owner))
        .map_or(0, |player| info.modifiers(player, snapshot).trade_bonus);
    let pay = shared::paid_per_trip(shared::route_tiles(home, away), bonus)
        * info.setup().rules.income_factor();
    let city = |(x, z)| {
        entity
            .owner
            .and_then(|owner| info.territory().city_at(owner, x, z))
            .and_then(|claim| cities.of(EntityId(claim.id)))
            .unwrap_or("City")
    };
    let (from, to) = if trade.heading_away {
        (city(home), city(away))
    } else {
        (city(away), city(home))
    };
    Some(match pay {
        0 => format!("{from} to {to} · too near to pay"),
        _ => format!("{from} to {to} · {pay} gold a trip"),
    })
}

/// Training and selection use the same tier and owner's combat modifiers.
#[derive(Clone, Copy)]
pub(super) struct UnitStats {
    health: u32,
    population: u32,
    attack: u32,
    armor: u32,
    range: Option<f32>,
    sight: f32,
    /// Aircraft: the bombs each flight carries, and how far they fly.
    flight: Option<(u32, f32)>,
    /// How far it shoots at aircraft overhead, if it can.
    flak: Option<f32>,
}

impl UnitStats {
    pub(super) fn new(def: &sim::UnitDef, mods: &sim::Modifiers) -> Self {
        let unit = def.unit_type;
        Self {
            health: def.hp,
            population: def.population,
            attack: if def.fights() {
                def.attack
                    .saturating_add_signed(mods.attack_bonus(unit, def.attack))
            } else {
                0
            },
            armor: def.armor + mods.armor(unit),
            range: def.is_ranged().then_some(def.attack_range),
            sight: def.sight,
            flight: def.flight.map(|flight| (flight.bombs, flight.reach)),
            flak: match def.flak {
                Some(guns) => Some(guns.range),
                None => (def.vs_air > 0 && def.flight.is_none()).then_some(def.attack_range),
            },
        }
    }

    pub(super) fn show(&self, ui: &mut egui::Ui, health: Option<(u32, u32)>) {
        let hp = match health {
            Some((current, max)) => format!("{current} / {max}"),
            None => self.health.to_string(),
        };
        let mut text = format!("Health {hp}  ·  Population {}", self.population);
        if self.attack == 0 && self.armor > 0 {
            text.push_str(&format!("\nArmour {}  ·  Sight {}", self.armor, self.sight));
        } else if self.range.is_some() || self.attack == 0 {
            text.push_str(&format!("  ·  Sight {}", self.sight));
        }
        if let Some(range) = self.flak {
            text.push_str(&format!("\nShoots at aircraft  ·  Range {range}"));
        }
        tooltip::line(ui, &text, palette::PARCHMENT);
        unit_traits(ui, self);
    }
}

/// A trait's mark, what it is and how much of it there is.
#[derive(Clone, Copy)]
enum Mark {
    Attack,
    Armour,
    Range,
    Sight,
}

fn traits(def: &UnitStats) -> [(Mark, &'static str, String); 3] {
    if let Some((bombs, reach)) = def.flight {
        return [
            (Mark::Attack, "Bombs", format!("{bombs} × {}", def.attack)),
            (Mark::Armour, "Armour", def.armor.to_string()),
            (Mark::Range, "Reach", reach.to_string()),
        ];
    }
    [
        (Mark::Attack, "Attack", def.attack.to_string()),
        (Mark::Armour, "Armour", def.armor.to_string()),
        match def.range {
            Some(range) => (Mark::Range, "Range", range.to_string()),
            None => (Mark::Sight, "Sight", def.sight.to_string()),
        },
    ]
}

/// In the box: each number beside its mark, over what it counts.
fn paint_traits(painter: &egui::Painter, rect: Rect, def: &UnitStats) {
    let step = rect.width() / 3.0;
    for (i, (mark, name, value)) in traits(def).into_iter().enumerate() {
        let cell = Rect::from_min_size(
            rect.min + vec2(step * i as f32, 0.0),
            vec2(step, rect.height()),
        );
        if i > 0 {
            painter.vline(
                cell.left(),
                cell.shrink2(vec2(0.0, 3.0)).y_range(),
                Stroke::new(1.0, palette::GOLD_DIM.gamma_multiply(0.5)),
            );
        }
        let number =
            painter.layout_no_wrap(value, FontId::proportional(16.0), palette::GOLD_BRIGHT);
        let left = cell.center().x - (20.0 + number.size().x) / 2.0;
        let middle = cell.top() + 9.0;
        paint_mark(painter, pos2(left + 7.0, middle), mark);
        painter.galley(
            pos2(left + 20.0, middle - number.size().y / 2.0),
            number,
            palette::GOLD_BRIGHT,
        );
        painter.text(
            cell.center_bottom(),
            Align2::CENTER_BOTTOM,
            name,
            FontId::proportional(11.0),
            palette::PARCHMENT_DIM,
        );
    }
}

fn paint_mark(p: &egui::Painter, at: egui::Pos2, mark: Mark) {
    let gold = palette::GOLD;
    match mark {
        Mark::Attack => super::idle_buttons::paint_swords(p, at, 6., gold),
        Mark::Armour => {
            let shield = [
                (-6., -5.),
                (0., -7.),
                (6., -5.),
                (5., 3.),
                (0., 8.),
                (-5., 3.),
            ];
            p.add(egui::Shape::convex_polygon(
                shield.map(|(x, y)| at + vec2(x, y)).to_vec(),
                gold,
                Stroke::NONE,
            ));
            p.line_segment(
                [at - vec2(0., 5.), at + vec2(0., 5.)],
                Stroke::new(1., palette::GOLD_DIM),
            );
        }
        Mark::Range => {
            p.circle_stroke(at, 7., Stroke::new(1.5, gold));
            p.circle_stroke(at, 4., Stroke::new(1., gold));
            p.circle_filled(at, 2., gold);
        }
        Mark::Sight => {
            let eye = [
                (-8., 0.),
                (-4., -4.),
                (0., -5.),
                (4., -4.),
                (8., 0.),
                (4., 4.),
                (0., 5.),
                (-4., 4.),
            ];
            p.add(egui::Shape::closed_line(
                eye.map(|(x, y)| at + vec2(x, y)).to_vec(),
                Stroke::new(1.5, gold),
            ));
            p.circle_filled(at, 2., gold);
        }
    }
}

/// In a tooltip: three labelled traits, or a sentence where they don't fit.
fn unit_traits(ui: &mut egui::Ui, def: &UnitStats) {
    if def.attack == 0 {
        return;
    }
    let ink = palette::PARCHMENT;
    let width = ui.available_width();
    let traits = traits(def);
    let laid = traits.each_ref().map(|(mark, name, value)| {
        let p = ui.painter();
        (
            *mark,
            p.layout_no_wrap((*name).into(), FontId::proportional(13.), ink),
            p.layout_no_wrap(
                value.clone(),
                FontId::proportional(16.),
                palette::GOLD_BRIGHT,
            ),
        )
    });
    let used = laid
        .iter()
        .map(|(_, name, value)| 24. + name.size().x + value.size().x)
        .sum::<f32>();
    let gap = ((width - used) / 2.).min(28.);
    if gap < 7. {
        let words = traits.map(|(_, name, value)| format!("{name} {value}"));
        ui.label(egui::RichText::new(words.join(" · ")).size(13.).color(ink));
        return;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.), egui::Sense::hover());
    let p = ui.painter();
    let mut at = rect.left_center() + vec2(8., 0.);
    for (mark, name, value) in laid {
        paint_mark(p, at, mark);
        let x = at.x + 12.;
        let number = x + name.size().x + 4.;
        at.x = number + value.size().x + gap + 8.;
        p.galley(pos2(x, at.y - name.size().y / 2.), name, ink);
        p.galley(
            pos2(number, at.y - value.size().y / 2.),
            value,
            palette::GOLD_BRIGHT,
        );
    }
}

enum Stats {
    Unit(UnitStats, Option<String>),
    Building(String),
}

fn stats_line(session: &SimSession, entity: &EntitySnapshot) -> Option<Stats> {
    let info = session.info.as_ref()?;
    match entity.entity_type {
        EntityType::Unit(unit) => {
            let def = info.unit_def_of(entity.owner, unit)?;
            let mods = session
                .current
                .as_ref()
                .and_then(|snapshot| {
                    let owner = entity.owner?;
                    let player = snapshot.players.iter().find(|p| p.id == owner)?;
                    Some(info.modifiers(player, snapshot))
                })
                .unwrap_or_default();
            Some(Stats::Unit(
                UnitStats::new(def, &mods),
                def.signature.as_ref().map(|s| s.detail.clone()),
            ))
        }
        EntityType::Building(_) => building_report(session, entity).map(Stats::Building),
        EntityType::ResourceNode(_) => None,
    }
}

fn entity_tooltip(ui: &mut egui::Ui, entity: &EntitySnapshot, name: &str, stats: Option<&Stats>) {
    tooltip::heading(ui, &format!("{name} #{}", entity.id.0), None);
    if let Some(Stats::Unit(unit, signature)) = stats {
        unit.show(ui, entity.health);
        if let Some(detail) = signature {
            tooltip::line(ui, detail, palette::GOLD_BRIGHT);
        }
    } else {
        if let Some((current, max)) = entity.health {
            tooltip::line(ui, &format!("Health {current} / {max}"), palette::PARCHMENT);
        }
        if let Some(Stats::Building(report)) = stats {
            tooltip::line(ui, report, palette::PARCHMENT);
        }
    }
}

fn building_report(session: &SimSession, entity: &EntitySnapshot) -> Option<String> {
    let info = session.info.as_ref()?;
    let EntityType::Building(building) = entity.entity_type else {
        return None;
    };
    let def = info.building_def(building)?;
    if def.is_wonder() && entity.construction.is_none() {
        return Some("Wonder · can't be attacked".to_owned());
    }
    // Soldiers garrisoned in it (a castle's).
    let inside = session.current.as_ref().map(|snapshot| {
        snapshot
            .entities
            .iter()
            .filter(|e| e.inside == Some(entity.id))
            .count() as u32
    });
    let stats = building_stats(def, inside);
    let shoots = armed_range(session, entity)
        .or_else(|| gate_range(session, entity))
        .map(|range| ("Shoots", range))
        .or_else(|| Some(("Shoots aircraft", anti_air_range(session, entity)?)))
        .map(|(shoots, range)| {
            let range = super::command_card::format_range_tiles(range);
            format!("{shoots} · Range {range}")
        });
    let parts: Vec<String> = stats.into_iter().chain(shoots).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// How far a town center shoots, while a finished temple of its owner's in
/// its city arms it (as `armed_town_centers` in the sim works it out).
fn armed_range(session: &SimSession, entity: &EntitySnapshot) -> Option<f32> {
    if entity.entity_type != EntityType::Building(shared::BuildingType::TownCenter)
        || entity.construction.is_some()
    {
        return None;
    }
    let (info, snapshot) = (session.info.as_ref()?, session.current.as_ref()?);
    let owner = entity.owner?;
    let player = snapshot.players.iter().find(|p| p.id == owner)?;
    let attack = snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(owner) && e.construction.is_none())
        .filter(|e| e.assimilating.is_none())
        .filter_map(|e| match e.entity_type {
            EntityType::Building(kind) => Some((e, info.building_def(kind)?.arms_city?)),
            _ => None,
        })
        .find(|(e, _)| {
            info.territory()
                .city_at(owner, e.position[0], e.position[2])
                .is_some_and(|city| city.id == entity.id.0)
        })?
        .1;
    Some(attack.range + info.modifiers(player, snapshot).city_range_bonus as f32)
}

/// Range of the owner's highest gate tier, as in `tower_volleys`.
fn gate_range(session: &SimSession, entity: &EntitySnapshot) -> Option<f32> {
    if entity.entity_type != EntityType::Building(shared::BuildingType::Gate)
        || entity.construction.is_some()
        || entity.gate_upgrades.is_empty()
    {
        return None;
    }
    let def = session
        .info
        .as_ref()?
        .building_def(shared::BuildingType::Gate)?;
    def.highest_gate_attack(&entity.gate_upgrades)
        .map(|attack| attack.range)
}

/// How far an anti-air gun shoots in its owner's age.
fn anti_air_range(session: &SimSession, entity: &EntitySnapshot) -> Option<f32> {
    let EntityType::Building(kind) = entity.entity_type else {
        return None;
    };
    let (info, snapshot) = (session.info.as_ref()?, session.current.as_ref()?);
    let owner = snapshot
        .players
        .iter()
        .find(|p| Some(p.id) == entity.owner)?;
    let gun = info
        .building_def(kind)?
        .anti_air_for(|age| info.tech_tree().age_reached(&owner.current_age.0, age))?;
    entity.construction.is_none().then_some(gun.range)
}

/// "Armour 4 · Garrison 3 / 10": a building's armour, and for one that
/// holds a garrison, how many of how many are `inside`.
fn building_stats(def: &shared::BuildingDef, inside: Option<u32>) -> Option<String> {
    let mut parts = Vec::new();
    if def.armor > 0 {
        parts.push(format!("Armour {}", def.armor));
    }
    if let Some(garrison) = &def.garrison {
        parts.push(format!(
            "Garrison {} / {}",
            inside.unwrap_or(0),
            garrison.capacity
        ));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Whether it is fighting, or (a building just taken) still settling in.
fn combat_line(entity: &EntitySnapshot, tick_rate: u32) -> Option<String> {
    if let Some(left) = entity.assimilating {
        return Some(format!(
            "Assimilating · {} s",
            left.div_ceil(tick_rate.max(1))
        ));
    }
    // What a squadron is about says more.
    let combat = entity.combat.filter(|_| entity.air.is_none())?;
    Some(
        if combat.in_range {
            "Fighting"
        } else {
            "Charging"
        }
        .to_owned(),
    )
}

/// Show the farm limit with jobs in the compact view and services in the ledger.
fn city_summary(
    session: &SimSession,
    entity: &EntitySnapshot,
    jobs: Option<String>,
) -> Option<String> {
    use shared::BuildingType;
    if entity.entity_type != EntityType::Building(shared::BuildingType::TownCenter)
        || entity.construction.is_some()
    {
        return None;
    }
    let (info, snapshot) = (session.info.as_ref()?, session.current.as_ref()?);
    let owner = entity.owner?;
    let territory = info.territory();
    // Foundations count toward the farm limit but not toward growth.
    let farms = snapshot
        .entities
        .iter()
        .filter(|e| {
            e.owner == Some(owner)
                && e.entity_type == EntityType::Building(BuildingType::Farm)
                && territory
                    .city_at(owner, e.position[0], e.position[2])
                    .is_some_and(|c| c.id == entity.id.0)
        })
        .count();
    let mut parts = vec![match info.building_def(BuildingType::Farm)?.per_city {
        Some(limit) => format!("Farms {farms} / {limit}"),
        None => format!("Farms {farms}"),
    }];
    if let Some(jobs) = jobs {
        parts.push(jobs);
        return Some(parts.join(" · "));
    }
    for (kind, name) in [
        (BuildingType::Granary, "granary"),
        (BuildingType::LumberMill, "lumber mill"),
        (BuildingType::Smelter, "smelter"),
        (BuildingType::Refinery, "refinery"),
        (BuildingType::Market, "market"),
        (shared::BuildingType::Temple, "temple"),
    ] {
        if info.city_has(entity.id, kind) {
            parts.push(name.to_owned());
        }
    }
    Some(parts.join(" · "))
}

/// The kinds of thing in a selection, each with where its members are in it,
/// in the order they were selected and never across owners.
fn kinds(entities: &[EntitySnapshot]) -> Vec<Vec<usize>> {
    let mut kinds: Vec<Vec<usize>> = Vec::new();
    for (i, entity) in entities.iter().enumerate() {
        let same = |kind: &Vec<usize>| {
            let first = &entities[kind[0]];
            shown_as(first) == shown_as(entity) && first.owner == entity.owner
        };
        match kinds.iter_mut().find(|kind| same(kind)) {
            Some(kind) => kind.push(i),
            None => kinds.push(vec![i]),
        }
    }
    kinds
}

/// Several things at once: a portrait each while they all fit, or else a
/// tile for each kind. Forty small portraits say less than "24 hoplites,
/// 12 archers and 4 catapults", and a click on a kind selects only those.
struct Group {
    /// Who each tile stands for.
    tiles: Vec<Vec<usize>>,
    columns: usize,
    side: f32,
    count: usize,
}

impl Group {
    fn plan(entities: &[EntitySnapshot], width: f32, room: f32) -> Self {
        let kinds = kinds(entities);
        let one_by_one = Self::grid(entities.len(), width, room, EACH);
        // One kind has nothing to be told apart by: its units scroll.
        let (tiles, (columns, side)) = match one_by_one {
            Ok(grid) => (None, grid),
            Err(grid) if kinds.len() == 1 => (None, grid),
            Err(_) => {
                let grid = Self::grid(kinds.len(), width, room, KIND);
                (Some(kinds), grid.unwrap_or_else(|grid| grid))
            }
        };
        Self {
            tiles: tiles.unwrap_or_else(|| (0..entities.len()).map(|i| vec![i]).collect()),
            columns,
            side,
            count: entities.len(),
        }
    }

    /// Columns and side for `count` portraits, as large as they can be with
    /// every row in `room`: `Err` with the smallest if they don't all fit.
    fn grid(
        count: usize,
        width: f32,
        room: f32,
        (largest, smallest): (f32, f32),
    ) -> Result<(usize, f32), (usize, f32)> {
        let side = |columns: usize| ((width + GAP) / columns as f32 - GAP).min(largest);
        let mut columns = 1;
        while side(columns + 1) >= largest {
            columns += 1;
        }
        loop {
            let side = side(columns);
            if Self::rows(count, columns, side) <= room {
                return Ok((columns, side));
            }
            if (width + GAP) / (columns + 1) as f32 - GAP < smallest {
                return Err((columns, side));
            }
            columns += 1;
        }
    }

    fn rows(count: usize, columns: usize, side: f32) -> f32 {
        count.div_ceil(columns) as f32 * (side + HEALTH_STRIP + GAP) - GAP
    }

    fn height(&self) -> f32 {
        COUNT_LINE + Self::rows(self.tiles.len(), self.columns, self.side)
    }

    /// Where a tile goes in an area that starts at `top`.
    fn tile(&self, top: egui::Pos2, index: usize) -> Rect {
        let place = vec2((index % self.columns) as f32, (index / self.columns) as f32);
        let stride = vec2(self.side + GAP, self.side + HEALTH_STRIP + GAP);
        Rect::from_min_size(top + place * stride, vec2(self.side, self.side))
    }

    /// Draw it. Who is left selected, after a click on a tile.
    fn show(
        &self,
        ui: &mut egui::Ui,
        entities: &[EntitySnapshot],
        portraits: &[Option<theme::Portrait>],
        names: &Names,
        session: &SimSession,
    ) -> Option<Vec<EntityId>> {
        let width = ui.available_width();
        let title = Type::new(ui.ctx()).name(
            &format!("{} selected", self.count),
            width - DELETE_SIDE - GAP,
            palette::GOLD_BRIGHT,
        );
        ui.spacing_mut().item_spacing.y = 0.0;
        let (line, _) = ui.allocate_exact_size(vec2(width, COUNT_LINE - 4.0), egui::Sense::hover());
        ui.painter()
            .galley(line.left_top(), title, palette::GOLD_BRIGHT);
        ui.add_space(4.0);
        let mut picked = None;
        scroll(("members", entities[0].id)).show(ui, |ui| {
            let height = Self::rows(self.tiles.len(), self.columns, self.side);
            let (area, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
            for (i, tile) in self.tiles.iter().enumerate() {
                let rect = self.tile(area.min, i);
                if !ui.is_rect_visible(rect.expand(HEALTH_STRIP)) {
                    continue;
                }
                let first = &entities[tile[0]];
                let kind = (names.thing)(shown_as(first), first);
                let signature = match (session.info.as_ref(), first.entity_type) {
                    (Some(info), EntityType::Unit(unit)) => info
                        .unit_def_of(first.owner, unit)
                        .and_then(|d| d.signature.as_ref())
                        .map(|s| s.detail.as_str()),
                    _ => None,
                };
                let response = ui
                    .interact(
                        rect,
                        ui.id().with(("portrait", first.id.0)),
                        egui::Sense::click(),
                    )
                    .on_hover_ui(|ui| {
                        if let [_] = tile[..] {
                            let stats = stats_line(session, first);
                            entity_tooltip(ui, first, &kind, stats.as_ref());
                            tooltip::line(ui, "Click to select only this one.", palette::GOLD);
                        } else {
                            tooltip::heading(ui, &format!("{kind}  ×{}", tile.len()), None);
                            if let Some(detail) = signature {
                                tooltip::line(ui, detail, palette::GOLD_BRIGHT);
                            }
                            tooltip::line(ui, "Click to select only these.", palette::GOLD);
                        }
                    })
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                paint_portrait(
                    ui.painter(),
                    rect,
                    first,
                    portraits[tile[0]],
                    response.hovered(),
                    &kind,
                );
                if signature.is_some() {
                    theme::paint_signature(ui.painter(), rect);
                }
                if tile.len() > 1 {
                    paint_count(ui.painter(), rect, tile.len());
                }
                // A kind's bar is the health its units have between them.
                let (now, whole) = tile
                    .iter()
                    .filter_map(|&i| entities[i].health)
                    .fold((0, 0), |(a, b), (now, most)| (a + now, b + most));
                if whole > 0 {
                    let bar =
                        Rect::from_min_size(rect.left_bottom() + vec2(0., 3.), vec2(self.side, 4.));
                    theme::paint_meter(ui.painter(), bar, now as f32 / whole as f32);
                }
                if response.clicked() {
                    picked = Some(tile.iter().map(|&i| entities[i].id).collect());
                }
            }
        });
        picked
    }
}

/// How many a tile stands for, on a plaque in its corner.
fn paint_count(painter: &egui::Painter, tile: Rect, count: usize) {
    let text = painter.layout_no_wrap(
        format!("×{count}"),
        FontId::proportional(14.0),
        palette::GOLD_BRIGHT,
    );
    let size = text.size() + vec2(8.0, 1.0);
    let plaque = Rect::from_min_size(tile.right_bottom() - size, size);
    painter.rect_filled(
        plaque,
        egui::CornerRadius {
            nw: 4,
            ..Default::default()
        },
        Color32::from_black_alpha(205),
    );
    painter.galley(
        plaque.center() - text.size() / 2.0,
        text,
        palette::GOLD_BRIGHT,
    );
}

/// Only the art dissolves. Names, health and the frame follow the new unit at once.
/// Use the panel's identity, not the entity's: switching between two soldiers
/// with the same art shouldn't restart the fade.
fn unit_portrait(ui: &egui::Ui, center: egui::Pos2, side: f32, portrait: theme::Portrait) {
    let (previous, t) =
        super::motion::transition(ui.ctx(), ui.id().with("unit_face"), portrait, 0.160);
    let tint = Color32::WHITE.gamma_multiply(t * t * (3.0 - 2.0 * t));
    let p = ui.painter();
    if portrait.team.is_some() {
        let rect = Rect::from_center_size(center, vec2(side - 4.0, side - 4.0));
        if previous != portrait {
            previous.paint(p, rect, Color32::WHITE);
        }
        portrait.paint(p, rect, tint);
        p.rect_stroke(
            rect,
            2.0,
            Stroke::new(1.5, palette::GOLD),
            egui::StrokeKind::Inside,
        );
    } else {
        let layers = [
            Some((previous.base, Color32::WHITE)),
            previous.team,
            (previous != portrait).then_some((portrait.base, tint)),
        ];
        theme::paint_medallion_layers(p, center, side / 2.0 - 8.5, &layers, false);
    }
}

/// A portrait in a thin gold frame, or a team-coloured placeholder when the
/// entity has no portrait art yet.
fn paint_portrait(
    painter: &egui::Painter,
    rect: Rect,
    entity: &EntitySnapshot,
    texture: Option<theme::Portrait>,
    lit: bool,
    kind: &str,
) {
    match texture {
        Some(portrait) => portrait.paint(painter, rect, Color32::WHITE),
        None => {
            painter.rect_filled(rect, 2.0, palette::INK);
            let team = theme::team_color(entity.owner);
            theme::paint_diamond(painter, rect.center(), rect.width() * 0.3, team);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                kind.get(..1).unwrap_or("?"),
                FontId::proportional(rect.width() * 0.32),
                palette::PARCHMENT,
            );
        }
    }
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(
            if lit { 1.5 } else { 1.0_f32 },
            if lit {
                palette::GOLD
            } else {
                palette::GOLD_DIM
            },
        ),
        egui::StrokeKind::Inside,
    );
}

/// A soldier's stance, and whether it is on patrol: shown for the player's
/// own only.
fn standing_line(standing: shared::StandingOrders) -> String {
    let stance = standing.stance.label();
    if standing.patrol.is_some() {
        format!("On patrol, {}", stance.to_lowercase())
    } else {
        stance.to_owned()
    }
}

/// What the entity is doing, in a few words.
fn status_line(entity: &EntitySnapshot, names: &Names) -> Option<String> {
    if let Some(progress) = entity.construction {
        return Some(format!("Under construction · {:.0}%", progress * 100.0));
    }
    if let Some(queue) = entity.production_queue.as_ref() {
        if let Some(first) = queue.items.first() {
            let more = queue.items.len() - 1;
            let doing = match &first.kind {
                QueueKind::Unit(unit) => format!(
                    "Training {}",
                    (names.thing)(EntityType::Unit(*unit), entity)
                ),
                QueueKind::Research(id) => format!("Researching {}", (names.tech)(id)),
            };
            return Some(if more > 0 {
                format!("{doing} (+{more} queued)")
            } else {
                doing
            });
        }
    }
    if let Some(place) = entity.workplace.as_ref() {
        let boost = if place.city_boost > 0 {
            format!(" · +{}%", place.city_boost)
        } else {
            String::new()
        };
        // Knowledge comes from the scholars inside a university.
        let who = if place.resource == ResourceType::Knowledge {
            "scholars"
        } else {
            "workers"
        };
        return Some(format!(
            "{} of {} {who} · {}{boost}",
            place.workers,
            place.slots,
            resource_name(place.resource)
        ));
    }
    if let Some(fishing) = entity.fishing {
        return Some(
            if fishing.casting {
                "Casting nets · food and gold"
            } else {
                "Sailing to the fish"
            }
            .to_owned(),
        );
    }
    if entity.inside.is_some() {
        // A scholar in its university, or a soldier in a castle.
        return Some(
            if entity.entity_type == EntityType::Unit(UnitType::Scholar) {
                "Studying · knowledge"
            } else {
                "Garrisoned"
            }
            .to_owned(),
        );
    }
    if entity.exploring {
        return Some("Exploring".to_owned());
    }
    let citizen = entity.citizen.as_ref()?;
    Some(
        match citizen.activity {
            CitizenActivity::Idle => "Idle",
            CitizenActivity::ToSite => "Heading to build",
            CitizenActivity::Building => "Building",
            CitizenActivity::ToWork => "Heading to work",
            CitizenActivity::Working => "Working",
            CitizenActivity::ToShelter => "Seeking shelter",
            CitizenActivity::Sheltered => "Sheltered",
        }
        .to_owned(),
    )
}

/// Progress of construction, or of the item at the front of a building's
/// queue, 0..=1.
fn production_progress(entity: &EntitySnapshot) -> Option<f32> {
    if let Some(progress) = entity.construction {
        return Some(progress);
    }
    let item = entity.production_queue.as_ref()?.items.first()?;
    let total = item.total_ticks.max(1) as f32;
    Some(1.0 - item.ticks_remaining as f32 / total)
}

fn resource_name(resource: ResourceType) -> &'static str {
    resource.word()
}

/// A thing's name without the match's data: a unit's first tier's, as a
/// stand-in (`MatchInfo::name_of` names units by their owner's tier).
pub(crate) fn kind_label(kind: EntityType) -> &'static str {
    match kind {
        EntityType::Unit(UnitType::Citizen) => "Citizen",
        EntityType::Unit(UnitType::Infantry) => "Infantry",
        EntityType::Unit(UnitType::Archer) => "Archer",
        EntityType::Unit(UnitType::Cavalry) => "Cavalry",
        EntityType::Unit(UnitType::MountedArcher) => "Mounted Archer",
        EntityType::Unit(UnitType::FishingBoat) => "Fishing Boat",
        EntityType::Unit(UnitType::Warship) => "Galley",
        EntityType::Unit(UnitType::HeavyWarship) => "War Galley",
        EntityType::Unit(UnitType::Scholar) => "Scholar",
        EntityType::Unit(UnitType::Scout) => "Scout",
        EntityType::Unit(UnitType::Catapult) => "Catapult",
        EntityType::Unit(UnitType::Trebuchet) => "Trebuchet",
        EntityType::Unit(UnitType::Caravan) => "Caravan",
        EntityType::Unit(UnitType::Merchant) => "Merchant",
        EntityType::Unit(UnitType::Squadron) => "Squadron",
        EntityType::Building(shared::BuildingType::TownCenter) => "Small City",
        EntityType::Building(shared::BuildingType::Barracks) => "Barracks",
        EntityType::Building(shared::BuildingType::Farm) => "Farm",
        EntityType::Building(shared::BuildingType::LumberCamp) => "Lumber Camp",
        EntityType::Building(shared::BuildingType::Mine) => "Mine",
        EntityType::Building(shared::BuildingType::Library) => "Library",
        EntityType::Building(shared::BuildingType::Granary) => "Granary",
        EntityType::Building(shared::BuildingType::LumberMill) => "Lumber Mill",
        EntityType::Building(shared::BuildingType::Smelter) => "Smelter",
        EntityType::Building(shared::BuildingType::Refinery) => "Refinery",
        EntityType::Building(shared::BuildingType::Dockyard) => "Dockyard",
        EntityType::Building(shared::BuildingType::University) => "University",
        EntityType::Building(shared::BuildingType::Stable) => "Stable",
        EntityType::Building(shared::BuildingType::SiegeFactory) => "Siege Factory",
        EntityType::Building(shared::BuildingType::HangingGardens) => "Hanging Gardens",
        EntityType::Building(shared::BuildingType::GreatLibrary) => "Great Library",
        EntityType::Building(shared::BuildingType::Colossus) => "Colossus",
        EntityType::Building(shared::BuildingType::GreatPyramid) => "Great Pyramid",
        EntityType::Building(shared::BuildingType::TerracottaArmy) => "Terracotta Army",
        EntityType::Building(shared::BuildingType::GreatWall) => "Great Wall",
        EntityType::Building(shared::BuildingType::HagiaSophia) => "Hagia Sophia",
        EntityType::Building(shared::BuildingType::TajMahal) => "Taj Mahal",
        EntityType::Building(shared::BuildingType::GrandBazaar) => "Grand Bazaar",
        EntityType::Building(shared::BuildingType::RoyalObservatory) => "Royal Observatory",
        EntityType::Building(shared::BuildingType::Versailles) => "Versailles",
        EntityType::Building(shared::BuildingType::EiffelTower) => "Eiffel Tower",
        EntityType::Building(shared::BuildingType::StatueOfLiberty) => "Statue of Liberty",
        EntityType::Building(shared::BuildingType::HooverDam) => "Hoover Dam",
        EntityType::Building(shared::BuildingType::Kremlin) => "Kremlin",
        EntityType::Building(shared::BuildingType::HadronCollider) => "Large Hadron Collider",
        EntityType::Building(shared::BuildingType::Cosmodrome) => "Cosmodrome",
        EntityType::Building(shared::BuildingType::Wall) => "Wall",
        EntityType::Building(shared::BuildingType::Gate) => "Gate",
        EntityType::Building(shared::BuildingType::OilWell) => "Oil Well",
        EntityType::Building(shared::BuildingType::Castle) => "Castle",
        EntityType::Building(shared::BuildingType::Airfield) => "Airfield",
        EntityType::Building(shared::BuildingType::AntiAirGun) => "Anti-Air Gun",
        EntityType::Building(shared::BuildingType::MissileSilo) => "Missile Silo",
        EntityType::Building(shared::BuildingType::Market) => "Market",
        EntityType::Building(shared::BuildingType::Temple) => "Temple",
        EntityType::ResourceNode(ResourceType::Food) => "Fish",
        EntityType::ResourceNode(ResourceType::Gold) => "Gold",
        EntityType::ResourceNode(ResourceType::Knowledge) => "Knowledge",
        EntityType::ResourceNode(ResourceType::Wood) => "Tree",
        EntityType::ResourceNode(ResourceType::Stone) => "Mountain",
        EntityType::ResourceNode(ResourceType::Oil) => "Oil Seep",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::hud_bar::show_panel;
    use shared::{CitizenState, EntityId, ProductionQueueState, QueueItem, WorkplaceState};

    fn entity(kind: EntityType) -> EntitySnapshot {
        EntitySnapshot {
            id: EntityId::new(7),
            entity_type: kind,
            position: [0.0; 3],
            owner: Some(shared::PlayerId::PLAYER_1),
            health: Some((10, 25)),
            selected_by: Vec::new(),
            citizen: None,
            production_queue: None,
            construction: None,
            workplace: None,
            fishing: None,
            inside: None,
            exploring: false,
            combat: None,
            assimilating: None,
            trade: None,
            facing: None,
            vocation: None,
            standing: None,
            merchant: None,
            gate_upgrades: Vec::new(),
            air: None,
            air_base: None,
        }
    }

    fn tech(id: &str) -> String {
        format!("<{id}>")
    }

    fn thing(kind: EntityType, _: &EntitySnapshot) -> String {
        kind_label(kind).to_owned()
    }

    const NAMES: Names = Names {
        tech: &tech,
        thing: &thing,
    };

    #[test]
    fn the_portrait_crossfade_reverses_in_place_and_skips_a_gap_or_reduced_motion() {
        let ctx = egui::Context::default();
        let face = |id| theme::Portrait {
            base: egui::TextureId::User(id),
            team: None,
        };
        let frame = |ms: u32, portrait| {
            ctx.begin_pass(egui::RawInput {
                time: Some(f64::from(ms) / 1000.0),
                ..Default::default()
            });
            if let Some(portrait) = portrait {
                let ui = egui::Ui::new(
                    ctx.clone(),
                    egui::Id::new("selection"),
                    egui::UiBuilder::new(),
                );
                unit_portrait(&ui, pos2(60., 60.), 72., portrait);
            }
            let output = ctx.end_pass();
            let layers: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(m) => Some((m.texture_id, m.vertices[0].color.a())),
                    _ => None,
                })
                .collect();
            output.drop_without_applying_deltas();
            layers
        };
        let (a, b) = (face(1), face(2));
        assert_eq!(frame(0, Some(a)), [(a.base, 255)]);
        frame(10, Some(b));
        assert_eq!(frame(90, Some(b)), [(a.base, 255), (b.base, 128)]);
        assert_eq!(frame(90, Some(a)), [(b.base, 255), (a.base, 128)]);
        assert_eq!(frame(170, Some(a)), [(a.base, 255)]);
        frame(180, None);
        assert_eq!(frame(190, Some(b)), [(b.base, 255)]);
        let team = egui::TextureId::User(3);
        let layered = theme::Portrait {
            team: Some((team, Color32::RED)),
            ..a
        };
        frame(200, Some(layered));
        assert_eq!(
            frame(280, Some(layered)),
            [(b.base, 255), (a.base, 128), (team, 128)]
        );
        crate::ui::motion::set_reduced(&ctx, true);
        assert_eq!(frame(300, Some(layered)), [(a.base, 255), (team, 255)]);
    }

    #[test]
    fn signature_names_art_and_tooltips_follow_the_owner_of_a_remote_unit() {
        let setup = shared::SkirmishSetup {
            extra_humans: 1,
            ..Default::default()
        };
        let mut host = SimSession::default();
        host.start_skirmish(20, 3, &setup);
        let mut snapshot = host.current.take().unwrap();
        let mut client = SimSession::default();
        client.start_remote(20, 3, &setup, PlayerId::PLAYER_2);
        let player = &mut snapshot.players[0];
        player.ruler = Some(shared::Ruler {
            empire: "british".into(),
            leader: "elizabeth".into(),
        });
        player.researched_techs.push("archer_2".into());
        player.current_age = shared::AgeId::new("modern_age");
        player
            .researched_techs
            .extend(["cavalry_2", "cavalry_3", "cavalry_4"].map(String::from));
        snapshot.players[1].researched_techs = player.researched_techs.clone();
        client.keyframe(snapshot);
        let info = client.info.as_ref().unwrap();
        let troop = entity(EntityType::Unit(UnitType::Archer));
        assert_eq!(
            info.name_of(troop.entity_type, troop.owner).unwrap(),
            "English Longbowman"
        );
        assert_eq!(
            info.name_of(troop.entity_type, Some(client.player))
                .unwrap(),
            "Archer"
        );
        assert_eq!(info.look_era(troop.owner, UnitType::Archer), 2);
        assert_eq!(
            info.unit_look(troop.owner, UnitType::Archer),
            crate::session::UnitLook::Signature(shared::SignatureArt::Longbowman)
        );
        assert_eq!(
            info.unit_look(Some(client.player), UnitType::Archer),
            crate::session::UnitLook::Era(2)
        );
        let Some(Stats::Unit(stats, Some(details))) = stats_line(&client, &troop) else {
            panic!("missing signature")
        };
        assert_eq!(stats.range, Some(6.));
        assert_eq!(stats.health, 40);
        assert_eq!(stats.attack, 7, "Elizabeth's bonus applies");
        assert!(details.contains("Replaces Archer"));

        let tank = entity(EntityType::Unit(UnitType::Cavalry));
        assert_eq!(
            info.unit_look(tank.owner, UnitType::Cavalry),
            crate::session::UnitLook::Signature(shared::SignatureArt::Churchill)
        );
        assert_eq!(
            info.unit_look(Some(client.player), UnitType::Cavalry),
            crate::session::UnitLook::Era(4)
        );
        assert_eq!(
            info.name_of(tank.entity_type, tank.owner).unwrap(),
            "Churchill Tank"
        );
        let Some(Stats::Unit(stats, Some(details))) = stats_line(&client, &tank) else {
            panic!("missing modern signature")
        };
        assert_eq!(stats.armor, 5);
        assert_eq!(stats.range, Some(4.));
        assert!(details.contains("Replaces Tank") && details.contains("Modern Age"));
    }

    #[test]
    fn tooltip_stats_use_the_given_tier_and_do_not_arm_noncombatants() {
        let data = sim::GameData::embedded();
        let mut mods = sim::Modifiers {
            unit_attack_bonus: 2,
            ..Default::default()
        };
        mods.armor_bonus.insert(UnitType::Archer, 1);
        let def = data.unit_defs.for_tier(UnitType::Archer, 2).unwrap();
        let stats = UnitStats::new(def, &mods);
        assert_eq!(stats.health, def.hp);
        assert_eq!(stats.attack, def.attack + 2);
        assert_eq!(stats.armor, def.armor + 1);
        assert_eq!(stats.range, Some(def.attack_range));
        let trader = data.unit_defs.for_type(UnitType::Caravan).unwrap();
        assert_eq!(UnitStats::new(trader, &mods).attack, 0);
    }

    #[test]
    fn who_shoots_at_aircraft_says_how_far() {
        let mut defs = sim::GameData::embedded().unit_defs;
        let destroyer = defs.units.iter_mut().find(|def| def.flak.is_some());
        // (Its big guns reach as far, which would hide a mistake.)
        destroyer.unwrap().flak.as_mut().unwrap().range = 8.0;
        let flak = |unit, tier| {
            let def = defs.for_tier(unit, tier).unwrap();
            UnitStats::new(def, &sim::Modifiers::default()).flak
        };
        assert_eq!(flak(UnitType::Warship, 4), Some(8.0));
        assert_eq!(flak(UnitType::Warship, 3), None);
        // A Rifleman does it with the rifle.
        let rifle = defs.for_tier(UnitType::Archer, 3).unwrap().attack_range;
        assert_eq!(flak(UnitType::Archer, 3), Some(rifle));
        assert_eq!(flak(UnitType::Archer, 2), None);
        // That aircraft do goes without saying.
        assert_eq!(flak(UnitType::Squadron, 1), None);
    }

    #[test]
    fn kinds_keep_their_order_and_never_mix_owners() {
        let archer = entity(EntityType::Unit(UnitType::Archer));
        let infantry = entity(EntityType::Unit(UnitType::Infantry));
        let mut other = archer.clone();
        other.owner = None;
        assert_eq!(
            kinds(&[archer.clone(), infantry, archer.clone()]),
            [vec![0, 2], vec![1]]
        );
        assert_eq!(kinds(&[archer, other]), [vec![0], vec![1]]);
    }

    /// `counts` of each kind, turn by turn.
    fn army(counts: &[(UnitType, usize)]) -> Vec<EntitySnapshot> {
        let units = counts
            .iter()
            .flat_map(|&(unit, count)| std::iter::repeat_n(unit, count));
        units
            .enumerate()
            .map(|(i, unit)| EntitySnapshot {
                id: EntityId::new(i as u64 + 1),
                ..entity(EntityType::Unit(unit))
            })
            .collect()
    }

    #[test]
    fn a_large_army_gets_a_tile_for_each_kind_and_never_scrolls() {
        let forty = army(&[
            (UnitType::Infantry, 14),
            (UnitType::Archer, 12),
            (UnitType::Cavalry, 8),
            (UnitType::Catapult, 4),
            (UnitType::Scout, 2),
        ]);
        for (width, room) in [(232., 160.), (180., 117.)] {
            let group = Group::plan(&forty, width, room);
            assert_eq!(group.tiles.len(), 5);
            assert_eq!(group.count, 40);
            assert!(group.height() - COUNT_LINE <= room, "{width}");
            // A squad shows each of its soldiers.
            let squad = Group::plan(&forty[..6], width, room);
            assert_eq!(squad.tiles.len(), 6);
            assert!(squad.height() - COUNT_LINE <= room, "{width}");
        }
        // Of one kind there is nothing to tell apart: they all have one.
        let alike = Group::plan(&army(&[(UnitType::Archer, 40)]), 232., 160.);
        assert_eq!(alike.tiles.len(), 40);
    }

    #[test]
    fn a_click_narrows_a_group_to_one_or_to_a_kind() {
        let section = Rect::from_min_size(pos2(24., 400.), vec2(256., 206.));
        let inner = section.shrink2(crate::ui::hud_bar::WELL_MARGIN);
        let click = |army: &[EntitySnapshot], index: usize| {
            let ctx = egui::Context::default();
            let group = Group::plan(army, inner.width(), inner.height() - COUNT_LINE);
            let top = inner.min + vec2(0., COUNT_LINE);
            let at = group.tile(top, index).center();
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: default(),
            };
            let mut picked = None;
            for event in [None, None, Some(button(true)), Some(button(false))] {
                let mut events = vec![egui::Event::PointerMoved(at)];
                events.extend(event);
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 640.))),
                    events,
                    ..default()
                });
                let mode = Default::default();
                show_panel(&ctx, "selection_panel", section, mode, |ui, _| {
                    let art = vec![None; army.len()];
                    let session = SimSession::default();
                    if let Some(ids) = group.show(ui, army, &art, &NAMES, &session) {
                        picked = Some(ids);
                    }
                    assert!(!delete_button(ui, &Keys::default()));
                });
                ctx.end_pass().drop_without_applying_deltas();
            }
            picked
        };
        let few = army(&[(UnitType::Archer, 2), (UnitType::Infantry, 1)]);
        assert_eq!(click(&few, 1), Some(vec![few[1].id]));
        let many = army(&[(UnitType::Archer, 20), (UnitType::Infantry, 20)]);
        let infantry: Vec<_> = many[20..].iter().map(|soldier| soldier.id).collect();
        assert_eq!(click(&many, 1), Some(infantry));
    }

    #[test]
    fn nothing_a_box_says_is_cut_off() {
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput::default());
        let text = Type::new(&ctx);
        let mut city = entity(EntityType::Building(shared::BuildingType::TownCenter));
        city.health = Some((2400, 2400));
        city.production_queue = Some(ProductionQueueState::default());
        for width in [300., 232., 180., 150.] {
            let lines = Lines {
                city: Some("Farms 5 / 6 · 21/25 jobs filled"),
                overview: true,
                city_name: Some("Constantinople"),
                stats: Some(Stats::Building("Armour 2 · Shoots · Range 8".to_owned())),
                fight: Some("Assimilating · 41 s"),
                rival: None,
                trade: None,
                standing: None,
                note: Some("Reach the Medieval Age for a Large City"),
                aside: &["Right-click it with citizens to help build.".to_owned()],
                queues: true,
                deletable: false,
            };
            let card = Card::plan(&text, &city, &NAMES, lines, width);
            let widest = |rows: &[Row]| {
                rows.iter()
                    .map(|row| match row {
                        Row::Text(text) => text.size().x,
                        Row::Size(text) => text.size().x + card.overview.x,
                        _ => 0.0,
                    })
                    .fold(0.0, f32::max)
            };
            assert!(card.name.size().x <= card.column, "{width}");
            assert!(widest(&card.beside) <= card.column, "{width}");
            assert!(widest(&card.below) <= width, "{width}");
            // Beside the portrait there is one line and the health.
            assert_eq!(card.beside.len(), 2);
        }
        ctx.end_pass().drop_without_applying_deltas();
    }

    #[test]
    fn a_heavy_warships_fallback_name_is_its_first_tier() {
        assert_eq!(
            kind_label(EntityType::Unit(UnitType::HeavyWarship)),
            "War Galley"
        );
    }

    #[test]
    fn status_describes_work_construction_and_queues() {
        let mut citizen = entity(EntityType::Unit(UnitType::Citizen));
        citizen.citizen = Some(CitizenState {
            activity: CitizenActivity::Working,
            building: Some(EntityId::new(3)),
            facing: None,
        });
        assert_eq!(status_line(&citizen, &NAMES).as_deref(), Some("Working"));

        let mut farm = entity(EntityType::Building(shared::BuildingType::Farm));
        farm.workplace = Some(WorkplaceState {
            resource: ResourceType::Food,
            workers: 1,
            slots: 2,
            city_boost: 0,
            nodes: vec![],
        });
        assert_eq!(
            status_line(&farm, &NAMES).as_deref(),
            Some("1 of 2 workers · food")
        );
        farm.workplace.as_mut().unwrap().city_boost = 25;
        assert_eq!(
            status_line(&farm, &NAMES).as_deref(),
            Some("1 of 2 workers · food · +25%")
        );

        let mut university = entity(EntityType::Building(shared::BuildingType::University));
        university.workplace = Some(WorkplaceState {
            resource: ResourceType::Knowledge,
            workers: 2,
            slots: 6,
            city_boost: 0,
            nodes: vec![],
        });
        assert_eq!(
            status_line(&university, &NAMES).as_deref(),
            Some("2 of 6 scholars · knowledge")
        );
        farm.construction = Some(0.25);
        assert_eq!(
            status_line(&farm, &NAMES).as_deref(),
            Some("Under construction · 25%")
        );
        assert_eq!(production_progress(&farm), Some(0.25));

        let mut library = entity(EntityType::Building(shared::BuildingType::Library));
        library.production_queue = Some(ProductionQueueState {
            rally: None,
            items: vec![
                QueueItem {
                    kind: QueueKind::Research("irrigation".into()),
                    ticks_remaining: 25,
                    total_ticks: 100,
                },
                QueueItem {
                    kind: QueueKind::Research("classical_age".into()),
                    ticks_remaining: 100,
                    total_ticks: 100,
                },
            ],
        });
        assert_eq!(
            status_line(&library, &NAMES).as_deref(),
            Some("Researching <irrigation> (+1 queued)")
        );
        assert_eq!(production_progress(&library), Some(0.75));
    }

    #[test]
    fn a_scholar_let_out_is_shown_as_a_scholar() {
        let citizen = entity(EntityType::Unit(UnitType::Citizen));
        assert_eq!(shown_as(&citizen), EntityType::Unit(UnitType::Citizen));
        let let_out = EntitySnapshot {
            vocation: Some(UnitType::Scholar),
            ..citizen
        };
        assert_eq!(shown_as(&let_out), EntityType::Unit(UnitType::Scholar));
        // It still does a citizen's work, and says so.
        let working = EntitySnapshot {
            citizen: Some(CitizenState {
                activity: CitizenActivity::Working,
                building: None,
                facing: None,
            }),
            ..let_out
        };
        assert_eq!(status_line(&working, &NAMES).as_deref(), Some("Working"));
    }

    #[test]
    fn a_soldiers_line_gives_its_stance_and_its_patrol() {
        let standing = |stance, patrol| shared::StandingOrders { stance, patrol };
        assert_eq!(
            standing_line(standing(shared::Stance::Defensive, None)),
            "Defensive"
        );
        assert_eq!(
            standing_line(standing(
                shared::Stance::HoldGround,
                Some([[0.0, 0.0], [5.0, 0.0]])
            )),
            "On patrol, hold ground"
        );
    }

    #[test]
    fn combat_line_shows_fighting_and_settling_in() {
        let mut soldier = entity(EntityType::Unit(UnitType::Infantry));
        assert_eq!(combat_line(&soldier, 20), None);
        soldier.combat = Some(shared::CombatState {
            target: EntityId::new(9),
            strikes: 2,
            in_range: false,
        });
        assert_eq!(combat_line(&soldier, 20).as_deref(), Some("Charging"));
        soldier.combat.as_mut().unwrap().in_range = true;
        assert_eq!(combat_line(&soldier, 20).as_deref(), Some("Fighting"));

        let mut town = entity(EntityType::Building(shared::BuildingType::TownCenter));
        town.assimilating = Some(41 * 20 - 5);
        assert_eq!(
            combat_line(&town, 20).as_deref(),
            Some("Assimilating · 41 s")
        );
    }

    #[test]
    fn a_castles_stats_count_its_garrison() {
        let data = sim::GameData::embedded();
        let castle = data
            .building_defs
            .for_type(shared::BuildingType::Castle)
            .unwrap();
        assert_eq!(
            building_stats(castle, Some(3)).as_deref(),
            Some("Armour 4 · Garrison 3 / 10")
        );
        let farm = data
            .building_defs
            .for_type(shared::BuildingType::Farm)
            .unwrap();
        assert_eq!(building_stats(farm, Some(3)), None);
    }

    #[test]
    fn a_fitted_gates_stats_give_its_range() {
        let mut session = SimSession::default();
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            crate::session::DEFAULT_SEED,
            &shared::SkirmishSetup::default(),
        );
        let mut gate = entity(EntityType::Building(shared::BuildingType::Gate));
        assert_eq!(gate_range(&session, &gate), None);
        gate.gate_upgrades = vec![shared::GateUpgrade::Arrows];
        assert_eq!(gate_range(&session, &gate), Some(6.0));
        assert_eq!(
            building_report(&session, &gate).as_deref(),
            Some("Armour 3 · Shoots · Range 6")
        );
    }
}
