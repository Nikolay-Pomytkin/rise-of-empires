//! Loot rising from a ruin: when the local player's loot grows
//! (`PlayerSnapshot::looted`), what arrived floats up over the rival
//! buildings that fell since the last snapshot looked at, and fades.
//! Presentation only, worked out from snapshots: each fallen building is
//! given the loot `shared::loot` says it yields, as far as what arrived
//! covers it (storage may have cut it short), in id order. Ancient ruins
//! already say where and how much the local player found.

use std::collections::{BTreeMap, HashSet};

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, Color32};
use shared::{
    BuildingDef, BuildingType, EntityId, EntityType, PlayerId, ResourceBundle, ResourceType,
    WorldSnapshot,
};

use super::theme::{self, palette};
use crate::camera::MainCamera;
use crate::iso::grid_to_screen;
use crate::session::SimSession;
use crate::settings::Settings;

/// How long a line of loot is shown, in seconds.
const SHOWN_FOR: f64 = 2.4;
/// When it starts to fade, in seconds.
const FADE_FROM: f64 = 1.5;
/// How far it rises over that time, in points.
const RISE: f32 = 34.0;
/// How far above the ground it starts, in points.
const LIFT: f32 = 18.0;
/// Its numbers' size, in points.
const TEXT_SIZE: f32 = 19.0;

/// A rival's building as last seen: its type, where it stood, and how far
/// it was built (`None` once finished).
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub building: BuildingType,
    pub at: (f32, f32),
    pub built: Option<f32>,
}

/// What the loot text compares from one snapshot to the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub looted: ResourceBundle,
    pub rivals: BTreeMap<EntityId, Standing>,
    /// Every entity in the snapshot: a building that changed hands is
    /// still here, so it was taken, not brought down.
    pub present: HashSet<EntityId>,
}

impl Seen {
    pub fn of(snapshot: &WorldSnapshot, player: PlayerId) -> Self {
        let mut seen = Seen::default();
        for entity in &snapshot.entities {
            seen.present.insert(entity.id);
            if let (EntityType::Building(building), Some(owner)) =
                (entity.entity_type, entity.owner)
            {
                if owner != player {
                    seen.rivals.insert(
                        entity.id,
                        Standing {
                            building,
                            at: (entity.position[0], entity.position[2]),
                            built: entity.construction,
                        },
                    );
                }
            }
        }
        if let Some(me) = snapshot.players.iter().find(|p| p.id == player) {
            seen.looted = me.looted;
        }
        seen
    }
}

/// Where the loot that arrived between `before` and `now` came from: each
/// rival building that fell, in id order, with what it yields
/// (`shared::loot`), as far as what arrived covers it. What is left over
/// (rounding: the client knows a foundation's progress only roughly) goes
/// to the last one. Nothing arrived, or nothing fell: nothing.
pub fn sources(
    before: &Seen,
    now: &Seen,
    cost: impl Fn(BuildingType) -> Option<ResourceBundle>,
) -> Vec<((f32, f32), ResourceBundle)> {
    let mut left = ResourceBundle::ZERO;
    for resource in ResourceType::ALL {
        left.set(
            resource,
            now.looted
                .get(resource)
                .saturating_sub(before.looted.get(resource)),
        );
    }
    if left == ResourceBundle::ZERO {
        return Vec::new();
    }
    let mut out: Vec<((f32, f32), ResourceBundle)> = Vec::new();
    for (_, standing) in before
        .rivals
        .iter()
        .filter(|(id, _)| !now.present.contains(id))
    {
        let Some(cost) = cost(standing.building) else {
            continue;
        };
        let built = standing
            .built
            .map(|done| ((done.clamp(0.0, 1.0) * 1000.0).round() as u32, 1000));
        let yields = shared::loot(&cost, built);
        let mut share = ResourceBundle::ZERO;
        for resource in ResourceType::ALL {
            let amount = yields.get(resource).min(left.get(resource));
            share.set(resource, amount);
            left.set(resource, left.get(resource) - amount);
        }
        out.push((standing.at, share));
    }
    if let Some((_, last)) = out.last_mut() {
        last.add(&left);
    }
    out.retain(|(_, share)| *share != ResourceBundle::ZERO);
    out
}

/// A line of loot on its way up.
struct Float {
    at: (f32, f32),
    gains: Vec<(ResourceType, u32)>,
    born: f64,
}

/// The loot lines up, and the snapshot they were last worked out from.
#[derive(Resource, Default)]
pub struct LootText {
    floats: Vec<Float>,
    /// The match (seed), tick and what was seen then.
    seen: Option<(u64, u64, Seen)>,
}

/// Clear the loot lines out of a match.
pub fn reset_loot_text(mut text: ResMut<LootText>) {
    *text = LootText::default();
}

