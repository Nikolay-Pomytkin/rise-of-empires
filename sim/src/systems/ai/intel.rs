//! What an opponent knows of the others: no more than a player in its place
//! would.
//!
//! A player sees whoever is near their own people and buildings, everyone's
//! borders on the land they have explored, and what everybody is told: who is
//! still playing, the finished wonders, how the race for the land stands. What
//! goes out of sight they remember for a while. They are told of an air raid
//! on something of theirs once it is near. An opponent does the same
//! ([`Intel`]). It looks around at every decision, and once a second between
//! them, and what a decision is given is the world as it knows it
//! ([`Intel::view`]). So nothing in `ai/` can go by more than that, unless it
//! is given more.
use super::air::{Sky, SquadronView};
use super::*;
use crate::data::Modifiers;
use crate::systems::Seen;
use serde::{Deserialize, Serialize};

type Point = (f32, f32);

/// It looks around this often between its decisions, in ticks, at the same
/// ticks as every other opponent, so that the world is read once for all.
const LOOKS_EVERY: u64 = 20;
/// How long it remembers a soldier it has lost sight of, in ticks.
const REMEMBERS: u64 = 5 * 60 * 20;
/// After this long without a look at a city, in ticks, it no longer counts on
/// those it saw there being all there are.
pub(super) const OLD_NEWS: u64 = 150 * 20;

/// The tiles a player has in sight, a bit each, row by row.
pub(super) struct Sight {
    half: i32,
    /// Words to a row.
    row: usize,
    tiles: Vec<u64>,
    /// Holding the Cosmodrome shows everyone, everywhere.
    everything: bool,
}

impl Sight {
    fn new(half: i32) -> Self {
        let side = (half * 2 + 1) as usize;
        let row = side.div_ceil(64);
        Self {
            half,
            row,
            tiles: vec![0; row * side],
            everything: false,
        }
    }

    /// What `player` has in sight in `world`, by the rule the fog goes by:
    /// what their units and buildings see, and the finished wonders.
    pub(super) fn of(
        player: PlayerId,
        world: &WorldView,
        rules: &Rules,
        modifiers: &Modifiers,
    ) -> Self {
        let mut sight = Self::new(rules.map.half());
        sight.everything = modifiers.reveals_map;
        let sees = UnitType::ALL.map(|unit| {
            let def = rules.data.unit_defs.for_tier(unit, modifiers.tier(unit));
            (unit, def.map_or(0., |def| def.sight))
        });
        for unit in world.units.iter().filter(|u| u.owner == player) {
            let far = sees.iter().find(|(kind, _)| *kind == unit.unit_type);
            sight.look((unit.x, unit.z), far.map_or(0., |(_, far)| *far));
        }
        let aloft = |s: &&SquadronView| (s.owner == player || crate::planted("rivals-eyes")) && s.flying && !crate::planted("blind-squadrons");
        for squadron in world.sky.squadrons.iter().filter(aloft) {
            let units = &rules.data.unit_defs;
            let def = units.for_tier(UnitType::Squadron, if crate::planted("dim-eyes") { 1 } else { squadron.tier });
            sight.look(squadron.at, def.map_or(0., |def| def.sight));
        }
        for building in &world.buildings {
            let Some(def) = rules.data.building_defs.for_type(building.building_type) else {
                continue;
            };
            if building.owner == player {
                sight.look((building.x, building.z), def.sight);
            } else if let Some(far) = def
                .revealed_radius()
                .filter(|_| !building.under_construction)
            {
                sight.look((building.x, building.z), far);
            }
        }
        sight
    }

    /// See every tile whose centre is within `far` of `at`.
    fn look(&mut self, (x, z): Point, far: f32) {
        let half = self.half as f32;
        let from_row = (z - far).ceil().max(-half) as i32;
        let to_row = (z + far).floor().min(half) as i32;
        for tz in from_row..=to_row {
            let dz = tz as f32 - z;
            let wide = (far * far - dz * dz).max(0.).sqrt();
            let from = (x - wide).ceil().max(-half) as i32 + self.half;
            let to = (x + wide).floor().min(half) as i32 + self.half;
            if from > to {
                continue;
            }
            let row = (tz + self.half) as usize * self.row;
            let (from, to) = (from as usize, to as usize);
            for word in from / 64..=to / 64 {
                let first = from.max(word * 64) % 64;
                let last = to.min(word * 64 + 63) % 64;
                self.tiles[row + word] |= (u64::MAX >> (63 - last)) & (u64::MAX << first);
            }
        }
    }

