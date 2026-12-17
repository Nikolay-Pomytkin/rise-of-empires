//! Selection, in the command bar's right section. Fed by snapshot fields,
//! not sim components.
//!
//! One selected entity shows a large portrait with its health and what it is
//! doing. Several show a grid of small portraits; clicking one narrows the
//! selection to it.

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Stroke};
use shared::{
    CitizenActivity, EntityId, EntitySnapshot, EntityType, GameCommand, QueueKind, ResourceType,
    UnitType,
};

use super::theme::{self, palette};
use crate::input::SelectionState;
use crate::render::ArtAssets;
use crate::session::SimSession;

/// Portrait size for a single selection.
const LARGE: f32 = 116.0;
/// Portrait size in the multi-selection grid, and the gap between cells.
const SMALL: f32 = 52.0;
const GAP: f32 = 6.0;
/// Grid rows that fit in the well under the title.
const GRID_ROWS: usize = 2;
/// The Delete button, in the panel's top right corner.
const DELETE_SIDE: f32 = 20.0;
const DELETE_TIP: &str = "Delete (Delete key): kill the selected units at once, to make room \
     under the population limit. Nothing is refunded.";

pub fn ui_selection_panel(
    mut contexts: EguiContexts,
    mut selection: ResMut<SelectionState>,
    mut session: NonSendMut<SimSession>,
    art: Option<Res<ArtAssets>>,
    cultures: Res<crate::game_state::PlayerCultures>,
    settings: Res<crate::settings::Settings>,
    cities: Res<crate::cities::CityNames>,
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
        [one] => trade_line(&session, one, &cities),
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
    let rival = |entity: &EntitySnapshot| {
        entity
            .owner
            .filter(|owner| *owner != me && !owner.is_neutral())
            .map(|owner| format!("Player {}", owner.0))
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
    let well = super::bar_layout(ctx.viewport_rect(), &settings).selection;

    let mut delete = false;
    let watching = session.watching();
    super::hud_bar::show_panel(ctx, "selection_panel", well, |ui, width| {
        if let Some(report) = overview.as_ref().filter(|_| ledger.is_some()) {
            super::planning::city_overview(
                ui,
                width,
                city_name.as_deref().unwrap_or(report.size.name()),
                report,
                city.as_deref(),
            );
            if super::planning::overview_button(ui, true) {
                *ledger = None;
            }
            return;
        }
        match selected.as_slice() {
            [] => empty_state(ui, width, watching),
            [one] => single(
                ui,
                one,
                portraits[0],
                width,
                &names,
                Lines {
                    city: city.as_deref(),
                    overview: town_id.is_some(),
                    city_name: city_name.as_deref(),
                    stats: stats.as_deref(),
                    fight: fight.as_deref(),
                    rival: rival(one).as_deref(),
                    trade: trade.as_deref(),
                    standing: standing.as_deref(),
                    note: note.as_deref(),
                },
            ),
            many => {
                if let Some(index) = grid(ui, many, &portraits, width, &names) {
                    selection.select(vec![many[index].id]);
                }
            }
        }
        if town_id.is_some() && super::planning::overview_button(ui, false) {
            *ledger = town_id;
        }
        // Over what is under it, so it takes the pointer.
        if !doomed.is_empty() {
            delete = delete_button(ui);
        }
    });
    // Behind the pause menu, or while a local match waits for its art or
    // its tips, it takes no orders (as the command card).
    let waiting = (art_loading.0 || tips.holds()) && !session.remote;
    let running = *state.get() == crate::game_state::GameState::InGame && !waiting;
    if delete && running {
        session.enqueue(GameCommand::Delete { entities: doomed });
    }
}

/// A small cross in the panel's top right corner, which deletes the
/// selected units of the player's own. Whether it was clicked.
fn delete_button(ui: &mut egui::Ui) -> bool {
    let corner = ui.max_rect().right_top();
    let rect = Rect::from_min_size(
        pos2(corner.x - DELETE_SIDE, corner.y),
        vec2(DELETE_SIDE, DELETE_SIDE),
    );
    let response = ui
        .interact(rect, ui.id().with("delete"), egui::Sense::click())
        .on_hover_text(DELETE_TIP)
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

fn title(ui: &mut egui::Ui, text: &str, width: f32, color: Color32) {
    let galley = theme::display_galley(ui, text, 15.0, 1.0, color);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), egui::Sense::hover());
    ui.painter().galley(
        rect.left_center() - vec2(0.0, galley.size().y / 2.0),
        galley,
        color,
    );
}

