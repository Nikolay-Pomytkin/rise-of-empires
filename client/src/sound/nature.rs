//! The land under the camera: leaves, wind, rivers, surf and crickets, and
//! now and then a bird or an owl. It is worked out from the map, which never
//! changes, the hour, and what the player has explored: water or a wood
//! still in the black makes no sound.
use bevy::prelude::*;
use shared::{Biome, GameMap, MapNode, ResourceType};

use super::cues::Part;
use super::scene::Listener;
use super::{Cue, Output, Requests, Settings, Voice};
use crate::fog::{FogOfWar, Knowledge};
use crate::iso::screen_to_grid;

/// A stretch of one of the land's own sounds, in stereo. It fades in and out
/// over [`JOIN`] seconds (`tools/audio/nature.py`), and the next begins as it
/// starts to fade, so together they never stop and never repeat a seam.
pub(super) struct Bed {
    pub file: &'static str,
    gain: f32,
    seconds: f32,
}

const JOIN: f32 = 3.0;

const FOREST: usize = 0;
const RIVER: usize = 1;
const SEA: usize = 2;
const WIND: usize = 3;
const NIGHT: usize = 4;
pub(super) const BEDS: [Bed; 5] = [
    bed("forest", 0.58, 17.0),
    bed("river", 0.50, 15.0),
    bed("sea", 0.62, 21.0),
    bed("wind", 0.60, 19.0),
    bed("night", 0.62, 17.0),
];

const fn bed(file: &'static str, gain: f32, seconds: f32) -> Bed {
    Bed {
        file,
        gain,
        seconds,
    }
}

impl Bed {
    fn play(&self, playing: &mut Vec<(Voice, f32)>, out: &mut Output, dt: f32, gain: f32) {
        for (_, age) in playing.iter_mut() {
            *age += dt;
        }
        playing.retain(|(voice, _)| !voice.finished());
        if gain <= 0.0 {
            playing.clear();
            return;
        }
        // The files begin with a few silent milliseconds.
        if playing.iter().all(|(_, age)| *age >= self.seconds - JOIN) {
            playing.extend(
                out.play(self.file, gain, 0.0, 1.0)
                    .map(|voice| (voice, 0.0)),
            );
        }
        for (voice, _) in playing.iter() {
            voice.set_volume(gain);
        }
    }
}

/// The ranks behind the individual blows. Like the land this is stereo
/// ambience, but an alarm or even an impact on its own tells us nothing
/// about whether there are troops fighting in view.
pub(super) const RANKS: Bed = bed("ranks", 0.58, 19.0);

#[derive(Default)]
pub(super) struct Battlefield {
    playing: Vec<(Voice, f32)>,
    since: Option<f32>,
    strength: f32,
    level: f32,
}

impl Battlefield {
    pub(super) fn observe(&mut self, dt: f32, requests: &Requests) {
        // Only blows and launches already admitted by fog and camera.
        // A volley in a single half-second counts as one exchange.
        let near = requests
            .best
            .iter()
            .filter_map(|(cue, source)| {
                matches!(
                    cue,
                    Cue::Spear
                        | Cue::Clash
                        | Cue::Bayonet
                        | Cue::Bow
                        | Cue::Sling
                        | Cue::Siege
                        | Cue::Gun
                        | Cue::Burst
                        | Cue::Shot
                        | Cue::Cannon
                        | Cue::Tank
                )
                .then_some(source.volume)
            })
            .fold(0.0, f32::max);
        self.since = self.since.map(|age| age + dt).filter(|&age| age < 2.5);
        if self.since.is_none() {
            self.strength = 0.0;
        }
        if near > 0.0 && self.since.is_none_or(|age| age >= 0.5) {
            if self.since.is_some() {
                self.strength = near.min(1.0);
            }
            self.since = Some(0.0);
        }
        self.level += (self.strength - self.level) * (1.0 - (-dt / 0.55).exp());
    }

    pub(super) fn wants(&self) -> bool {
        self.strength > 0.0
    }