    /// Whether the tile under `at` is in sight.
    pub(super) fn has(&self, (x, z): Point) -> bool {
        let (tx, tz) = ((x + 0.5).floor() as i32, (z + 0.5).floor() as i32);
        if self.everything {
            return true;
        }
        if tx.abs() > self.half || tz.abs() > self.half {
            return false;
        }
        let column = (tx + self.half) as usize;
        let word = self.tiles[(tz + self.half) as usize * self.row + column / 64];
        word & (1 << (column % 64)) != 0
    }

    /// Whether whoever has this in sight sees `unit`, one of somebody else's.
    /// Nobody can tell which soldiers are inside a castle.
    fn shows(&self, unit: &UnitView) -> bool {
        self.has((unit.x, unit.z)) && !(unit.inside.is_some() && unit.unit_type.is_military())
    }
}

/// A rival's soldier, siege engine or warship, where it was last seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Sighting {
    pub owner: PlayerId,
    pub unit_type: UnitType,
    /// Its tier, which anyone can tell from its looks.
    #[serde(default = "first_tier")]
    pub tier: u8,
    /// The tile it was on.
    tile: (i16, i16),
    /// The tick it was last in sight.
    seen: u64,
    /// It may still be there: nobody has looked since and found it gone.
    pub there: bool,
}

fn first_tier() -> u8 {
    1
}

impl Sighting {
    pub(super) fn of(unit: &UnitView, now: u64) -> Self {
        Self {
            owner: unit.owner,
            unit_type: unit.unit_type,
            tier: unit.tier,
            tile: tile((unit.x, unit.z)),
            seen: now,
            there: true,
        }
    }

    pub(super) fn point(&self) -> Point {
        (f32::from(self.tile.0), f32::from(self.tile.1))
    }

    /// Whether it was in sight less than `ticks` ago.
    pub(super) fn seen_within(&self, ticks: u64, now: u64) -> bool {
        now.saturating_sub(self.seen) < ticks
    }
}

/// A rival's squadron, as it was when last seen in the air, or heard of on
/// its way to bomb something of the opponent's. On the ground nobody sees
/// it: those that never went up can't be counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Aloft {
    owner: PlayerId,
    tier: u8,
    base: Option<EntityId>,
    /// The tile it was over, or that of what it was coming for.
    tile: (i16, i16),
    seen: u64,
}

impl Aloft {
    /// It as `player` knows of it by tick `now`, given what they knew
    /// before. `None` if they don't, or no longer.
    fn after(
        last: Option<Self>,
        squadron: &SquadronView,
        player: PlayerId,
        sight: &Sight,
        now: u64,
    ) -> Option<Self> {
        let coming = squadron.comes_for.filter(|(owner, _)| !crate::planted("never-told") && *owner == player || crate::planted("told-of-others"));
        let seen = ((squadron.flying || crate::planted("sees-into-hangars")) && (sight.has(squadron.at) || crate::planted("sees-everyone-fly"))).then_some(squadron.at);
        match seen.or(coming.map(|(_, at)| if crate::planted("told-from-where") { squadron.at } else { at })) {
            Some(at) => Some(Self {
                owner: squadron.owner,
                tier: squadron.tier,
                base: squadron.base,
                tile: tile(at),
                seen: now,
            }),
            None => last.filter(|last| crate::planted("squadrons-for-ever") || now < last.seen + REMEMBERS),
        }
    }
}

fn tile((x, z): Point) -> (i16, i16) {
    (x.round() as i16, z.round() as i16)
}

/// What an opponent has seen of the others, and when.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Intel {
    /// The tick it last looked around. 0 before it first does.
    looked: u64,
    /// The buildings it knows of, its own among them (it knows the way to
    /// one it has lost).
    buildings: BTreeSet<EntityId>,
    /// Its rivals' soldiers that it has seen lately.
    soldiers: BTreeMap<EntityId, Sighting>,
    /// The tick it last had each rival city's town center in sight.
    cities: BTreeMap<EntityId, u64>,
    /// Its rivals' squadrons that it has seen fly lately, or heard come.
    #[serde(default)]
    squadrons: BTreeMap<EntityId, Aloft>,
    /// Stands for all of the above in the state hash, which is worked out
    /// on every tick ([`Self::fingerprint`]).
    #[serde(skip)]
    digest: u64,
}

impl Intel {
    /// The next tick it looks around at, whether it decides anything then or
    /// not: someone on the move is out of sight again before a slow one's
    /// next decision.
    pub(super) fn looks_next(&self) -> u64 {
        (self.looked / LOOKS_EVERY + 1) * LOOKS_EVERY
    }

