//! A farm's crops through the season. While citizens work a farm its field
//! grows: bare earth, shoots, a green crop, ripe, harvested, and round
//! again. Each stage is its own sprite ([`FARM_STAGE_ART`]), all in one
//! frame. The ripe crop gives way to stubble in swaths as citizens reap.
//! Other stages fade into one another.
//!
//! Some farms keep pigs instead ([`keeps_pigs`]: [`PIG_FARM_PERCENT`] of
//! them, picked from the match seed and the farm's id, so every client
//! picks the same ones and a farm keeps its look all match). A pig farm is
//! one pen all year ([`FARM_PIGS_ART`]), a muddy pen, and its farmers
//! scatter feed (sow) the whole time.
//!
//! This is presentation only, like an animation clock: the sim knows nothing
//! of it. Each client keeps its own season per farm, read off the snapshots
//! (how many citizens are working the farm), so a farm nobody works stands
//! still, and one with every slot worked goes round in [`SEASON_SECONDS`].

use std::collections::HashMap;

use bevy::prelude::*;
use shared::{CitizenActivity, Culture, EntityId, EntitySnapshot};

use crate::game_state::GameState;
use crate::overlays::{team_tint, TeamLayer};
use crate::presentation::SimVisual;
use crate::render::activity::{Activity, Colours};
use crate::render::harvest::Reaping;
use crate::render::{ArtAssets, FARM_PIGS_ART, FARM_STAGE_ART};
use crate::session::SimSession;

/// Seconds a farm takes to go through a season with every slot worked.
pub const SEASON_SECONDS: f32 = 90.0;
/// Seconds (at that pace) the next stage takes to fade in.
const FADE_SECONDS: f32 = 2.0;

/// How many farms in a hundred keep pigs.
pub const PIG_FARM_PERCENT: u64 = 30;

/// Whether the farm `farm` keeps pigs in a match started from `seed`.
pub fn keeps_pigs(seed: u64, farm: EntityId) -> bool {
    // splitmix64 of the two, so neighbouring ids and seeds spread evenly.
    let mut z = seed ^ farm.0.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    z % 100 < PIG_FARM_PERCENT
}

/// The stages of a farm's season, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FarmStage {
    Tilled,
    Sprouting,
    Growing,
    Ripe,
    Harvested,
}

impl FarmStage {
    pub const ALL: [FarmStage; 5] = [
        FarmStage::Tilled,
        FarmStage::Sprouting,
        FarmStage::Growing,
        FarmStage::Ripe,
        FarmStage::Harvested,
    ];

    /// Where the stage starts, as a share of the season. The crop spends
    /// longest ripe, the harvest it is grown for: nearly half the season,
    /// while its farmers mow it.
    fn start(self) -> f32 {
        match self {
            FarmStage::Tilled => 0.0,
            FarmStage::Sprouting => 0.07,
            FarmStage::Growing => 0.2,
            FarmStage::Ripe => 0.4,
            FarmStage::Harvested => 0.88,
        }
    }

    /// Where the stage ends, as a share of the season.
    fn end(self) -> f32 {
        match self {
            FarmStage::Harvested => 1.0,
            stage => stage.next().start(),
        }
    }

    pub fn next(self) -> Self {
        let i = self as usize;
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    /// The stage's sprite in the art manifest, before any culture suffix.
    pub fn art(self) -> &'static str {
        FARM_STAGE_ART[self as usize]
    }

    /// The stage `progress` (in seasons; only its fraction counts) is in,
    /// and how far the next stage has faded in over it, 0..=1.
    pub fn at(progress: f32) -> (Self, f32) {
        let p = progress.rem_euclid(1.0);
        let stage = Self::ALL
            .into_iter()
            .rev()
            .find(|stage| p >= stage.start())
            .unwrap_or(FarmStage::Tilled);
        let fade = FADE_SECONDS / SEASON_SECONDS;
        let t = (1.0 - (stage.end() - p) / fade).clamp(0.0, 1.0);
        (stage, t * t * (3.0 - 2.0 * t))
    }
}

/// A farm's field: how far through its season it is, in seasons (0..1).
#[derive(Component)]
pub struct FarmCrops {
    pub progress: f32,
    culture: Culture,
    /// Its owner's era, as when it was drawn (a farm is drawn again when
    /// that changes its look).
    era: u8,
    shown: Option<FarmStage>,
    /// Whether it keeps pigs, once worked out ([`keeps_pigs`]).
    pigs: Option<bool>,
    /// Its pig pen is up.
    pen_shown: bool,
}

