//! Two round buttons under the minimap's side corners: idle citizens under
//! the left one, idle military under the right. A click selects the idle
//! unit nearest the middle of the screen; a double click selects them all.
//! Each shows how many are idle, and dims when there are none.
//!
//! Both controls follow the lower slopes as the map resizes. Crown gives
//! them separate input areas so the ground between them stays playable.

use bevy::prelude::*;
use bevy_egui::egui;
use egui::{pos2, vec2, Color32, FontId, Pos2, Stroke};
use shared::{CitizenActivity, EntityId, EntitySnapshot, EntityType, PlayerId, UnitType};

use super::hud_bar::BarLayout;
use super::theme::{self, palette};
use crate::input::SelectionState;
use crate::session::SimSession;

/// Radius of a button at the minimap's normal size, in logical pixels.
const RADIUS: f32 = 19.0;

/// Which idle units a button finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idle {
    /// Citizens with nothing to do.
    Citizens,
    /// Soldiers, scouts and galleys standing still (a scout exploring by
    /// itself is busy).
    Military,
}

impl Idle {
    fn label(self) -> &'static str {
        match self {
            Idle::Citizens => "citizens",
            Idle::Military => "military units",
        }
    }
}

/// Whether `entity` (where it is now) is one of `player`'s idle units of
/// `kind`. `before` is where it was in the snapshot before: a unit still on
/// its way somewhere isn't idle, and nor is one that wasn't there (just
/// trained, perhaps heading for a rally point) until it is seen standing,
/// and nor is one standing still to fight (`EntitySnapshot::combat`) or
/// turning round at an end of its patrol.
pub fn is_idle(
    kind: Idle,
    entity: &EntitySnapshot,
    before: Option<[f32; 3]>,
    player: PlayerId,
) -> bool {
    if entity.owner != Some(player) || entity.inside.is_some() || entity.airborne() {
        return false;
    }
    let still = before.is_some_and(|before| {
        let (dx, dz) = (
            entity.position[0] - before[0],
            entity.position[2] - before[2],
        );
        dx * dx + dz * dz < 1e-6
    });
    match (kind, entity.entity_type) {
        (Idle::Citizens, EntityType::Unit(UnitType::Citizen)) => {
            still
                && entity.combat.is_none()
                && entity
                    .citizen
                    .as_ref()
                    .is_none_or(|state| state.activity == CitizenActivity::Idle)
        }
        // Standing still to shoot or strike is not idle.
        (Idle::Military, EntityType::Unit(unit)) if unit.is_military_or_scout() => {
            still
                && !entity.exploring
                && entity.combat.is_none()
                && entity
                    .standing
                    .is_none_or(|standing| standing.patrol.is_none())
        }
        _ => false,
    }
}

/// The idle unit of `idle` nearest `centre` (grid), if any.
pub fn nearest(idle: &[(EntityId, Vec2)], centre: Vec2) -> Option<EntityId> {
    idle.iter()
        .min_by(|a, b| {
            a.1.distance_squared(centre)
                .total_cmp(&b.1.distance_squared(centre))
                .then(a.0 .0.cmp(&b.0 .0))
        })
        .map(|(id, _)| *id)
}

/// `player`'s idle units of `kind` in the current snapshot, with where they
/// are. One with orders waiting is between two of them.
pub(super) fn idle_units(
    session: &SimSession,
    kind: Idle,
    player: PlayerId,
) -> Vec<(EntityId, Vec2)> {
    let Some(current) = session.current.as_ref() else {
        return Vec::new();
    };
    let before = |id: EntityId| {
        let previous = session.previous.as_ref()?;
        let i = previous
            .entities
            .binary_search_by_key(&id.0, |e| e.id.0)
            .ok()?;
        Some(previous.entities[i].position)
    };
    current
        .entities
        .iter()
        .filter(|entity| is_idle(kind, entity, before(entity.id), player))
        .filter(|entity| current.waiting_for(entity.id).is_empty())
        .map(|entity| (entity.id, Vec2::new(entity.position[0], entity.position[2])))
        .collect()
}