/// What to do with nothing selected; a replay takes no orders, so there
/// only looking.
fn empty_state(ui: &mut egui::Ui, width: f32, watching: bool) {
    title(ui, "Nothing Selected", width, palette::PARCHMENT_DIM);
    ui.add_space(4.0);
    let hints: &[&str] = if watching {
        &[
            "Click a unit or building to look at it",
            "Drag to box select · Shift adds to the selection",
        ]
    } else {
        &[
            "Click a unit or building to select it",
            "Drag to box select · Shift adds to the selection",
            "Right click to move, build, work or attack",
        ]
    };
    for &hint in hints {
        ui.label(
            egui::RichText::new(hint)
                .size(11.5)
                .color(palette::PARCHMENT_DIM),
        );
    }
}

/// Display names for what is selected.
struct Names<'a> {
    /// Research, by id: "Classical Age", "Militia Drill".
    tech: &'a dyn Fn(&str) -> String,
    /// A unit, by its owner's tier, or a building.
    thing: &'a dyn Fn(EntityType, &EntitySnapshot) -> String,
}

/// Lines under a single selection's name, where they apply.
struct Lines<'a> {
    /// Leave room for the overview button in the title row.
    overview: bool,
    /// A town center's city: its farms and improvements.
    city: Option<&'a str>,
    /// A town center's city: its name, which titles the panel.
    city_name: Option<&'a str>,
    /// Attack, armour and range.
    stats: Option<&'a str>,
    /// Fighting, or settling in after capture.
    fight: Option<&'a str>,
    /// Whose it is, when it is a rival's.
    rival: Option<&'a str>,
    /// A caravan's route.
    trade: Option<&'a str>,
    /// A soldier's stance and patrol.
    standing: Option<&'a str>,
    /// What the player can do with it that nothing else shows.
    note: Option<&'a str>,
}

/// What an entity is shown as, by name and portrait: a citizen let out of
/// the building it worked inside goes by what it was (a scholar), and is a
/// citizen in the line below.
fn shown_as(entity: &EntitySnapshot) -> EntityType {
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
        "Right click a {} to send it back in.",
        home.name.to_lowercase()
    ))
}

