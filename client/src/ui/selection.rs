//! Selection details in the lower HUD, fed by snapshot fields.
//!
//! One selected entity shows a large portrait with its health and what it is
//! doing. Several show a grid of small portraits; clicking one narrows the
//! selection to it.

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Stroke};
use shared::{
    CitizenActivity, EntityId, EntitySnapshot, EntityType, GameCommand, QueueKind, ResourceType,
    UnitType,
};

use super::theme::{self, palette};
use super::tooltip;
use crate::input::SelectionState;
use crate::render::ArtAssets;
use crate::session::SimSession;

/// Portrait size for a single selection.
const LARGE: f32 = 116.0;
/// Portrait size in the multi-selection grid, and the gap between cells.
const SMALL: f32 = 39.0;
const GAP: f32 = 6.0;
/// The Delete button, in the panel's top right corner.
const DELETE_SIDE: f32 = 20.0;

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
    let mode = settings.hud_layout;
    let well = super::bar_layout(ctx.viewport_rect(), &settings).selection;

    let mut delete = false;
    let watching = session.watching();
    super::hud_bar::show_panel(ctx, "selection_panel", well, mode, |ui, width| {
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
            [] => {
                scroll("no_selection").show(ui, |ui| {
                    let width = ui.available_width();
                    empty_state(ui, width, watching);
                });
            }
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
                    stats,
                    fight: fight.as_deref(),
                    rival: rival(one).as_deref(),
                    trade: trade.as_deref(),
                    standing: standing.as_deref(),
                    note: note.as_deref(),
                },
            ),
            many => {
                if let Some(ids) = grid(ui, many, &portraits, &names, &session) {
                    selection.select(ids);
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
    let waiting = (art_loading.waiting() || tips.holds()) && !session.remote;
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
        .on_hover_ui(|ui| {
            tooltip::heading(ui, "Delete units", Some("Delete"));
            tooltip::line(
                ui,
                "Immediately kill your selected units to free up population. Backspace also works.",
                palette::PARCHMENT,
            );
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

fn title(ui: &mut egui::Ui, text: &str, width: f32, color: Color32) {
    let galley = theme::display_galley_within(ui, text, 15.0, 1.0, color, width);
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
    stats: Option<Stats>,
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

/// Keep the name, health, and action (Overview or Delete) fixed. Reports
/// can extend below the viewport in small windows or at large font scales.
fn scroll(salt: impl egui::AsIdSalt) -> egui::ScrollArea {
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .min_scrolled_height(0.)
        .auto_shrink([false, false])
}

/// Reserve text space before sizing the medallion. At the narrowest sizes
/// use the whole panel for the report.
fn details_rect(
    ui: &egui::Ui,
    entity: &EntitySnapshot,
    portrait: Option<theme::Portrait>,
    kind: &str,
    tooltip: impl FnOnce(&mut egui::Ui),
) -> Rect {
    let mut rect = ui.available_rect_before_wrap();
    let side = (rect.width() - 220.).min(rect.height()).min(LARGE);
    if side >= 54. {
        let center = pos2(rect.left() + side / 2., rect.center().y);
        let bounds = Rect::from_center_size(center, vec2(side, side));
        ui.interact(bounds, ui.id().with("medallion"), egui::Sense::hover())
            .on_hover_ui(tooltip);
        if portrait.is_some_and(|p| p.team.is_some()) {
            // Gates have layered art rather than a painted command icon.
            paint_portrait(
                ui.painter(),
                bounds.shrink(4.),
                entity,
                portrait,
                true,
                kind,
            );
        } else {
            theme::paint_medallion(
                ui.painter(),
                center,
                side / 2. - 10.,
                portrait.map(|p| p.base),
                false,
            );
        }
        rect.min.x += side + 12.;
    }
    rect
}

/// Fit the short activity (or the city's size) beside the title only if
/// both fit at full size. Return whether the activity was drawn here.
fn heading(
    ui: &mut egui::Ui,
    name: &str,
    subtitle: Option<&str>,
    overview: bool,
    tooltip: impl FnOnce(&mut egui::Ui),
) -> bool {
    let width = (ui.available_width() - if overview { 98. } else { DELETE_SIDE + GAP }).max(1.);
    let size = if overview && width >= 180. {
        19.
    } else if width >= 190. {
        22.
    } else {
        17.
    };
    let title = theme::display_galley_within(ui, name, size, 0.55, palette::GOLD_BRIGHT, width);
    let (r, response) = ui.allocate_exact_size(vec2(width, 28.), egui::Sense::hover());
    response.on_hover_ui(tooltip);
    let p = ui.painter();
    let x = r.left() + title.size().x;
    let at = |height| r.center().y - height / 2.;
    p.galley(
        pos2(r.left(), at(title.size().y)),
        title,
        palette::GOLD_BRIGHT,
    );
    let Some(label) = subtitle else { return false };
    let text = p.layout_no_wrap(
        label.to_owned(),
        FontId::proportional(14.),
        palette::PARCHMENT,
    );
    if x + 22. + text.size().x > r.right() {
        return false;
    }
    p.vline(
        x + 11.,
        r.center().y - 7. ..=r.center().y + 7.,
        Stroke::new(1., palette::GOLD_DIM),
    );
    p.galley(pos2(x + 22., at(text.size().y)), text, palette::PARCHMENT);
    true
}

fn health(ui: &mut egui::Ui, current: u32, max: u32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 21.), egui::Sense::hover());
    let hp = ui.painter().text(
        r.right_center(),
        Align2::RIGHT_CENTER,
        format!("{current} / {max}"),
        FontId::proportional(14.),
        palette::PARCHMENT,
    );
    let width = hp.left() - r.left() - 12.;
    if width > 8. {
        let meter = Rect::from_min_size(r.left_center() + vec2(1., -3.5), vec2(width, 7.));
        theme::paint_meter(ui.painter(), meter, current as f32 / max.max(1) as f32);
    }
}

/// A single live selection. A busy town or an army under fire has more
/// lines than an idle citizen, so only short reports get extra space.
fn single(
    ui: &mut egui::Ui,
    entity: &EntitySnapshot,
    portrait: Option<theme::Portrait>,
    width: f32,
    names: &Names,
    lines: Lines,
) {
    let kind = (names.thing)(shown_as(entity), entity);
    let status = status_line(entity, names);
    let activity = status.as_deref().or(lines.trade).or(lines.standing);
    let tooltip = |ui: &mut egui::Ui| {
        let name = match lines.city_name {
            Some(city) => format!("{city} · {kind}"),
            None => kind.clone(),
        };
        entity_tooltip(ui, entity, &name, lines.stats.as_ref());
        if let Some(activity) = activity {
            tooltip::line(ui, activity, palette::BONUS);
        }
    };
    let mut rect = details_rect(ui, entity, portrait, &kind, tooltip);
    let is_a = match (lines.city_name, entity.vocation) {
        (Some(_), _) => Some(kind.clone()),
        (None, Some(_)) => Some((names.thing)(entity.entity_type, entity)),
        _ => None,
    };
    let subtitle = is_a.as_deref().or(activity);
    let simple = width >= 300.
        && lines.fight.is_none()
        && lines.rival.is_none()
        && lines.note.is_none()
        && lines.city.is_none()
        && activity.is_none_or(|s| s.len() <= 16)
        && production_progress(entity).is_none();
    if simple {
        rect.min.y += ((rect.height() - 94.) / 2.).max(0.);
    }
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.spacing_mut().item_spacing.y = if simple { 7. } else { 1. };
        let shown = heading(
            ui,
            lines.city_name.unwrap_or(&kind),
            subtitle,
            lines.overview,
            tooltip,
        );
        if let Some((current, max)) = entity.health {
            health(ui, current, max);
        }
        scroll(("details", entity.id.0)).show(ui, |ui| {
            let line = |ui: &mut egui::Ui, text: &str, color| {
                ui.label(
                    egui::RichText::new(text)
                        .size(if simple { 15. } else { 13. })
                        .color(color),
                );
            };
            if let Some(owner) = lines.rival {
                line(ui, owner, theme::team_color(entity.owner));
            }
            if let Some(fight) = lines.fight {
                line(ui, fight, palette::DANGER);
            }
            match (is_a.as_deref(), activity) {
                (Some(label), Some(status)) if !shown => {
                    line(ui, &format!("{label} · {status}"), palette::BONUS);
                }
                (Some(label), None) if !shown => line(ui, label, palette::PARCHMENT),
                (kind, Some(status)) if !shown || kind.is_some() => {
                    line(ui, status, palette::BONUS)
                }
                _ => {}
            }
            if let Some(progress) = production_progress(entity) {
                let (bar, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 8.), egui::Sense::hover());
                theme::paint_meter(ui.painter(), bar.shrink(1.5), progress);
            }
            match &lines.stats {
                Some(Stats::Unit(stats)) => unit_traits(ui, stats),
                Some(Stats::Building(report)) => line(ui, report, palette::PARCHMENT),
                None => {}
            }
            if let Some(summary) = lines.city {
                line(ui, summary, palette::PARCHMENT);
            }
            if let Some(note) = lines.note {
                line(ui, note, palette::GOLD_BRIGHT);
            }
        });
    });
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

/// Training and selection use the same tier and owner's combat modifiers.
#[derive(Clone, Copy)]
pub(super) struct UnitStats {
    health: u32,
    population: u32,
    attack: u32,
    armor: u32,
    range: Option<f32>,
    sight: f32,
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
        tooltip::line(ui, &text, palette::PARCHMENT);
        unit_traits(ui, self);
    }
}