impl FarmCrops {
    pub fn new(culture: Culture, era: u8, progress: f32) -> Self {
        Self {
            progress,
            culture,
            era,
            shown: None,
            pigs: None,
            pen_shown: false,
        }
    }
}

/// Each farm's stage (by its sim id), so its farmers sow or reap.
#[derive(Resource, Default)]
pub struct FarmStages(pub HashMap<EntityId, FarmStage>);

/// The next stage's sprite, a child of the farm drawn between its base and
/// its team layer, fading in as the stage turns.
#[derive(Component)]
pub struct CropFade;

/// How many citizens are at work in each workplace (arrived, not on their
/// way).
fn at_work(entities: &[EntitySnapshot]) -> HashMap<EntityId, u32> {
    let mut working = HashMap::new();
    for state in entities.iter().filter_map(|e| e.citizen.as_ref()) {
        if let (CitizenActivity::Working, Some(building)) = (state.activity, state.building) {
            *working.entry(building).or_insert(0) += 1;
        }
    }
    working
}

/// How far a season moves in `dt` seconds with `working` of `slots` work
/// slots in use.
fn growth(dt: f32, working: u32, slots: u32) -> f32 {
    let slots = slots.max(1);
    dt * working.min(slots) as f32 / slots as f32 / SEASON_SECONDS
}