/// Draw the two idle buttons next to the lower point of the map,
/// and while `interactive` (the match isn't paused) act on clicks: the idle
/// unit nearest `looking_at` (grid), or on a double click every idle one.
pub fn show(
    ui: &mut egui::Ui,
    layout: &BarLayout,
    session: &SimSession,
    selection: &mut SelectionState,
    looking_at: Vec2,
    interactive: bool,
) {
    let player = selection.active_player;
    for (kind, rect) in button_rects(layout) {
        let idle = idle_units(session, kind, player);
        let id = egui::Id::new(("idle_button", kind as u8));
        let response = if layout.map_slot.is_some() {
            ui.interact(rect, id, egui::Sense::click())
        } else {
            egui::Area::new(id)
                .fixed_pos(rect.min)
                .constrain(false)
                .show(ui.ctx(), |ui| {
                    ui.allocate_exact_size(rect.size(), egui::Sense::click()).1
                })
                .inner
        };
        paint_button(
            ui.painter(),
            rect,
            kind,
            idle.len(),
            interactive && response.hovered(),
        );
        if !interactive {
            continue;
        }
        let response = response.on_hover_text(format!(
            "Idle {} ({}): click for the nearest, double-click for all",
            kind.label(),
            idle.len()
        ));
        if response.double_clicked() {
            // With none idle, keep what is selected.
            if !idle.is_empty() {
                selection.select(idle.iter().map(|(id, _)| *id).collect());
            }
        } else if response.clicked() {
            if let Some(id) = nearest(&idle, looking_at) {
                selection.select(vec![id]);
            }
        }
    }
}

/// Put the medallions just outside the lower two edges. The distance
/// along the edge normal includes a narrow ink rim. Move them outwards
/// when necessary to keep their bottoms inside the map's bounding box.
pub(super) fn button_rects(layout: &BarLayout) -> [(Idle, egui::Rect); 2] {
    let map = layout.minimap;
    let aspect = map.height() / map.width();
    let r = (RADIUS * layout.minimap_scale.clamp(0.72, 1.3)).min(map.height() * 0.15);
    let offset = (r + 2.) * (1. + aspect * aspect).sqrt();
    let dx = (map.width() * 0.29)
        .max((offset + r + 2.) / aspect)
        .min(map.width() / 2. - r);
    let y = map.bottom() - (aspect * dx - offset).max(r);
    let rect = |sign: f32| {
        egui::Rect::from_center_size(pos2(map.center().x + sign * dx, y), vec2(2. * r, 2. * r))
    };
    [(Idle::Citizens, rect(-1.)), (Idle::Military, rect(1.))]
}

/// A round button: a dark disc in a gold ring, the kind's emblem, and how
/// many are idle on a small plaque facing away from the diamond.
fn paint_button(
    painter: &egui::Painter,
    rect: egui::Rect,
    kind: Idle,
    count: usize,
    hovered: bool,
) {
    let centre = rect.center();
    let r = rect.width() / 2.0;
    let fill = if hovered {
        palette::BUTTON_HOVER
    } else {
        palette::INK_DEEP
    };
    painter.circle_filled(centre, r + 3., palette::INK_DEEP);
    painter.circle_filled(centre, r, fill);
    painter.circle_stroke(centre, r - 1.0, Stroke::new(2.0_f32, palette::GOLD));
    painter.circle_stroke(centre, r - 4.0, Stroke::new(1.0_f32, palette::GOLD_DIM));
    let emblem = match (count, hovered) {
        (0, _) => palette::PARCHMENT_DIM.gamma_multiply(0.7),
        (_, true) => palette::GOLD_BRIGHT,
        _ => palette::PARCHMENT,
    };
    match kind {
        Idle::Citizens => theme::paint_population_glyph(painter, centre + vec2(0.0, -1.0), emblem),
        Idle::Military => paint_swords(painter, centre, r * 0.5, emblem),
    }
    if count > 0 {
        let text = count.to_string();
        let sign = if kind == Idle::Citizens { -1. } else { 1. };
        let corner = centre + vec2(sign * r * 0.68, -r * 0.68);
        let galley = painter.layout_no_wrap(text, FontId::proportional(11.0), palette::GOLD_BRIGHT);
        let plaque = egui::Rect::from_center_size(corner, galley.size() + vec2(8.0, 2.0));
        painter.rect(
            plaque,
            3.0,
            palette::INK_DEEP,
            Stroke::new(1.0_f32, palette::GOLD_DIM),
            egui::StrokeKind::Inside,
        );
        painter.galley(
            plaque.center() - galley.size() / 2.0,
            galley,
            palette::GOLD_BRIGHT,
        );
    }
}