    pub(super) fn play(&mut self, out: &mut Output, dt: f32, settings: &Settings, scale: f32) {
        // If the download missed this fight, never start its tail in peace.
        let level = if self.level < FAINT || (!self.wants() && self.playing.is_empty()) {
            0.0
        } else {
            self.level * settings.master_volume * settings.ambience_volume * RANKS.gain * scale
        };
        RANKS.play(&mut self.playing, out, dt, level);
    }
}

/// Below this a bed is not worth playing, or fetching.
const FAINT: f32 = 0.0015;
/// Seconds between looks at what is under the camera.
const LOOK_EVERY: f32 = 0.3;
/// Seconds a bed takes to follow the camera most of the way.
const FOLLOW: f32 = 0.9;

/// How thick the trees stand, in squares of [`GLADE`] tiles.
pub(super) struct Woods {
    seed: u64,
    half: i32,
    side: usize,
    trees: Vec<u8>,
}

const GLADE: i32 = 4;
/// Trees in a square that make it as loud as a wood gets.
const THICK: f32 = 3.0;

impl Woods {
    pub fn new(seed: u64, half: i32, nodes: &[MapNode]) -> Self {
        let side = (2 * half / GLADE + 1) as usize;
        let mut woods = Self {
            seed,
            half,
            side,
            trees: vec![0; side * side],
        };
        for node in nodes.iter().filter(|n| n.resource == ResourceType::Wood) {
            if let Some(square) = woods.square(node.position[0], node.position[2]) {
                woods.trees[square] = woods.trees[square].saturating_add(1);
            }
        }
        woods
    }

    fn square(&self, x: f32, z: f32) -> Option<usize> {
        let index = |v: f32| (v.round() as i32 + self.half).div_euclid(GLADE);
        let (col, row) = (index(x), index(z));
        let side = self.side as i32;
        (col >= 0 && row >= 0 && col < side && row < side)
            .then(|| row as usize * self.side + col as usize)
    }

    fn thickness(&self, x: f32, z: f32) -> f32 {
        self.square(x, z)
            .map_or(0.0, |i| (f32::from(self.trees[i]) / THICK).min(1.0))
    }
}

/// What the player can see of the land, each a share (0..=1) of the view,
/// the middle counting for more than the edges.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Lie {
    pub land: f32,
    pub woods: f32,
    pub river: f32,
    pub sea: f32,
    /// Snow and sand: land with little growing on it.
    pub bare: f32,
}

/// Places in view something could call from, on the camera plane.
#[derive(Default)]
struct Perches {
    trees: Vec<Vec2>,
    shore: Vec<Vec2>,
}

fn survey(
    listener: &Listener,
    map: &GameMap,
    woods: &Woods,
    fog: Option<&FogOfWar>,
) -> (Lie, Perches) {
    const ACROSS: i32 = 6;
    const DOWN: i32 = 5;
    let mut lie = Lie::default();
    let mut perches = Perches::default();
    let mut all = 0.0;
    for row in -DOWN..=DOWN {
        for col in -ACROSS..=ACROSS {
            let relative = Vec2::new(col as f32 / ACROSS as f32, row as f32 / DOWN as f32) * 0.94;
            let edge = relative.abs().max_element();
            let weight = 1.0 - edge * edge;
            all += weight;
            let point = listener.center + relative * listener.half;
            let grid = screen_to_grid(point);
            if !map.on_map(grid.x, grid.y)
                || fog.is_some_and(|fog| fog.at(grid.x, grid.y) == Knowledge::Unexplored)
            {
                continue;
            }
            if !map.is_land(grid.x, grid.y) {
                let tile = (grid + 0.5).floor().as_ivec2();
                if map.river(tile.x, tile.y).flow == [0, 0] {
                    lie.sea += weight;
                    perches.shore.push(point);
                } else {
                    lie.river += weight;
                }
                continue;
            }
            lie.land += weight;
            // Pines in the snow and a few palms stir less than a green wood.
            let (leaves, bare) = match map.biome_at(grid.x, grid.y) {
                Biome::Temperate => (1.0, 0.0),
                Biome::Winter => (0.5, weight),
                Biome::Desert => (0.35, weight),
            };
            let thick = woods.thickness(grid.x, grid.y);
            lie.woods += weight * thick * leaves;
            lie.bare += bare;
            if thick > 0.0 {
                perches.trees.push(point);
            }
        }
    }
    for share in [
        &mut lie.land,
        &mut lie.woods,
        &mut lie.river,
        &mut lie.sea,
        &mut lie.bare,
    ] {
        *share /= all;
    }
    (lie, perches)
}