/// Three labelled traits at normal widths, a wrapping sentence when narrow.
fn unit_traits(ui: &mut egui::Ui, def: &UnitStats) {
    if def.attack == 0 {
        return;
    }
    let (last, tiles) = match def.range {
        Some(range) => ("Range", range),
        None => ("Sight", def.sight),
    };
    let ink = palette::PARCHMENT;
    let gold = palette::GOLD;
    let width = ui.available_width();
    let traits = [
        ("Attack", def.attack.to_string()),
        ("Armour", def.armor.to_string()),
        (last, tiles.to_string()),
    ]
    .map(|(label, value)| {
        (
            ui.painter()
                .layout_no_wrap(label.into(), FontId::proportional(13.), ink),
            ui.painter()
                .layout_no_wrap(value, FontId::proportional(16.), palette::GOLD_BRIGHT),
        )
    });
    let used = traits
        .iter()
        .map(|(name, value)| 24. + name.size().x + value.size().x)
        .sum::<f32>();
    let gap = ((width - used) / 2.).min(28.);
    if gap < 7. {
        ui.label(
            egui::RichText::new(format!(
                "Attack {} · Armour {} · {last} {tiles}",
                def.attack, def.armor
            ))
            .size(13.)
            .color(ink),
        );
        return;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.), egui::Sense::hover());
    let p = ui.painter();
    let mut at = rect.left_center() + vec2(8., 0.);
    for (i, (name, value)) in traits.into_iter().enumerate() {
        match i {
            0 => super::idle_buttons::paint_swords(p, at, 6., gold),
            1 => {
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
            _ => {
                if def.range.is_some() {
                    p.circle_stroke(at, 7., Stroke::new(1.5, gold));
                    p.circle_stroke(at, 4., Stroke::new(1., gold));
                } else {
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
                }
                p.circle_filled(at, 2., gold);
            }
        }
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
    Unit(UnitStats),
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
            Some(Stats::Unit(UnitStats::new(def, &mods)))
        }
        EntityType::Building(_) => building_report(session, entity).map(Stats::Building),
        EntityType::ResourceNode(_) => None,
    }
}