/// Two swords crossed, blades up, `reach` from the middle to each tip.
pub(super) fn paint_swords(painter: &egui::Painter, centre: Pos2, reach: f32, color: Color32) {
    for side in [-1.0f32, 1.0] {
        let tip = centre + vec2(side * reach, -reach);
        let pommel = centre + vec2(-side * reach * 0.8, reach * 0.8);
        let guard = centre + vec2(-side * reach * 0.45, reach * 0.45);
        painter.line_segment([guard, tip], Stroke::new(2.2_f32, color));
        painter.line_segment(
            [guard, pommel],
            Stroke::new(1.6_f32, color.gamma_multiply(0.8)),
        );
        // The crossguard, square to the blade.
        let across = vec2(reach * 0.28, side * reach * 0.28);
        painter.line_segment(
            [guard - across, guard + across],
            Stroke::new(2.0_f32, color),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::CitizenState;

    fn unit(
        id: u64,
        kind: UnitType,
        owner: u8,
        at: [f32; 3],
        activity: Option<CitizenActivity>,
    ) -> EntitySnapshot {
        EntitySnapshot {
            id: EntityId::new(id),
            entity_type: EntityType::Unit(kind),
            position: at,
            owner: Some(PlayerId(owner)),
            health: None,
            selected_by: Vec::new(),
            citizen: activity.map(|activity| CitizenState {
                activity,
                building: None,
                facing: None,
            }),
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

    #[test]
    fn idle_means_nothing_to_do_and_standing_still() {
        let me = PlayerId(1);
        let here = [3.0, 0.0, 4.0];
        let idle = unit(1, UnitType::Citizen, 1, here, Some(CitizenActivity::Idle));
        assert!(is_idle(Idle::Citizens, &idle, Some(here), me));
        assert!(!is_idle(Idle::Military, &idle, Some(here), me));
        // Walking somewhere, working, or someone else's: not idle.
        assert!(!is_idle(Idle::Citizens, &idle, Some([2.0, 0.0, 4.0]), me));
        let working = unit(
            2,
            UnitType::Citizen,
            1,
            here,
            Some(CitizenActivity::Working),
        );
        assert!(!is_idle(Idle::Citizens, &working, Some(here), me));
        let theirs = unit(3, UnitType::Citizen, 2, here, Some(CitizenActivity::Idle));
        assert!(!is_idle(Idle::Citizens, &theirs, Some(here), me));
        // Soldiers and scouts standing still are idle military; a scout
        // exploring by itself is not; fishing boats are not military.
        for (id, soldier) in [(40, UnitType::Infantry), (41, UnitType::MountedArcher)] {
            let soldier = unit(id, soldier, 1, here, None);
            assert!(is_idle(Idle::Military, &soldier, Some(here), me));
        }
        let mut scout = unit(5, UnitType::Scout, 1, here, None);
        assert!(is_idle(Idle::Military, &scout, Some(here), me));
        // Not in the snapshot before (just trained): not idle yet.
        assert!(!is_idle(Idle::Military, &scout, None, me));
        assert!(!is_idle(Idle::Citizens, &idle, None, me));
        scout.exploring = true;
        assert!(!is_idle(Idle::Military, &scout, Some(here), me));
        let mut fighting = unit(42, UnitType::Archer, 1, here, None);
        fighting.combat = Some(shared::CombatState {
            target: EntityId::new(99),
            in_range: true,
            strikes: 3,
        });
        assert!(!is_idle(Idle::Military, &fighting, Some(here), me));
        // Nor is a soldier turning round at an end of its patrol, whatever
        // its stance.
        let mut sentry = unit(43, UnitType::Infantry, 1, here, None);
        sentry.standing = Some(shared::StandingOrders {
            stance: shared::Stance::HoldGround,
            patrol: None,
        });
        assert!(is_idle(Idle::Military, &sentry, Some(here), me));
        sentry.standing.as_mut().unwrap().patrol = Some([[3.0, 4.0], [9.0, 4.0]]);
        assert!(!is_idle(Idle::Military, &sentry, Some(here), me));
        let boat = unit(6, UnitType::FishingBoat, 1, here, None);
        assert!(!is_idle(Idle::Military, &boat, Some(here), me));
        // Both warship lines are military when they are standing still.
        for (id, ship) in [(7, UnitType::Warship), (8, UnitType::HeavyWarship)] {
            let ship = unit(id, ship, 1, here, None);
            assert!(is_idle(Idle::Military, &ship, Some(here), me));
            assert!(!is_idle(Idle::Citizens, &ship, Some(here), me));
        }
        // Aircraft are at home or busy.
        for phase in [shared::AirPhase::Ready, shared::AirPhase::Covering] {
            let mut planes = crate::input::sorties::tests::squadron(9, 8, phase);
            planes.position = here;
            assert!(!is_idle(Idle::Military, &planes, Some(here), me));
        }
    }

    #[test]
    fn a_click_picks_the_idle_unit_nearest_the_middle_of_the_screen() {
        let idle = vec![
            (EntityId::new(7), Vec2::new(10.0, 10.0)),
            (EntityId::new(8), Vec2::new(2.0, 1.0)),
            (EntityId::new(9), Vec2::new(-5.0, 0.0)),
        ];
        assert_eq!(nearest(&idle, Vec2::ZERO), Some(EntityId::new(8)));
        assert_eq!(nearest(&idle, Vec2::new(9.0, 9.0)), Some(EntityId::new(7)));
        assert_eq!(nearest(&[], Vec2::ZERO), None);
    }
}