/// How dark it is at `hour`, 0 by day and 1 by night.
pub(super) fn darkness(hour: f32) -> f32 {
    let from_noon = (hour - 12.0).abs();
    ((from_noon - 5.6) / 1.9).clamp(0.0, 1.0)
}

/// How loud each bed is, 0..=1, over land that lies like this, at this hour,
/// from this high up. High above the ground its small sounds thin out and
/// the wind is left.
fn levels(lie: &Lie, dark: f32, zoom: f32) -> [f32; BEDS.len()] {
    // A quarter of the view is enough to hear a thing well.
    let some = |share: f32| (share * 4.0).min(1.0).sqrt();
    let height = ((zoom - 1.0) / 2.0).clamp(0.0, 1.0);
    let near = 1.0 - 0.72 * height;
    let known = (lie.land + lie.river + lie.sea).min(1.0);
    let mut levels = [0.0; BEDS.len()];
    levels[FOREST] = some(lie.woods) * near * (1.0 - 0.45 * dark);
    levels[RIVER] = some(lie.river * 2.5) * near;
    levels[SEA] = some(lie.sea) * near.max(0.5);
    levels[WIND] = known * (0.16 + 0.34 * some(lie.bare) + 0.5 * height);
    levels[NIGHT] = some(lie.land - lie.bare) * dark * near;
    levels
}

#[derive(Default)]
pub(super) struct Nature {
    woods: Option<Woods>,
    look_in: f32,
    wanted: [f32; BEDS.len()],
    level: [f32; BEDS.len()],
    /// What is playing of each bed, and for how long it has been.
    playing: [Vec<(Voice, f32)>; BEDS.len()],
    lie: Lie,
    perches: Perches,
    dark: f32,
    call_in: f32,
    dice: u32,
}