/// Draw the loot that arrived over the ruins it came from.
pub fn ui_loot_text(
    mut contexts: EguiContexts,
    time: Res<Time<Real>>,
    session: NonSend<SimSession>,
    settings: Res<Settings>,
    mut text: ResMut<LootText>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
) {
    let now_secs = time.elapsed_secs_f64();
    if let (Some(snapshot), Some(info)) = (session.current.as_ref(), session.info.as_ref()) {
        let key = (session.seed, snapshot.tick);
        let fresh = match &text.seen {
            Some((seed, tick, _)) => *seed != key.0 || *tick != key.1,
            None => true,
        };
        if fresh {
            let now = Seen::of(snapshot, session.player);
            let before = match text.seen.take() {
                Some((seed, tick, before)) if seed == key.0 && tick < key.1 => Some((tick, before)),
                _ => None,
            };
            if let Some((tick, before)) = before {
                let cost = |building| {
                    info.building_def(building)
                        .map(|def: &BuildingDef| def.cost)
                };
                let caches = snapshot.ruins.iter().filter_map(|site| {
                    let gain = site.collected_since(session.player, tick)?;
                    let supplies = ResourceBundle::new(gain.food, gain.wood, 0);
                    (supplies != ResourceBundle::ZERO).then_some((site.at(), supplies))
                });
                for (at, share) in sources(&before, &now, cost).into_iter().chain(caches) {
                    let gains = ResourceType::ALL
                        .into_iter()
                        .map(|resource| (resource, share.get(resource)))
                        .filter(|(_, amount)| *amount > 0)
                        .collect();
                    text.floats.push(Float {
                        at,
                        gains,
                        born: now_secs,
                    });
                }
            } else {
                text.floats.clear();
            }
            text.seen = Some((key.0, key.1, now));
        }
    }
    text.floats
        .retain(|float| now_secs - float.born < SHOWN_FOR);
    if text.floats.is_empty() {
        return;
    }
    let Ok((camera, camera_transform)) = camera.single() else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    for (k, float) in text.floats.iter().enumerate() {
        let age = (now_secs - float.born) as f32;
        let ground = grid_to_screen(float.at.0, float.at.1);
        let Ok(viewport) =
            camera.world_to_viewport(camera_transform, Vec3::new(ground.x, ground.y, 0.0))
        else {
            continue;
        };
        let at = viewport / settings.ui_scale.max(0.1);
        let rise = RISE * (age / SHOWN_FOR as f32).sqrt();
        let fade = if (age as f64) < FADE_FROM {
            1.0
        } else {
            1.0 - ((age as f64 - FADE_FROM) / (SHOWN_FOR - FADE_FROM)) as f32
        }
        .clamp(0.0, 1.0);
        theme::map_label(("loot_text", k, float.born.to_bits()))
            .order(egui::Order::Background)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(at.x, at.y - LIFT - rise))
            .show(ctx, |ui| {
                ui.set_opacity(fade);
                // On a dark plate, so it reads over grass, sand and snow.
                egui::Frame::new()
                    .fill(Color32::from_black_alpha(150))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (n, &(resource, amount)) in float.gains.iter().enumerate() {
                                if n > 0 {
                                    ui.add_space(6.0);
                                }
                                let words = format!("+{amount}");
                                let galley = theme::display_galley(
                                    ui,
                                    &words,
                                    TEXT_SIZE,
                                    0.5,
                                    palette::GOLD_BRIGHT,
                                );
                                let (rect, _) =
                                    ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                                ui.painter().galley(rect.min, galley, palette::GOLD_BRIGHT);
                                let (glyph, _) = ui.allocate_exact_size(
                                    vec2(theme::RESOURCE_GLYPH, theme::RESOURCE_GLYPH + 2.0),
                                    egui::Sense::hover(),
                                );
                                theme::paint_resource_glyph(ui.painter(), glyph.center(), resource);
                            }
                        });
                    });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standing(building: BuildingType, x: f32, built: Option<f32>) -> Standing {
        Standing {
            building,
            at: (x, 0.0),
            built,
        }
    }

    fn cost(_: BuildingType) -> Option<ResourceBundle> {
        Some(ResourceBundle {
            wood: 100,
            stone: 50,
            ..ResourceBundle::ZERO
        })
    }

    fn seen(rivals: &[(u64, Standing)], looted_wood: u32, looted_stone: u32) -> Seen {
        Seen {
            looted: ResourceBundle {
                wood: looted_wood,
                stone: looted_stone,
                ..ResourceBundle::ZERO
            },
            present: rivals.iter().map(|(id, _)| EntityId::new(*id)).collect(),
            rivals: rivals
                .iter()
                .map(|(id, s)| (EntityId::new(*id), s.clone()))
                .collect(),
        }
    }

    #[test]
    fn loot_rises_over_the_buildings_that_fell() {
        let before = seen(
            &[
                (3, standing(BuildingType::Barracks, 1.0, None)),
                (5, standing(BuildingType::Barracks, 2.0, Some(0.5))),
                (8, standing(BuildingType::Barracks, 3.0, None)),
            ],
            0,
            0,
        );
        // 3 and 5 fell; 8 still stands.
        let now = seen(&[(8, standing(BuildingType::Barracks, 3.0, None))], 30, 15);
        let wood = |b: &ResourceBundle| (b.wood, b.stone);
        let out: Vec<((f32, f32), (u32, u32))> = sources(&before, &now, cost)
            .iter()
            .map(|(at, share)| (*at, wood(share)))
            .collect();
        assert_eq!(out, vec![((1.0, 0.0), (20, 10)), ((2.0, 0.0), (10, 5))]);
    }

    #[test]
    fn nothing_arrived_or_storage_cut_it_short() {
        let before = seen(&[(3, standing(BuildingType::Barracks, 1.0, None))], 0, 0);
        let gone = seen(&[], 0, 0);
        // Fell to someone else: nothing arrived, nothing shown.
        assert!(sources(&before, &gone, cost).is_empty());
        // The stores had room for only some of the wood.
        let cut = seen(&[], 7, 10);
        let out = sources(&before, &cut, cost);
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].1.wood, out[0].1.stone), (7, 10));
    }

    #[test]
    fn a_building_taken_with_its_city_is_not_a_ruin() {
        let before = seen(&[(3, standing(BuildingType::Barracks, 1.0, None))], 0, 0);
        // Still in the snapshot (now the player's), and loot arrived from
        // elsewhere: nothing rises over it.
        let mut now = seen(&[], 20, 10);
        now.present.insert(EntityId::new(3));
        assert!(sources(&before, &now, cost).is_empty());
    }
}