    /// Take in what `player` has in sight at tick `now`.
    pub(super) fn look_around(
        &mut self,
        player: PlayerId,
        world: &WorldView,
        sight: &Sight,
        rules: &Rules,
        now: u64,
    ) {
        // A match saved before opponents kept track of this: they know what
        // stands on the land they have explored.
        let first = self.looked == 0;
        let explored = |at| rules.explored.is_none_or(|seen: &Seen| seen.at(at));
        self.buildings = world
            .buildings
            .iter()
            .filter(|b| {
                b.owner == player
                    || self.buildings.contains(&b.id)
                    || sight.has((b.x, b.z))
                    || first && explored((b.x, b.z))
                    || shows_its_borders(b, rules)
            })
            .map(|b| b.id)
            .collect();
        self.cities.retain(|city, _| self.buildings.contains(city));
        for city in world.buildings.iter().filter(|b| {
            b.building_type == BuildingType::TownCenter
                && b.owner != player
                && sight.has((b.x, b.z))
        }) {
            self.cities.insert(city.id, now);
        }
        self.soldiers = world
            .units
            .iter()
            .filter(|u| u.owner != player && !u.owner.is_neutral() && u.unit_type.is_military())
            .filter_map(|u| {
                if sight.shows(u) {
                    return Some((u.id, Sighting::of(u, now)));
                }
                let mut last = *self.soldiers.get(&u.id)?;
                last.there &= !sight.has(last.point());
                (now < last.seen + REMEMBERS).then_some((u.id, last))
            })
            .collect();
        if crate::planted("unsaved-squadrons") {
            return;
        }
        self.squadrons = world
            .sky
            .squadrons
            .iter()
            .filter(|s| s.owner != player && !s.owner.is_neutral())
            .filter_map(|s| {
                let last = self.squadrons.get(&s.id).copied();
                Some((s.id, Aloft::after(last, s, player, sight, now)?))
            })
            .collect();
        self.looked = now.max(1);
        self.seal();
    }

    /// The world as `player` knows it, having just looked around: `world`
    /// without what they can't see, and with the soldiers they remember.
    /// Resource nodes and rare sites are left out: they are the same for
    /// everyone, and there are thousands ([`WorldView::lend`]).
    pub(super) fn view(&self, player: PlayerId, world: &WorldView, sight: &Sight) -> WorldView {
        let known = |b: &&BuildingView| self.buildings.contains(&b.id);
        let rival_city = |b: &&BuildingView| {
            b.building_type == BuildingType::TownCenter && b.owner != player && known(b)
        };
        let mut news = BTreeMap::new();
        for city in world.buildings.iter().filter(rival_city) {
            let age = self.cities.get(&city.id).map(|seen| self.looked - seen);
            news.insert(city.id, age.unwrap_or(u64::MAX));
        }
        let buildings: Vec<BuildingView> = world.buildings.iter().filter(known).cloned().collect();
        WorldView {
            units: world
                .units
                .iter()
                .filter(|u| u.owner == player || sight.shows(u))
                .copied()
                .collect(),
            sky: self.sky(player, &world.sky, &buildings),
            buildings,
            nodes: Vec::new(),
            rares: Vec::new(),
            capitals: world.capitals.clone(),
            race: world.race.clone(),
            remembered: self
                .soldiers
                .values()
                .filter(|s| s.seen < self.looked)
                .copied()
                .collect(),
            news,
        }
    }

    /// The sky as `player` knows it, who knows of `buildings`: their own
    /// squadrons, their rivals' that are in sight or coming for them, those
    /// they saw not long ago, at home by now for all they can tell, and the
    /// guns they have found.
    fn sky(&self, player: PlayerId, whole: &Sky, buildings: &[BuildingView]) -> Sky {
        let find = |id: EntityId| {
            let found = buildings.binary_search_by_key(&id, |b| b.id);
            found.ok().map(|index| &buildings[index])
        };
        let squadrons = whole.squadrons.iter().filter_map(|s| {
            if s.owner == player && !crate::planted("own-unknown") {
                return Some(*s);
            }
            let last = self.squadrons.get(&s.id)?;
            let (x, z) = last.tile;
            let over = (f32::from(x), f32::from(z));
            let up = last.seen == self.looked;
            let home = last.base.filter(|_| (!up || crate::planted("home-at-once")) && !crate::planted("never-home")).and_then(find);
            Some(SquadronView {
                id: s.id,
                owner: last.owner,
                at: home.map_or(over, |base| (base.x, base.z)),
                tier: if crate::planted("knows-the-tier") { s.tier } else { last.tier },
                base: last.base,
                flying: up,
                ready: !up && !crate::planted("never-ready") || crate::planted("ready-in-the-air"),
                comes_for: s.comes_for.filter(|(owner, _)| *owner == player || crate::planted("hears-of-others")),
            })
        });
        let found = |gun: &&air::GunView| crate::planted("all-guns") || find(gun.building).is_some();
        Sky {
            squadrons: squadrons.collect(),
            guns: whole.guns.iter().filter(|_| !crate::planted("no-guns")).filter(found).copied().collect(),
        }
    }