fn entity_tooltip(ui: &mut egui::Ui, entity: &EntitySnapshot, name: &str, stats: Option<&Stats>) {
    tooltip::heading(ui, &format!("{name} #{}", entity.id.0), None);
    if let Some(Stats::Unit(unit)) = stats {
        unit.show(ui, entity.health);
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

/// A mixed army can be narrowed by troop type without losing the ability
/// to pick an individual. Group in selection order, never across owners.
fn troops(entities: &[EntitySnapshot]) -> Vec<(UnitType, usize)> {
    let mut groups: Vec<(UnitType, usize)> = Vec::new();
    for entity in entities {
        let EntityType::Unit(unit) = shown_as(entity) else {
            return vec![];
        };
        if !unit.is_military_or_scout() || entity.owner != entities[0].owner {
            return vec![];
        }
        if let Some((_, count)) = groups.iter_mut().find(|(kind, _)| *kind == unit) {
            *count += 1;
        } else {
            groups.push((unit, 1));
        }
    }
    groups
}

/// Keep every health bar and portrait accessible, including large armies.
fn grid(
    ui: &mut egui::Ui,
    entities: &[EntitySnapshot],
    portraits: &[Option<theme::Portrait>],
    names: &Names,
    session: &SimSession,
) -> Option<Vec<EntityId>> {
    let first = &entities[0];
    let groups = troops(entities);
    let count = format!("{} selected", entities.len());
    let tooltip = |ui: &mut egui::Ui| {
        tooltip::heading(ui, "Field Army", None);
        tooltip::line(ui, &count, palette::PARCHMENT);
        for &(unit, count) in &groups {
            let name = (names.thing)(EntityType::Unit(unit), first);
            tooltip::line(ui, &format!("{name}  ×{count}"), palette::GOLD_BRIGHT);
        }
    };
    let rect = if groups.is_empty() {
        ui.available_rect_before_wrap()
    } else {
        details_rect(
            ui,
            first,
            portraits[0],
            &(names.thing)(shown_as(first), first),
            tooltip,
        )
    };
    let mut picked = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        if !groups.is_empty() && rect.width() >= 252. {
            heading(ui, "Field Army", Some(&count), false, tooltip);
        } else {
            title(
                ui,
                &count,
                (rect.width() - DELETE_SIDE - GAP).max(1.),
                palette::GOLD_BRIGHT,
            );
        }
        scroll(("members", first.id)).show(ui, |ui| {
            if groups.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                    for &(unit, count) in &groups {
                        let name = (names.thing)(EntityType::Unit(unit), first);
                        let text = egui::RichText::new(format!("{name}  ×{count}"))
                            .color(palette::GOLD_BRIGHT)
                            .size(13.);
                        if ui
                            .button(text)
                            .on_hover_text(format!("Select {name} units"))
                            .clicked()
                        {
                            picked = Some(
                                entities
                                    .iter()
                                    .filter(|e| shown_as(e) == EntityType::Unit(unit))
                                    .map(|e| e.id)
                                    .collect(),
                            );
                        }
                    }
                });
                ui.add_space(3.);
            }
            let available = ui.available_width();
            // Shrink the portraits a little if it saves a row. In particular
            // keep a six-unit squad together on compact displays.
            let fit = |side: f32| (((available + GAP) / (side + GAP)).floor() as usize).max(1);
            let columns = if entities.len().div_ceil(fit(32.)) < entities.len().div_ceil(fit(SMALL))
            {
                fit(32.).min(entities.len())
            } else {
                fit(SMALL)
            };
            let side = ((available + GAP) / columns as f32 - GAP).clamp(1., SMALL);
            let stride = side + 7. + GAP;
            let rows = entities.len().div_ceil(columns);
            let (area, _) = ui.allocate_exact_size(
                vec2(available, stride * rows as f32 - GAP),
                egui::Sense::hover(),
            );
            for (index, entity) in entities.iter().enumerate() {
                let (row, col) = (index / columns, index % columns);
                let min = area.min + vec2(col as f32 * (side + GAP), row as f32 * stride);
                let rect = Rect::from_min_size(min, vec2(side, side));
                if !ui.is_rect_visible(rect.expand(7.)) {
                    continue;
                }
                let kind = (names.thing)(shown_as(entity), entity);
                let response = ui
                    .interact(
                        rect,
                        ui.id().with(("portrait", entity.id.0)),
                        egui::Sense::click(),
                    )
                    .on_hover_ui(|ui| {
                        let stats = stats_line(session, entity);
                        entity_tooltip(ui, entity, &kind, stats.as_ref());
                        tooltip::line(ui, "Click to select only this one.", palette::GOLD);
                    })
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
                    let bar =
                        Rect::from_min_size(rect.left_bottom() + vec2(0.0, 3.0), vec2(side, 4.0));
                    theme::paint_meter(ui.painter(), bar, current as f32 / max.max(1) as f32);
                }
                if response.clicked() {
                    picked = Some(vec![entity.id]);
                }
            }
        });
    });
    picked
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
    fn army_groups_preserve_order_and_never_mix_owners_or_civilians() {
        let archer = entity(EntityType::Unit(UnitType::Archer));
        let infantry = entity(EntityType::Unit(UnitType::Infantry));
        let mut other = archer.clone();
        other.owner = None;
        assert_eq!(
            troops(&[archer.clone(), infantry.clone(), archer.clone()]),
            vec![(UnitType::Archer, 2), (UnitType::Infantry, 1)]
        );
        assert!(troops(&[infantry, other]).is_empty());
        assert!(troops(&[archer, entity(EntityType::Unit(UnitType::Citizen))]).is_empty());
    }

    #[test]
    fn compact_selection_can_pick_a_portrait_or_a_troop_type() {
        let section = Rect::from_min_size(pos2(24., 400.), vec2(170., 150.));
        let mut army = vec![entity(EntityType::Unit(UnitType::Archer)); 3];
        army[1].id = EntityId::new(8);
        army[2].id = EntityId::new(9);
        let click = |army: &[EntitySnapshot], offset| {
            let ctx = egui::Context::default();
            let at = section.min + crate::ui::hud_bar::WELL_MARGIN + offset;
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
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
                    events,
                    ..default()
                });
                let mode = Default::default();
                show_panel(&ctx, "selection_panel", section, mode, |ui, _| {
                    if let Some(ids) = grid(ui, army, &[None; 3], &NAMES, &SimSession::default()) {
                        picked = Some(ids);
                    }
                    assert!(!delete_button(ui));
                });
                ctx.end_pass().drop_without_applying_deltas();
            }
            picked
        };
        assert_eq!(click(&army, vec2(62., 43.)), Some(vec![army[1].id]));
        army[1].entity_type = EntityType::Unit(UnitType::Infantry);
        assert_eq!(
            click(&army, vec2(24., 34.)),
            Some(vec![army[0].id, army[2].id])
        );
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
            building_report(&session, &gate).as_deref(),
            Some("Armour 3 · Shoots · Range 6")
        );
    }
}