/// Grow every farm's crops and show the stage they are at.
#[allow(clippy::type_complexity)]
pub fn grow_crops(
    mut commands: Commands,
    images: Res<Assets<Image>>,
    server: Option<Res<AssetServer>>,
    time: Res<Time>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    art: Option<Res<ArtAssets>>,
    mut stages: ResMut<FarmStages>,
    mut reaping: Reaping,
    mut farms: Query<
        (
            Entity,
            &SimVisual,
            &mut FarmCrops,
            &mut Sprite,
            &bevy::sprite::Anchor,
            &Children,
            Option<&mut Activity>,
        ),
        (Without<TeamLayer>, Without<CropFade>),
    >,
    mut team_layers: Query<&mut Sprite, (With<TeamLayer>, Without<FarmCrops>, Without<CropFade>)>,
    mut fades: Query<
        (&mut Sprite, &mut Visibility, Has<Colours>),
        (With<CropFade>, Without<FarmCrops>, Without<TeamLayer>),
    >,
) {
    let (Some(current), Some(art)) = (session.current.as_ref(), art.as_deref()) else {
        return;
    };
    // A local match stops while paused, and so do the crops; one a server
    // runs goes on behind the menu.
    let dt = if session.remote {
        time.delta_secs()
    } else {
        crate::presentation::effect_step(state.get(), &session, time.delta_secs())
    };
    let working = at_work(&current.entities);
    stages.0.clear();
    for (root, visual, mut crops, mut sprite, anchor, children, activity) in &mut farms {
        let Ok(index) = current
            .entities
            .binary_search_by_key(&visual.sim_id.0, |e| e.id.0)
        else {
            continue;
        };
        let farm = &current.entities[index];
        let pigs = *crops
            .pigs
            .get_or_insert_with(|| keeps_pigs(session.seed, visual.sim_id));
        // The pen fades over the newly fenced field during construction.
        // Only finished pens get a feeding loop, matched to the actual sprite.
        if pigs && farm.construction.is_none() {
            if !crops.pen_shown {
                if let Some(look) = art
                    .cultured_sprite(FARM_PIGS_ART, crops.culture, crops.era)
                    .filter(|look| look.ready(&images, server.as_deref()))
                {
                    sprite.image = look.layers.base.clone();
                    if let Some(team) = &look.layers.team {
                        for child in children.iter() {
                            if let Ok(mut layer) = team_layers.get_mut(child) {
                                layer.image = team.clone();
                            }
                        }
                    }
                    if let Some(clip) = Activity::for_sprite(&sprite) {
                        commands.entity(root).insert(clip);
                    }
                    crops.pen_shown = true;
                }
            }
            for child in children.iter() {
                if let Ok((_, mut visibility, paint)) = fades.get_mut(child) {
                    if paint {
                        commands.entity(child).despawn();
                    } else {
                        visibility.set_if_neq(Visibility::Hidden);
                    }
                }
            }
            continue;
        }
        if crops.pen_shown {
            // Seeking back from a finished pen must put the bare field back.
            if let Some(mut activity) = activity {
                activity.clear_layers(&mut commands);
                commands.entity(root).remove::<Activity>();
            }
            crops.pen_shown = false;
            crops.shown = None;
        }
        // Nothing grows on a field still being laid out.
        if farm.construction.is_none() {
            let slots = farm.workplace.as_ref().map_or(1, |w| w.slots);
            let busy = working.get(&farm.id).copied().unwrap_or(0);
            crops.progress = (crops.progress + growth(dt, busy, slots)).rem_euclid(1.0);
        }
        let (stage, fade) = if pigs && visual.revealed {
            let p = crate::presentation::construction_progress(&session, farm).unwrap_or_default();
            let t = ((p - 0.68) / 0.32).clamp(0., 1.);
            (FarmStage::Tilled, t * t * (3. - 2. * t))
        } else {
            FarmStage::at(crops.progress)
        };
        stages.0.insert(visual.sim_id, stage);
        // Use the same season clock as the reapers. Leave the whole crop
        // standing while its cut artwork is still arriving on the web.
        let ripe = stage == FarmStage::Ripe && farm.construction.is_none() && !pigs;
        let mut cover = ripe && crops.shown == Some(FarmStage::Growing);
        if !pigs && (crops.shown.is_none() || ripe || crops.shown == Some(FarmStage::Ripe)) {
            let team = children.iter().find(|&child| team_layers.contains(child));
            let start = FarmStage::Ripe.start();
            let progress = ripe.then(|| (crops.progress - start) / (FarmStage::Ripe.end() - start));
            cover |= reaping.show(&mut commands, root, team, progress, || {
                art.cultured_sprite(FarmStage::Harvested.art(), crops.culture, crops.era)
                    .filter(|look| {
                        images.contains(look.layers.base.id())
                            && look
                                .layers
                                .team
                                .as_ref()
                                .is_none_or(|image| images.contains(image.id()))
                    })
            });
        }
        // Keep the ripe overlay through the first draw of the new grain
        // texture, including a late arrival of the stubble on the web.
        let fade = if cover {
            1.
        } else if ripe {
            0.
        } else {
            fade
        };
        if crops.shown != Some(stage) {
            if let Some(look) = art.cultured_sprite(stage.art(), crops.culture, crops.era) {
                sprite.image = look.layers.base.clone();
                if let Some(team) = &look.layers.team {
                    for child in children.iter() {
                        if let Ok(mut layer) = team_layers.get_mut(child) {
                            layer.image = team.clone();
                        }
                    }
                }
            }
            crops.shown = Some(stage);
        }
        let name = if cover {
            stage.art()
        } else if pigs {
            FARM_PIGS_ART
        } else {
            stage.next().art()
        };
        let next = if fade > 0. {
            art.cultured_sprite(name, crops.culture, crops.era)
                .filter(|look| !pigs || look.ready(&images, server.as_deref()))
        } else {
            None
        };
        // Some fields have a scarecrow with its own team marking. Fade
        // both away only once the new ground is practically opaque.
        let alpha = if pigs && next.is_some() {
            let old = 0.998 * (1. - fade.powi(6));
            if sprite.color.alpha() != old {
                sprite.color.set_alpha(old);
            }
            fade
        } else {
            fade * sprite.color.alpha()
        };
        let mut mask = next
            .filter(|_| pigs || cover)
            .and_then(|look| look.layers.team.as_ref());
        for child in children.iter() {
            let Ok((mut overlay, mut visibility, paint)) = fades.get_mut(child) else {
                continue;
            };
            let (image, tint) = if paint {
                let Some(image) = mask.take() else {
                    commands.entity(child).despawn();
                    continue;
                };
                (image, team_tint(farm.owner))
            } else if let Some(look) = next {
                (&look.layers.base, Color::WHITE)
            } else {
                visibility.set_if_neq(Visibility::Hidden);
                continue;
            };
            if overlay.image != *image {
                overlay.image = image.clone();
            }
            let color = tint.with_alpha(alpha);
            if overlay.color != color {
                overlay.color = color;
            }
            visibility.set_if_neq(Visibility::Inherited);
        }
        if let Some(image) = mask {
            commands.spawn((
                CropFade,
                Colours,
                ChildOf(root),
                Sprite {
                    image: image.clone(),
                    custom_size: sprite.custom_size,
                    color: team_tint(farm.owner).with_alpha(alpha),
                    ..default()
                },
                *anchor,
                Transform::from_xyz(0., 0., 0.000015),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_season_goes_round_the_stages_in_order() {
        let mut seen = vec![FarmStage::at(0.0).0];
        for k in 1..1000 {
            let (stage, _) = FarmStage::at(k as f32 / 1000.0);
            if *seen.last().unwrap() != stage {
                seen.push(stage);
            }
        }
        assert_eq!(seen, FarmStage::ALL);
        // Round again.
        assert_eq!(FarmStage::at(1.0).0, FarmStage::Tilled);
        assert_eq!(FarmStage::at(1.6).0, FarmStage::Ripe);
        // Ripe for nearly half the season, longer than all the growing.
        let ripe = FarmStage::Ripe.end() - FarmStage::Ripe.start();
        assert!(ripe > FarmStage::Ripe.start() && ripe > 0.45, "{ripe}");
        assert_eq!(FarmStage::Harvested.next(), FarmStage::Tilled);
    }

    #[test]
    fn the_next_stage_fades_in_just_before_it_starts() {
        // Mid-stage: nothing fading.
        assert_eq!(FarmStage::at(0.3), (FarmStage::Growing, 0.0));
        // Just before ripe: growing still, ripe nearly faded in.
        let (stage, fade) = FarmStage::at(0.4 - 0.001);
        assert_eq!(stage, FarmStage::Growing);
        assert!(fade > 0.9, "{fade}");
        // Half way through the fade.
        let half = 0.4 - FADE_SECONDS / SEASON_SECONDS / 2.0;
        let (_, fade) = FarmStage::at(half);
        assert!((fade - 0.5).abs() < 0.01, "{fade}");
        // The season's last stage fades into the first.
        let (stage, fade) = FarmStage::at(0.9999);
        assert_eq!(stage, FarmStage::Harvested);
        assert!(fade > 0.9);
    }

    #[test]
    fn about_a_third_of_farms_keep_pigs_the_same_ones_every_time() {
        let pigs = |seed: u64| {
            (1..=1000)
                .filter(|&id| keeps_pigs(seed, EntityId::new(id)))
                .count()
        };
        for seed in [0, 1, 7, 123_456_789, u64::MAX] {
            let n = pigs(seed);
            assert!((250..=350).contains(&n), "seed {seed}: {n} of 1000");
        }
        // The same seed and farm always agree; another seed picks others.
        assert_eq!(
            keeps_pigs(42, EntityId::new(9)),
            keeps_pigs(42, EntityId::new(9))
        );
        let differ = (1..=200)
            .filter(|&id| keeps_pigs(1, EntityId::new(id)) != keeps_pigs(2, EntityId::new(id)))
            .count();
        assert!(differ > 50, "{differ}");
    }

    #[test]
    fn crops_grow_with_the_workers_and_stand_still_without() {
        assert_eq!(growth(1.0, 0, 2), 0.0);
        let full = growth(SEASON_SECONDS, 2, 2);
        assert!((full - 1.0).abs() < 1e-6);
        assert!((growth(SEASON_SECONDS, 1, 2) - 0.5).abs() < 1e-6);
        // More workers than slots (never, but) count as a full farm.
        assert!((growth(SEASON_SECONDS, 5, 2) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn only_citizens_at_work_count() {
        use shared::{CitizenState, EntityType, UnitType};
        let citizen = |id: u64, activity: CitizenActivity, building: Option<u64>| EntitySnapshot {
            id: EntityId::new(id),
            entity_type: EntityType::Unit(UnitType::Citizen),
            position: [0.0; 3],
            owner: None,
            health: None,
            selected_by: Vec::new(),
            citizen: Some(CitizenState {
                activity,
                building: building.map(EntityId::new),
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
        };
        let working = at_work(&[
            citizen(1, CitizenActivity::Working, Some(9)),
            citizen(2, CitizenActivity::Working, Some(9)),
            citizen(3, CitizenActivity::ToWork, Some(9)),
            citizen(4, CitizenActivity::Idle, None),
        ]);
        assert_eq!(working.get(&EntityId::new(9)), Some(&2));
        assert_eq!(working.len(), 1);
    }
}