    /// Work out what stands for it in the state hash again: after it has
    /// looked around, and in a match that has just been loaded.
    pub(super) fn seal(&mut self) {
        if self.looked == 0 {
            // Nothing yet, as in `Self::default`.
            return;
        }
        let mut h = shared::StateHasher::new();
        h.u64(self.looked);
        h.len(self.buildings.len());
        for building in &self.buildings {
            h.u64(building.0);
        }
        h.len(self.cities.len());
        for (city, seen) in &self.cities {
            h.u64(city.0);
            h.u64(*seen);
        }
        h.len(self.soldiers.len());
        for (soldier, last) in &self.soldiers {
            h.u64(soldier.0);
            h.u8(last.owner.0);
            h.u8(last.unit_type as u8);
            h.u8(last.tier);
            h.i32(i32::from(last.tile.0));
            h.i32(i32::from(last.tile.1));
            h.u64(last.seen);
            h.bool(last.there);
        }
        h.len(self.squadrons.len());
        for (squadron, last) in &self.squadrons {
            h.u64(squadron.0);
            h.u8(last.owner.0);
            h.u8(last.tier);
            h.u64(last.base.map_or(0, |base| if crate::planted("unhashed-base") { 0 } else { base.0 }));
            h.i32(i32::from(last.tile.0));
            h.i32(i32::from(last.tile.1));
            h.u64(last.seen);
        }
        self.digest = h.finish();
    }

    pub(super) fn fingerprint(&self) -> u64 {
        self.digest
    }
}

/// Whether `building` is a town center, and any of its land explored: the
/// borders show there, whoever has seen the city itself.
fn shows_its_borders(building: &BuildingView, rules: &Rules) -> bool {
    if building.building_type != BuildingType::TownCenter {
        return false;
    }
    let Some(explored) = rules.explored else {
        return true;
    };
    let claims = rules.territory.cities();
    let Some(claim) = claims.into_iter().find(|claim| claim.id == building.id.0) else {
        return false;
    };
    let reach = claim.radius as i32;
    let (cx, cz) = (claim.x.round() as i32, claim.z.round() as i32);
    // Every other tile will do: nobody sees a single one.
    (cz - reach..=cz + reach).step_by(2).any(|z| {
        (cx - reach..=cx + reach).step_by(2).any(|x| {
            explored.at((x as f32, z as f32))
                && rules.map.on_map(x as f32, z as f32)
                && rules.territory.owner(x, z) == Some(claim.owner)
        })
    })
}

impl Turn<'_> {
    /// Whether it has explored the ground at `at`.
    pub(super) fn has_explored(&self, at: Point) -> bool {
        self.rules.explored.is_none_or(|seen| seen.at(at))
    }

    /// Whether some rival still playing has no city it knows of.
    pub(super) fn has_someone_to_find(&self) -> bool {
        self.view.capitals.keys().any(|&rival| {
            rival != self.player && !self.enemy_cities().any(|city| city.owner == rival)
        })
    }

    /// The soldiers, engines and warships of its rivals that it knows of: in
    /// sight, or seen not long ago.
    pub(super) fn known_soldiers(&self) -> impl Iterator<Item = Sighting> + '_ {
        let (me, now) = (self.player, self.now);
        let in_sight = self
            .view
            .units
            .iter()
            .filter(move |u| u.owner != me && !u.owner.is_neutral() && u.unit_type.is_military())
            .map(move |u| Sighting::of(u, now));
        in_sight.chain(self.view.remembered.iter().copied())
    }

    /// How long ago it last had `city`, a rival's, in sight, in ticks.
    /// `u64::MAX` for one it has only seen the borders of.
    pub(super) fn news_of(&self, city: &BuildingView) -> u64 {
        self.view.news.get(&city.id).copied().unwrap_or(0)
    }
}