/// Large portrait on the left; name, health and activity on the right.
fn single(
    ui: &mut egui::Ui,
    entity: &EntitySnapshot,
    portrait: Option<theme::Portrait>,
    width: f32,
    names: &Names,
    lines: Lines,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, LARGE + 8.0), egui::Sense::hover());
    let side = if lines.overview {
        (width - 218.).clamp(0., LARGE)
    } else {
        LARGE
    };
    let frame = Rect::from_min_size(rect.min + vec2(0.0, 4.0), vec2(side, side));
    let kind = (names.thing)(shown_as(entity), entity);
    if side > 30. {
        paint_portrait(ui.painter(), frame, entity, portrait, true, &kind);
    }

    let painter = ui.painter();
    let left = if side > 30. {
        frame.right() + 14.0
    } else {
        rect.left()
    };
    let text_width = rect.right() - left;
    let galley = theme::display_galley_within(
        ui,
        lines.city_name.unwrap_or(&kind),
        16.0,
        1.0,
        palette::GOLD_BRIGHT,
        if lines.overview {
            (text_width - 98.).max(1.)
        } else {
            text_width
        },
    );
    painter.galley(pos2(left, frame.top()), galley, palette::GOLD_BRIGHT);
    // What it is, when it goes by another name: a town center under its
    // city's, a citizen who is a scholar.
    let is_a = match (lines.city_name, entity.vocation) {
        (Some(_), _) => Some(kind.clone()),
        (None, Some(_)) => Some((names.thing)(entity.entity_type, entity)),
        (None, None) => None,
    };
    let id = match is_a {
        Some(is_a) => format!("{is_a} · #{}", entity.id.0),
        None => format!("#{}", entity.id.0),
    };
    let (tag, tag_colour) = match lines.rival {
        Some(owner) => (format!("{owner}'s · {id}"), theme::team_color(entity.owner)),
        None => (id, palette::PARCHMENT_DIM),
    };
    painter.text(
        pos2(left, frame.top() + 24.0),
        Align2::LEFT_TOP,
        tag,
        FontId::proportional(11.0),
        tag_colour,
    );

    let mut y = frame.top() + 46.0;
    if let Some((current, max)) = entity.health {
        let meter = Rect::from_min_size(pos2(left, y), vec2((text_width - 70.0).max(40.0), 7.0));
        theme::paint_meter(painter, meter, current as f32 / max.max(1) as f32);
        painter.text(
            pos2(meter.right() + 8.0, meter.center().y),
            Align2::LEFT_CENTER,
            format!("{current} / {max}"),
            FontId::proportional(11.5),
            palette::PARCHMENT,
        );
        y += 18.0;
    }

    if let Some(fight) = lines.fight {
        painter.text(
            pos2(left, y),
            Align2::LEFT_TOP,
            fight,
            FontId::proportional(12.0),
            palette::DANGER,
        );
        y += 18.0;
    }
    if let Some(status) = status_line(entity, names)
        .or(lines.trade.map(str::to_owned))
        .or(lines.standing.map(str::to_owned))
    {
        painter.text(
            pos2(left, y),
            Align2::LEFT_TOP,
            status,
            FontId::proportional(12.0),
            palette::BONUS,
        );
        y += 18.0;
    }
    if let Some(progress) = production_progress(entity) {
        let bar = Rect::from_min_size(pos2(left, y + 2.0), vec2(text_width.min(160.0), 5.0));
        theme::paint_meter(painter, bar, progress);
        y += 12.0;
    }
    for line in [lines.stats, lines.city, lines.note].into_iter().flatten() {
        painter.text(
            pos2(left, y),
            Align2::LEFT_TOP,
            line,
            FontId::proportional(12.0),
            palette::PARCHMENT,
        );
        y += 18.0;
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
    let per_minute = def.per_minute * percent / 100;
    Some(format!(
        "Camped at the {} · {per_minute} {} a minute",
        def.name.to_lowercase(),
        def.resource.word()
    ))
}

/// A caravan's route: "Trading with Lyon · 3 gold a trip", or that it has
/// none.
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
    let pay = shared::paid_per_trip(shared::route_tiles(home, away), bonus);
    // The far end's city: its own town center, or the one whose city a
    // market stands in.
    let city = entity
        .owner
        .and_then(|owner| info.territory().city_at(owner, away.0, away.1))
        .and_then(|claim| cities.of(EntityId(claim.id)))
        .unwrap_or("another city");
    Some(match pay {
        0 => format!("Trading with {city} · too near to pay"),
        1 => format!("Trading with {city} · 1 gold a trip"),
        _ => format!("Trading with {city} · {pay} gold a trip"),
    })
}