impl Nature {
    /// Look at the land under the camera and, now and then, let something
    /// living there call.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn listen(
        &mut self,
        dt: f32,
        seed: u64,
        map: &GameMap,
        nodes: &[MapNode],
        fog: Option<&FogOfWar>,
        listener: &Listener,
        hour: f32,
        requests: &mut Requests,
    ) {
        self.look_in -= dt;
        if self.look_in <= 0.0 || self.woods.as_ref().is_none_or(|w| w.seed != seed) {
            self.look_in = LOOK_EVERY;
            let woods = match self.woods.take().filter(|w| w.seed == seed) {
                Some(woods) => woods,
                None => Woods::new(seed, map.half(), nodes),
            };
            (self.lie, self.perches) = survey(listener, map, &woods, fog);
            self.woods = Some(woods);
            self.dark = darkness(hour);
            self.wanted = levels(&self.lie, self.dark, listener.zoom);
        }
        self.call_in -= dt;
        if self.call_in > 0.0 {
            return;
        }
        let callers = [
            (Cue::Bird, self.lie.woods * (1.0 - self.dark)),
            (Cue::Dove, self.lie.woods * (1.0 - self.dark) * 0.16),
            (Cue::Owl, self.lie.woods * self.dark * 0.7),
            (Cue::Gull, self.lie.sea * (1.0 - self.dark) * 0.3),
        ];
        let all: f32 = callers.iter().map(|(_, chance)| chance).sum();
        // The more there is of them, the sooner the next: five seconds or so
        // in a wood, half a minute over the odd tree. At first light they
        // hardly stop.
        let dawn = if (4.5..8.0).contains(&hour) { 0.6 } else { 1.0 };
        self.call_in = (0.7 + 0.8 * self.roll()) * dawn * (3.4 / (all + 0.12)).clamp(5.0, 26.0);
        let mut pick = self.roll() * all;
        for (cue, chance) in callers {
            pick -= chance;
            if chance <= 0.01 || pick > 0.0 {
                continue;
            }
            let roll = self.roll();
            let perches = if cue == Cue::Gull {
                &self.perches.shore
            } else {
                &self.perches.trees
            };
            let at = perches.get((roll * perches.len() as f32) as usize);
            if let Some(source) = at.and_then(|&at| listener.source(at)) {
                requests.offer(cue, source);
            }
            break;
        }
    }

    /// Only for which bird sings next, and when: nothing in the match.
    fn roll(&mut self) -> f32 {
        self.dice = self.dice.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.dice >> 8) as f32 / (1 << 24) as f32
    }

    /// Beds wanted now, for fetching.
    pub(super) fn wants(&self) -> impl Iterator<Item = &'static str> + '_ {
        BEDS.iter()
            .zip(self.wanted)
            .filter(|(bed, wanted)| wanted * bed.gain > FAINT)
            .map(|(bed, _)| bed.file)
    }

    /// Bring each bed to its level, laying the next stretch over the end of
    /// the last. `scale` is how loud the rest of the mix lets them be.
    pub(super) fn play(&mut self, out: &mut Output, dt: f32, settings: &Settings, scale: f32) {
        let part = Part::Nature;
        let volume = settings.master_volume * part.channel(settings) * part.level() * scale;
        for (i, bed) in BEDS.iter().enumerate() {
            let step = 1.0 - (-dt / FOLLOW).exp();
            self.level[i] += (self.wanted[i] - self.level[i]) * step;
            let weight = bed.gain * self.level[i];
            let gain = if weight <= FAINT {
                0.0
            } else {
                volume * weight
            };
            bed.play(&mut self.playing[i], out, dt, gain);
        }
    }

    /// What it has seen, and how loud each bed is.
    #[cfg(test)]
    pub(super) fn state(&self) -> (Lie, [f32; BEDS.len()]) {
        (self.lie, self.level)
    }

    /// Stop: a menu, a pause or another match.
    pub(super) fn quiet(&mut self) {
        for playing in &mut self.playing {
            playing.clear();
        }
        self.level = default();
        self.wanted = default();
        self.look_in = 0.0;
        self.call_in = 4.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{EntityId, MapKind};

    #[test]
    fn the_field_follows_repeated_visible_blows_and_fades_in_quiet() {
        let mut field = Battlefield::default();
        let mut requests = Requests::default();
        requests.notify(Cue::Siren);
        requests.notify(Cue::Blast);
        field.observe(0.5, &requests);
        let listener = above(0., 0., 1.);
        assert!(listener.source(Vec2::splat(1000.)).is_none());
        requests.offer(Cue::Bow, listener.source(Vec2::new(320., 0.)).unwrap());
        field.observe(0.5, &requests);
        field.observe(0.1, &requests);
        assert!(!field.wants(), "one volley");
        field.observe(0.5, &requests);
        assert_eq!(field.strength, 0.75);
        requests.best.clear();
        for _ in 0..30 {
            field.observe(0.25, &requests);
        }
        assert!(!field.wants());
        assert!(field.level < FAINT);
        requests.notify(Cue::Clash);
        field.observe(0.25, &requests);
        assert!(!field.wants(), "fresh start");
    }

    fn above(x: f32, z: f32, zoom: f32) -> Listener {
        Listener {
            center: crate::iso::grid_to_screen(x, z),
            half: Vec2::new(640.0, 400.0) * zoom,
            zoom,
        }
    }

    fn tree(id: u64, x: f32, z: f32) -> MapNode {
        MapNode {
            id: EntityId::new(id),
            resource: ResourceType::Wood,
            position: [x, 0.0, z],
        }
    }

    /// Somewhere on `map` where `fits` holds for every tile round about.
    fn somewhere(map: &GameMap, fits: impl Fn(i32, i32) -> bool) -> (f32, f32) {
        let half = map.half() - 14;
        (-half..=half)
            .flat_map(|z| (-half..=half).map(move |x| (x, z)))
            .find(|&(x, z)| {
                (-12..=12)
                    .step_by(4)
                    .all(|dz| (-12..=12).step_by(4).all(|dx| fits(x + dx, z + dz)))
            })
            .map(|(x, z)| (x as f32, z as f32))
            .expect("such a place")
    }

    #[test]
    fn the_sea_is_heard_at_sea_and_only_once_it_has_been_found() {
        let map = GameMap::generate(MapKind::Islands, 7, 96);
        let woods = Woods::new(7, map.half(), &[]);
        let (x, z) = somewhere(&map, |x, z| !map.is_land(x as f32, z as f32));
        let listener = above(x, z, 1.0);
        let (lie, perches) = survey(&listener, &map, &woods, None);
        assert!(lie.sea > 0.9 && lie.land < 0.1, "{lie:?}");
        assert!(!perches.shore.is_empty() && perches.trees.is_empty());
        let loud = levels(&lie, 0.0, 1.0);
        assert!(loud[SEA] > 0.9 && loud[FOREST] == 0.0 && loud[NIGHT] == 0.0);

        // Black on the player's map: silence, and no gull to give it away.
        let mut fog = FogOfWar::new(map.half(), default(), default());
        let (lie, perches) = survey(&listener, &map, &woods, Some(&fog));
        assert_eq!(lie, Lie::default());
        assert!(perches.shore.is_empty());
        assert_eq!(levels(&lie, 0.0, 1.0), [0.0; BEDS.len()]);
        fog.restamp(&[(Vec2::new(x, z), 40.0)]);
        let (lie, _) = survey(&listener, &map, &woods, Some(&fog));
        assert!(lie.sea > 0.9);
        // What was seen and left is still there to hear, as the map shows it.
        fog.restamp(&[]);
        assert!(survey(&listener, &map, &woods, Some(&fog)).0.sea > 0.9);
    }

    #[test]
    fn a_wood_sings_by_day_and_crickets_take_over_at_night() {
        let map = GameMap::generate(MapKind::Open, 3, 96);
        let trees: Vec<_> = (0..1600)
            .map(|i| tree(i, (i % 40) as f32 - 20.0, (i / 40) as f32 - 20.0))
            .collect();
        let woods = Woods::new(3, map.half(), &trees);
        let near = survey(&above(0.0, 0.0, 1.0), &map, &woods, None).0;
        assert!(near.woods > 0.5, "{near:?}");
        let (day, night) = (levels(&near, 0.0, 1.0), levels(&near, 1.0, 1.0));
        assert!(day[FOREST] > night[FOREST] && day[NIGHT] == 0.0 && night[NIGHT] > 0.5);
        // From high up the wood thins out and the wind is left.
        let high = levels(&near, 0.0, 3.0);
        assert!(high[FOREST] < 0.4 * day[FOREST] && high[WIND] > 3.0 * day[WIND]);

        assert_eq!(darkness(12.0), 0.0);
        assert_eq!(darkness(16.8), 0.0);
        assert_eq!(darkness(0.0), 1.0);
        assert_eq!(darkness(21.0), 1.0);
        assert!(darkness(18.4) > 0.0 && darkness(18.4) < 1.0);
    }

    #[test]
    fn birds_call_from_the_trees_in_view_a_few_times_a_minute() {
        let map = GameMap::generate(MapKind::Open, 3, 96);
        let trees: Vec<_> = (0..1600)
            .map(|i| tree(i, (i % 40) as f32 - 20.0, (i / 40) as f32 - 20.0))
            .collect();
        let calls = |trees: &[MapNode], hour| {
            let mut nature = Nature::default();
            let mut heard = Vec::new();
            for _ in 0..600 * 60 {
                let mut requests = Requests::default();
                let listener = above(0.0, 0.0, 1.0);
                nature.listen(
                    1.0 / 60.0,
                    3,
                    &map,
                    trees,
                    None,
                    &listener,
                    hour,
                    &mut requests,
                );
                heard.extend(requests.best.into_keys());
            }
            heard
        };
        let day = calls(&trees, 12.0);
        // Ten minutes.
        assert!((60..140).contains(&day.len()), "{}", day.len());
        assert!(day.contains(&Cue::Dove) && !day.contains(&Cue::Owl) && !day.contains(&Cue::Gull));
        assert!(calls(&trees, 0.0).iter().all(|cue| *cue == Cue::Owl));
        assert!(calls(&[], 12.0).is_empty());
    }
}