/// "Attack 6 · Armour 1 · Range 5" for a unit that fights (at its tier);
/// a building's armour.
fn stats_line(session: &SimSession, entity: &EntitySnapshot) -> Option<String> {
    let info = session.info.as_ref()?;
    match entity.entity_type {
        EntityType::Unit(unit) => {
            let def = info.unit_def_of(entity.owner, unit)?;
            if !def.fights() {
                return None;
            }
            let mut parts = vec![
                format!("Attack {}", def.attack),
                format!("Armour {}", def.armor),
            ];
            if def.is_ranged() {
                parts.push(format!("Range {}", def.attack_range));
            }
            Some(parts.join(" · "))
        }
        EntityType::Building(building) => {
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
            match armed_range(session, entity).or_else(|| gate_range(session, entity)) {
                Some(range) => Some(
                    stats
                        .into_iter()
                        .chain([format!(
                            "Shoots · Range {}",
                            super::command_card::format_range_tiles(range)
                        )])
                        .collect::<Vec<_>>()
                        .join(" · "),
                ),
                None => stats,
            }
        }
        EntityType::ResourceNode(_) => None,
    }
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
    let combat = entity.combat?;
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

/// Grid of small portraits with health bars. Returns the index clicked.
fn grid(
    ui: &mut egui::Ui,
    entities: &[EntitySnapshot],
    portraits: &[Option<theme::Portrait>],
    width: f32,
    names: &Names,
) -> Option<usize> {
    title(
        ui,
        &format!("{} Selected", entities.len()),
        width,
        palette::GOLD_BRIGHT,
    );
    ui.add_space(4.0);

    let columns = (((width + GAP) / (SMALL + GAP)).floor() as usize).max(1);
    let capacity = columns * GRID_ROWS;
    // When everything doesn't fit, the last cell counts the rest.
    let shown = if entities.len() > capacity {
        capacity - 1
    } else {
        entities.len()
    };
    let cell = vec2(SMALL, SMALL + 7.0);
    let (area, _) = ui.allocate_exact_size(
        vec2(width, GRID_ROWS as f32 * (cell.y + GAP)),
        egui::Sense::hover(),
    );

    let mut clicked = None;
    for (index, entity) in entities.iter().take(shown).enumerate() {
        let (row, col) = (index / columns, index % columns);
        let min = area.min + vec2(col as f32 * (SMALL + GAP), row as f32 * (cell.y + GAP));
        let rect = Rect::from_min_size(min, vec2(SMALL, SMALL));
        let kind = (names.thing)(shown_as(entity), entity);
        let response = ui
            .interact(
                rect,
                ui.id().with(("portrait", entity.id.0)),
                egui::Sense::click(),
            )
            .on_hover_text(format!("{kind} #{}", entity.id.0))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        paint_portrait(
            ui.painter(),
            rect,
            entity,
            portraits[index],
            response.hovered(),
            &kind,
        );
        if let Some((current, max)) = entity.health {
            let bar = Rect::from_min_size(rect.left_bottom() + vec2(0.0, 3.0), vec2(SMALL, 4.0));
            theme::paint_meter(ui.painter(), bar, current as f32 / max.max(1) as f32);
        }
        if response.clicked() {
            clicked = Some(index);
        }
    }

    if shown < entities.len() {
        let index = shown;
        let (row, col) = (index / columns, index % columns);
        let min = area.min + vec2(col as f32 * (SMALL + GAP), row as f32 * (cell.y + GAP));
        let rect = Rect::from_min_size(min, vec2(SMALL, SMALL));
        ui.painter().rect(
            rect,
            2.0,
            palette::INK_DEEP,
            Stroke::new(1.0_f32, palette::GOLD_DIM),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("+{}", entities.len() - shown),
            FontId::proportional(13.0),
            palette::PARCHMENT,
        );
    }
    clicked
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
    let stance = format!("Stance: {}", standing.stance.label().to_lowercase());
    if standing.patrol.is_some() {
        format!("On patrol · {stance}")
    } else {
        stance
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
fn kind_label(kind: EntityType) -> &'static str {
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
            "Stance: defensive"
        );
        assert_eq!(
            standing_line(standing(
                shared::Stance::HoldGround,
                Some([[0.0, 0.0], [5.0, 0.0]])
            )),
            "On patrol · Stance: hold ground"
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
            stats_line(&session, &gate).as_deref(),
            Some("Armour 3 · Shoots · Range 6")
        );
    }
}
