//! Aircraft, for the levels that use them ([`AiProfile::squadrons`]): an
//! airfield and a few squadrons, raids where they cost a rival more than
//! they cost it, and anti-air guns where a rival's bombs would hurt it most.
//!
//! What a raid is worth and what it costs are counted alike, in resources of
//! any kind and by the game's own numbers: the price of what falls on one
//! side; on the other the oil, and the squadrons that guns and fighters are
//! likely to shoot down ([`Flak`]). It guards its own by the same reckoning.
//!
//! All of that goes by what it knows (`intel.rs`).
use super::*;
use crate::data::{FlightDef, UnitDef};

type Point = (f32, f32);

/// It sets out against nothing worth less than this: a farm or a mine is up
/// again before the squadrons are back.
const LEAST_WORTH: f32 = 250.;
/// What a raid is worth is at least this many times what it costs.
const MARGIN: f32 = 1.5;
/// A raid is sent this much less far than it could go, in tiles: what it is
/// after may move on.
const REACH_TO_SPARE: f32 = 3.;

/// What guns do to a raid, as a share of all its hit points, when the first
/// squadron falls, and when the last does ([`Flak`]): measured in staged
/// raids.
const FIRST_FALLS: f32 = 0.4;
const ALL_FALL: f32 = 1.1;
/// How long a raid takes to turn about over its target, in half circles.
const TURNS_ABOUT: f32 = 1.6;
/// Bursts a squadron that comes up to meet a raid gets in.
const DOGFIGHT: f32 = 12.;

/// Guns are laid this near what they guard, in tiles.
const GUARDS_WITHIN: f32 = 6.;
/// So many together, at so many places.
const GUNS_TOGETHER: usize = 3;
const PLACES: usize = 4;
/// An airfield is worth its price where at least this much of its rivals' is
/// in reach: about what one of their cities has standing in it.
const LEAST_IN_REACH: f32 = 1_000.;
/// Builders who lay an airfield.
const FIELD_CREW: usize = 3;

/// A squadron, anyone's, at home or in the air.
#[derive(Clone, Copy, Debug)]
pub(super) struct SquadronView {
    pub id: EntityId,
    pub owner: PlayerId,
    pub at: Point,
    pub tier: u8,
    /// Where it lives.
    pub base: Option<EntityId>,
    /// In the air. On the ground nobody sees it but its owner.
    pub flying: bool,
    /// At home with nothing to do, armed and fuelled.
    pub ready: bool,
    /// Whose thing it is about to bomb, and where that is, once it is so
    /// near that they are told.
    pub comes_for: Option<(PlayerId, Point)>,
}

/// A gun that shoots at aircraft, as its owner's age has it.
#[derive(Clone, Copy, Debug)]
pub(super) struct GunView {
    pub building: EntityId,
    pub owner: PlayerId,
    pub at: Point,
    /// How far from its middle it reaches, in tiles.
    pub range: f32,
    /// What each burst does to a squadron without armour, and the ticks from
    /// one to the next.
    pub attack: u32,
    pub every: u32,
}

/// Squadrons, and guns that shoot at them. Empty in a match without them.
#[derive(Clone, Debug, Default)]
pub(super) struct Sky {
    pub squadrons: Vec<SquadronView>,
    pub guns: Vec<GunView>,
}

pub(super) type AiSquadrons<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Unit,
        &'static Squadron,
        &'static Health,
        Has<Airborne>,
    ),
>;

/// Everyone's squadrons, and the guns among the buildings of `world`.
pub(super) fn look_up(
    squadrons: &AiSquadrons,
    world: &WorldView,
    players: &BTreeMap<u8, PlayerState>,
    data: &GameData,
) -> Sky {
    let mut sky = Sky::default();
    let target = |id: EntityId| {
        if let Ok(index) = world.buildings.binary_search_by_key(&id, |b| b.id) {
            let building = &world.buildings[index];
            return Some((building.owner, (building.x, building.z)));
        }
        let index = world.units.binary_search_by_key(&id, |u| u.id).ok()?;
        let unit = &world.units[index];
        Some((unit.owner, (unit.x, unit.z)))
    };
    for (sim, owner, at, unit, squadron, health, flying) in squadrons.iter() {
        if health.is_dead() {
            continue;
        }
        let at = (at.x, at.z);
        let bombs = match squadron.mission {
            Mission::Raid { target, .. } if squadron.laden && !crate::planted("told-on-the-way-home") => target,
            _ => None,
        };
        sky.squadrons.push(SquadronView {
            id: sim.id,
            owner: owner.player_id,
            at,
            tier: unit.tier,
            base: squadron.base,
            flying,
            ready: squadron.ready() || crate::planted("always-ready"),
            comes_for: bombs
                .and_then(target)
                .filter(|(_, target)| crate::planted("told-from-afar") || apart(*target, at) <= shared::RAID_WARNING),
        });
    }
    sky.squadrons.sort_by_key(|squadron| squadron.id);
    for b in world
        .buildings
        .iter()
        .filter(|b| !b.under_construction && !b.assimilating)
    {
        let Some(def) = data.building_defs.for_type(b.building_type) else {
            continue;
        };
        if def.anti_air.is_empty() {
            continue;
        }
        let age = players.get(&b.owner.0).map(|state| &state.current_age.0);
        let guns = def
            .anti_air_for(|needed| age.is_some_and(|age| data.tech_tree.age_reached(age, needed)));
        if let Some(guns) = guns {
            sky.guns.push(GunView {
                building: b.id,
                owner: b.owner,
                at: (b.x, b.z),
                range: if crate::planted("short-guns") { guns.range / 2. } else { guns.range + b.footprint as f32 / 2. },
                attack: guns.attack,
                every: guns.cooldown_ticks.max(1),
            });
        }
    }
    sky
}

/// Its squadrons as they fly now: every one of a player's is of one tier.
#[derive(Clone, Copy)]
struct Wing<'a> {
    def: &'a UnitDef,
    flight: FlightDef,
    /// What its owner's research adds to a bomb.
    bonus: i32,
    /// What one more costs, every resource alike.
    price: f32,
}

impl Wing<'_> {
    /// What a squadron's bombs do to a building with `armor`, and to a unit.
    fn on_building(&self, armor: u32) -> u32 {
        self.def.damage_to_building(armor, self.bonus) * self.flight.bombs
    }

    fn on_unit(&self, unit: UnitType, armor: u32) -> u32 {
        self.def.damage_to_unit(unit, armor, self.bonus) * self.flight.bombs
    }

    fn reach(&self) -> f32 {
        self.flight.reach - REACH_TO_SPARE
    }
}

/// Something that shoots at its squadrons from below: a gun, or a ship that
/// has guns for it.
#[derive(Clone, Copy, Debug)]
struct Battery {
    at: Point,
    /// How far from its middle it reaches, in tiles.
    range: f32,
    /// The hit points it takes in a second.
    strikes: f32,
}

/// What the guns and fighters a raid meets do to it, in hit points: before
/// it has let its bombs go, and in all.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Flak {
    going_in: f32,
    all: f32,
}

impl Flak {
    /// Of `sent` squadrons with `hp` each, how many are shot down before
    /// they are over the target. Guns shoot at the nearest, so they fall one
    /// by one.
    fn short_of_it(&self, hp: f32) -> u32 {
        (self.going_in / hp + 0.3) as u32
    }

    /// How many of them are lost in all, on average.
    fn lost(&self, sent: u32, hp: f32) -> f32 {
        let share = self.all / (hp * sent as f32);
        sent as f32 * ((share - FIRST_FALLS) / (ALL_FALL - FIRST_FALLS)).clamp(0., 1.)
    }
}

/// Something of a rival's it might bomb.
#[derive(Clone, Copy, Debug)]
struct Mark {
    at: Point,
    /// Hit points the bombs have to take, and what one squadron's do.
    hp: u32,
    load: u32,
    /// What it costs the rival if that is done.
    worth: f32,
}

/// A raid worth sending.
#[derive(Clone, Copy, Debug)]
struct Plan {
    mark: Mark,
    squadrons: u32,
    /// What it is worth, less what it costs.
    gain: f32,
}

/// Its bases with squadrons ready to go: which, where, and how many.
type Ready = Vec<(EntityId, Point, u32)>;

fn apart(a: Point, b: Point) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

/// How much of the way from `a` to `b` lies within `radius` of `middle`, in
/// tiles.
fn within(a: Point, b: Point, middle: Point, radius: f32) -> f32 {
    let length = apart(a, b);
    if length < 0.01 {
        return 0.;
    }
    let way = ((b.0 - a.0) / length, (b.1 - a.1) / length);
    let to = (middle.0 - a.0, middle.1 - a.1);
    let along = to.0 * way.0 + to.1 * way.1;
    let aside = to.0 * to.0 + to.1 * to.1 - along * along;
    let half = radius * radius - aside;
    if half <= 0. {
        return 0.;
    }
    let half = half.sqrt();
    ((along + half).min(length) - (along - half).max(0.)).max(0.)
}

impl<'a> Turn<'a> {
    /// Whether it has anything to do with aircraft: its level does, and its
    /// age has them.
    fn looks_up(&self) -> bool {
        self.profile.squadrons > 0
            && self
                .def(BuildingType::AntiAirGun)
                .is_some_and(|def| self.age_allows(def) || crate::planted("no-age"))
    }

    fn own_squadrons(&self) -> impl Iterator<Item = &'a SquadronView> + '_ {
        let me = self.player;
        self.view
            .sky
            .squadrons
            .iter()
            .filter(move |s| s.owner == me)
    }

    /// Its squadrons, those it is training too.
    pub(super) fn count_squadrons(&self) -> u32 {
        let kind = UnitType::Squadron;
        let queued = self
            .own_buildings()
            .flat_map(|building| building.queue.iter())
            .filter(|(queued, _)| *queued == QueueKind::Unit(kind))
            .count();
        let ordered = self.trained.iter().filter(|(_, u, _)| *u == kind).count();
        (self.own_squadrons().count() + if crate::planted("queued-ones") { 0 } else { queued + ordered }) as u32
    }

    /// Whether `base` has room for one more squadron: a berth nobody has, at
    /// home or in the air.
    pub(super) fn has_a_berth(&self, base: &BuildingView, berths: u32) -> bool {
        let housed = self
            .view
            .sky
            .squadrons
            .iter()
            .filter(|s| s.base == Some(base.id))
            .count();
        (housed as u32) < berths || crate::planted("berths")
    }

    /// How squadrons of `tier` fly.
    fn flight_of(&self, tier: u8) -> Option<(&'a UnitDef, FlightDef)> {
        let units = &self.rules.data.unit_defs;
        let def = units.for_tier(UnitType::Squadron, tier)?;
        Some((def, def.flight?))
    }

    fn wing(&self) -> Option<Wing<'a>> {
        let mods = self.modifiers();
        let (def, flight) = self.flight_of(mods.tier(UnitType::Squadron))?;
        Some(Wing {
            def,
            flight,
            bonus: mods.attack_bonus(UnitType::Squadron, def.attack),
            price: def.cost.total() as f32,
        })
    }

    /// What it costs its owner if bombs bring `b` down. Nothing for a town
    /// center or a finished wonder: alone they take no city, and the other
    /// they don't touch.
    fn cost_of_losing(&self, b: &BuildingView) -> f32 {
        let town = b.building_type == BuildingType::TownCenter;
        let falls = |def: &&BuildingDef| (!town || crate::planted("bombs-cities")) && (!def.is_wonder() || crate::planted("bombs-wonders"));
        let def = self.def(b.building_type).filter(falls);
        def.map_or(0., |def| def.cost.total() as f32)
    }

    /// What those inside each building cost: they go down with it.
    fn insides(&self) -> BTreeMap<EntityId, u32> {
        let mut insides = BTreeMap::new();
        for u in &self.view.units {
            if let Some(building) = u.inside {
                let def = self.rules.data.unit_defs.for_tier(u.unit_type, u.tier);
                *insides.entry(building).or_default() += def.map_or(0, |def| def.cost.total());
            }
        }
        insides
    }

    /// Everything of its rivals' that it knows of and its squadrons could bomb
    /// for a gain, near or far.
    fn marks(&self, wing: &Wing) -> Vec<Mark> {
        let rival = |owner: PlayerId| owner != self.player && !owner.is_neutral();
        let mut marks = Vec::new();
        // A foundation is up before anyone is there.
        let up = |b: &&BuildingView| rival(b.owner) && (!b.under_construction || crate::planted("foundations"));
        for b in self.view.buildings.iter().filter(up) {
            let armor = self.def(b.building_type).map_or(0, |def| def.armor);
            marks.push(Mark {
                at: (b.x, b.z),
                hp: b.hit_points,
                load: wing.on_building(armor),
                worth: self.cost_of_losing(b),
            });
        }
        // Bombs are for engines and ships: anyone else is too hard to hit.
        let hit = |u: &&UnitView| rival(u.owner) && (crate::planted("soldiers-too") || wing.def.percent_vs(u.unit_type) >= 100);
        for u in self.view.units.iter().filter(hit) {
            let units = &self.rules.data.unit_defs;
            let Some(def) = units.for_tier(u.unit_type, u.tier) else {
                continue;
            };
            marks.push(Mark {
                at: (u.x, u.z),
                hp: u.hit_points,
                load: wing.on_unit(u.unit_type, def.armor),
                worth: def.cost.total() as f32,
            });
        }
        // Nobody can bomb a place they have never seen.
        marks.retain(|mark| mark.worth >= if crate::planted("worthless") { 0. } else if crate::planted("counts-guns") { 200. } else { LEAST_WORTH } && (self.has_explored(mark.at) || crate::planted("unexplored")));
        marks
    }

    /// Whatever shoots at squadrons like `wing` from below, as far as it
    /// knows: its rivals' guns, and those on their ships, where it last saw
    /// them.
    fn batteries(&self, wing: &Wing) -> Vec<Battery> {
        let strikes = |attack: u32, every: u32| {
            attack.saturating_sub(wing.def.armor) as f32 * 20. / every as f32
        };
        let guns = self.view.sky.guns.iter();
        let guns = guns.filter(|g| g.owner != self.player || crate::planted("own-guns")).map(|gun| Battery {
            at: gun.at,
            range: gun.range,
            strikes: strikes(gun.attack, gun.every),
        });
        let in_sight = self.view.units.iter();
        let in_sight = in_sight.map(|u| (u.owner, u.unit_type, u.tier, u.point()));
        let gone = self.view.remembered.iter().filter(|s| (s.there || crate::planted("ships-long-gone")) && !crate::planted("ships-in-sight-only"));
        let gone = gone.map(|s| (s.owner, s.unit_type, s.tier, s.point()));
        let ships = in_sight
            .chain(gone)
            .filter(|(owner, unit, ..)| (*owner != self.player || crate::planted("own-ships")) && fleet::is_ship(*unit))
            .filter_map(|(_, unit, tier, at)| {
                let guns = self.rules.data.unit_defs.for_tier(unit, if crate::planted("any-ship") { 4 } else { tier })?.flak?;
                Some(Battery {
                    at,
                    range: if crate::planted("ships-reach-nothing") { 0. } else { guns.range + 2. * shared::UNIT_RADIUS },
                    strikes: if crate::planted("ships-harmless") { 0. } else { strikes(guns.attack, guns.cooldown_ticks) },
                })
            });
        guns.chain(ships.filter(|_| !crate::planted("no-ships"))).collect()
    }

    /// What a raid from `from` on `to` flies into, with `batteries` about.
    fn flak(&self, wing: &Wing, batteries: &[Battery], from: Point, to: Point) -> Flak {
        let armor = wing.def.armor;
        let fast = wing.def.speed;
        let light = fast * wing.flight.light_percent as f32 / 100.;
        let mut flak = Flak::default();
        for battery in batteries {
            let way = if crate::planted("flak-on-the-way") && apart(battery.at, to) > battery.range { 0. } else { within(from, to, battery.at, battery.range) };
            if way <= 0. {
                continue;
            }
            let mut long = way / fast + way / light;
            if apart(battery.at, to) <= battery.range && !crate::planted("flak-over-it") {
                long += wing.flight.turn * TURNS_ABOUT / fast;
            }
            flak.going_in += battery.strikes * way / fast;
            flak.all += battery.strikes * long;
        }
        // And squadrons that live near it come up.
        for s in self.view.sky.squadrons.iter() {
            if s.owner == self.player || (!s.ready && !crate::planted("flak-tired")) || crate::planted("flak-fighters") {
                continue;
            }
            let near = apart(s.at, to) <= shared::GUARD_RADIUS;
            if let Some((def, _)) = self.flight_of(s.tier).filter(|_| near) {
                let does = def.damage_to_aircraft(armor, 0) as f32 * DOGFIGHT;
                flak.going_in += does / 2.;
                flak.all += does;
            }
        }
        flak
    }

    /// The raid on `mark` that is worth most for what it costs, out of what
    /// is `ready`. `None` if there aren't squadrons enough to do any good,
    /// or it would cost too much.
    fn plan(&self, wing: &Wing, batteries: &[Battery], mark: Mark, ready: &Ready) -> Option<Plan> {
        let near: Vec<&(EntityId, Point, u32)> = ready
            .iter()
            .filter(|(_, at, _)| apart(*at, mark.at) <= wing.reach() || crate::planted("too-far"))
            .collect();
        let have: u32 = near.iter().map(|(.., count)| count).sum();
        let from = near
            .iter()
            .min_by(|a, b| {
                apart(a.1, mark.at)
                    .total_cmp(&apart(b.1, mark.at))
                    .then(a.0.cmp(&b.0))
            })?
            .1;
        let flak = self.flak(wing, batteries, from, mark.at);
        let hp = wing.def.hp as f32;
        let short = if crate::planted("none-short") { 0 } else { flak.short_of_it(hp) };
        let loads = mark.hp.div_ceil(mark.load.max(1)).max(1);
        // Enough to bring it down with those who get there.
        let sent = loads + short;
        let cost = flak.lost(sent, hp) * wing.price + if crate::planted("free-oil") { 0. } else { (sent * wing.flight.oil) as f32 };
        ((sent <= have || crate::planted("too-few")) && mark.worth >= cost * if crate::planted("margin") { 0.5 } else { MARGIN }).then_some(Plan {
            mark,
            squadrons: sent,
            gain: mark.worth - cost,
        })
    }

    /// Its bases that can send squadrons now.
    fn ready_to_go(&self) -> Ready {
        let mut ready: Ready = Vec::new();
        for base in self
            .own_buildings()
            .filter(|b| !b.under_construction && !b.assimilating)
            .filter(|b| self.def(b.building_type).is_some_and(|d| d.squadrons > 0))
        {
            let at = (base.x, base.z);
            let home = |s: &&&SquadronView| s.base == Some(base.id) && (s.ready || crate::planted("tired"));
            let count = self.own_squadrons().filter(|s| home(&s)).count() as u32;
            if count > 0 {
                ready.push((base.id, at, count));
            }
        }
        ready
    }

    /// Send its squadrons where they do most for what it costs, one raid
    /// after another while there are any to send and oil for them.
    pub(super) fn send_raids(&mut self) {
        if self.profile.squadrons == 0 || self.own_squadrons().next().is_none() {
            return;
        }
        let Some(wing) = self.wing() else { return };
        let mut ready = self.ready_to_go();
        if ready.is_empty() {
            return;
        }
        let mut marks = self.marks(&wing);
        // What is worth most first: once a raid gains more than anything
        // after it could be worth, there is no need to look on.
        marks.sort_by(|a, b| {
            (b.worth.total_cmp(&a.worth))
                .then(a.at.0.total_cmp(&b.at.0))
                .then(a.at.1.total_cmp(&b.at.1))
        });
        let batteries = self.batteries(&wing);
        let mut burnt = 0;
        while !ready.is_empty() && !(burnt > 0 && crate::planted("one-raid")) {
            let mut best: Option<Plan> = None;
            for mark in &marks {
                if best.is_some_and(|best| best.gain >= mark.worth) {
                    break;
                }
                if let Some(plan) = self.plan(&wing, &batteries, *mark, &ready) {
                    if best.is_none_or(|best| plan.gain > best.gain) {
                        best = Some(plan);
                    }
                }
            }
            let Some(plan) = best else { break };
            burnt += plan.squadrons * wing.flight.oil;
            if burnt > self.state.resources.oil && !crate::planted("burns-oil-it-has-not") {
                return;
            }
            marks.retain(|mark| mark.at != plan.mark.at || crate::planted("same-again"));
            self.bomb(&wing, &mut ready, plan.mark.at, plan.squadrons);
        }
    }

    /// Order `squadrons` of those `ready` to bomb `place`: from the nearest
    /// base first, as the sim takes them.
    fn bomb(&mut self, wing: &Wing, ready: &mut Ready, place: Point, squadrons: u32) {
        let mut bases: Vec<&mut (EntityId, Point, u32)> = ready
            .iter_mut()
            .filter(|(_, at, _)| apart(*at, place) <= wing.reach())
            .collect();
        bases.sort_by(|a, b| {
            apart(a.1, place)
                .total_cmp(&apart(b.1, place))
                .then(a.0.cmp(&b.0))
        });
        let mut left = squadrons;
        let mut sent = Vec::new();
        for (id, _, count) in bases {
            let go = left.min(*count);
            if go > 0 {
                sent.push(*id);
                *count -= go;
                left -= go;
            }
        }
        ready.retain(|(.., count)| *count > 0);
        self.commands.push(GameCommand::Raid {
            bases: sent,
            target_x: place.0,
            target_z: place.1,
            squadrons: Some(squadrons),
        });
    }

    /// How far its squadrons could fly from a city of its own, by what its
    /// age allows it.
    fn reach_it_may_have(&self) -> f32 {
        let tree = &self.rules.data.tech_tree;
        let upgrade = tree
            .offered_at(BuildingType::Airfield, &self.state.researched_techs)
            .into_iter()
            .filter(|tech| {
                let (age, done) = (&self.state.current_age.0, &self.state.researched_techs);
                tree.can_research(&tech.id, age, done)
            })
            .find_map(|tech| {
                tech.effects.iter().find_map(|effect| match effect {
                    TechEffect::UnitUpgrade { unit, tier } if *unit == UnitType::Squadron => {
                        Some(*tier)
                    }
                    _ => None,
                })
            });
        let tier = upgrade.filter(|_| !crate::planted("same-reach")).unwrap_or_else(|| self.modifiers().tier(UnitType::Squadron));
        self.flight_of(tier).map_or(0., |(_, flight)| flight.reach)
    }

    /// What its squadrons could bomb from `from` if they flew `reach` far:
    /// all of that together, in resources.
    fn worth_in_reach(marks: &[Mark], from: Point, reach: f32) -> f32 {
        let near = marks.iter().filter(|m| apart(from, m.at) <= reach);
        near.map(|m| m.worth).sum()
    }

    /// The city for its next airfield: of those without one from which
    /// squadrons that fly `reach` far get at enough to be worth it, the one
    /// nearest to any of its rivals'.
    fn city_for_an_airfield(&self, reach: f32) -> Option<&'a BuildingView> {
        let kind = BuildingType::Airfield;
        let marks = self.marks(&self.wing()?);
        let rivals: Vec<Point> = self.enemy_cities().map(|t| (t.x, t.z)).collect();
        let fields: Vec<Option<EntityId>> = self
            .own_buildings()
            .filter(|b| b.building_type == kind)
            .map(|b| self.city_of(b.x, b.z))
            .collect();
        let away = |town: &BuildingView| {
            let far = rivals.iter().map(|r| apart(*r, (town.x, town.z)));
            far.fold(f32::INFINITY, f32::min)
        };
        self.towns()
            .filter(|town| (!town.assimilating || crate::planted("captured-city")) && (!fields.contains(&Some(town.id)) || crate::planted("two-in-one-city")))
            .filter(|town| !self.gave_up_on(kind, Some(town.id)))
            .filter(|town| Self::worth_in_reach(&marks, (town.x, town.z), reach) >= if crate::planted("worth-nothing-there") { 0. } else if crate::planted("two-wells-will-do") { 700. } else { LEAST_IN_REACH })
            .min_by(|a, b| if crate::planted("any-city") { std::cmp::Ordering::Equal } else { away(a).total_cmp(&away(b)) }.then(a.id.cmp(&b.id)))
    }

    /// Squadrons it wants: its level's to each of its airfields, but to no
    /// more than its level keeps, however many it has captured.
    fn squadrons_wanted(&self) -> u32 {
        let fields = self.fields().count() as u32;
        self.profile.squadrons * fields.min(if crate::planted("more-with-more-fields") { 99 } else { self.profile.airfields })
    }

    /// Whether it can have aircraft now: its age has them, and oil comes in.
    fn may_fly(&self) -> bool {
        self.looks_up() && (self.state.income.oil > 0 || crate::planted("dry"))
    }

    /// Its airfields that work.
    fn fields(&self) -> impl Iterator<Item = &'a BuildingView> + '_ {
        self.own_buildings()
            .filter(|b| b.building_type == BuildingType::Airfield)
            .filter(|b| !b.under_construction && !b.assimilating)
    }

    /// An airfield and squadrons for it, as soon as squadrons as it can have
    /// them now get at enough to be worth it: engines on their way to it, as
    /// often as not, or a rival nearby.
    pub(super) fn scramble(&mut self) -> Progress {
        let Some(wing) = self.wing().filter(|_| self.may_fly()) else {
            return Progress::OutOfReach;
        };
        if self.count_buildings(BuildingType::Airfield) == 0 {
            return self.lay_an_airfield(wing.reach());
        }
        if self.count_squadrons() >= self.squadrons_wanted() {
            return Progress::Underway;
        }
        let marks = self.marks(&wing);
        let busy = self
            .fields()
            .any(|b| Self::worth_in_reach(&marks, (b.x, b.z), wing.reach()) >= LEAST_IN_REACH);
        if busy || crate::planted("squadrons-anyway") {
            self.train_a_squadron()
        } else {
            Progress::OutOfReach
        }
    }

    /// The rest of its aircraft, behind most of its army: an airfield from
    /// which the best its age allows get at something, squadrons, the
    /// research that makes better ones of them, and once it has its whole
    /// army and its last age another airfield, where its level keeps two.
    pub(super) fn raise_an_air_arm(&mut self) -> Progress {
        if !self.may_fly() {
            return Progress::OutOfReach;
        }
        let fields = self.count_buildings(BuildingType::Airfield);
        let reach = self.reach_it_may_have() - REACH_TO_SPARE;
        if fields == 0 {
            return self.lay_an_airfield(reach);
        }
        if self.count_squadrons() < self.squadrons_wanted() && !crate::planted("better-first") {
            let trained = self.train_a_squadron();
            if trained != Progress::OutOfReach {
                return trained;
            }
        }
        let better = self.better_squadrons();
        if matches!(better, Progress::Ordered | Progress::Saving) && !crate::planted("no-better") {
            return better;
        }
        if fields < self.profile.airfields
            && (self.next_age().is_none() || crate::planted("second-soon"))
            && (self.army_size() >= self.army_wanted() || crate::planted("second-before-the-army"))
        {
            return self.lay_an_airfield(reach);
        }
        Progress::Underway
    }

    /// Lay an airfield from which squadrons that fly `reach` far get at enough
    /// to be worth it, or save up for one.
    fn lay_an_airfield(&mut self, reach: f32) -> Progress {
        let kind = BuildingType::Airfield;
        let growing = self
            .own_buildings()
            .any(|b| b.building_type == kind && b.under_construction);
        if growing {
            return Progress::Underway;
        }
        let Some(def) = self.def(kind) else {
            return Progress::OutOfReach;
        };
        let Some(town) = self.city_for_an_airfield(reach) else {
            return Progress::OutOfReach;
        };
        if !self.fits(&def.cost) || !self.can_come_by(&def.cost) {
            return Progress::OutOfReach;
        }
        if self.def_requires(def) {
            let lacking = self.lacking(def, &self.holdings());
            if !lacking.is_empty() {
                return self.meet_requirements(&lacking);
            }
        }
        if !self.budget.can_afford(&def.cost) {
            return self.save_for(def.cost);
        }
        let site = self
            .find_site_in(def, Some(town))
            .or_else(|| if crate::planted("no-squeeze") { None } else { self.find_any_site(def, Some(town), &site_offsets(), |_| true) });
        let Some(site) = site else {
            self.give_up_on(kind, Some(town.id), LOOK_AGAIN);
            return Progress::OutOfReach;
        };
        let builders: Vec<EntityId> = (0..FIELD_CREW).map_while(|_| self.take_builder()).collect();
        if builders.is_empty() {
            return Progress::OutOfReach;
        }
        self.lay_at(def, builders, site);
        Progress::Ordered
    }

    /// Order one more squadron, or save up for it once an airfield has a
    /// berth and nothing else to do. Out of reach without room for its crews.
    fn train_a_squadron(&mut self) -> Progress {
        let kind = UnitType::Squadron;
        if self.train(kind, u32::MAX) {
            return Progress::Ordered;
        }
        let waits = self.fields().any(|b| {
            let berths = self.def(b.building_type).map_or(0, |def| def.squadrons);
            b.queue.is_empty() && self.has_a_berth(b, berths)
        });
        if !waits {
            return Progress::Underway;
        }
        match self.price_of(kind) {
            Some(price) if !self.budget.can_afford(&price) => self.save_for(price),
            _ if crate::planted("waits-for-room") => Progress::Underway,
            _ => Progress::OutOfReach,
        }
    }

    /// Research that makes better aircraft of its squadrons, once its age has
    /// it.
    fn better_squadrons(&mut self) -> Progress {
        let place = BuildingType::Airfield;
        let tree = &self.rules.data.tech_tree;
        let (age, done) = (&self.state.current_age.0, &self.state.researched_techs);
        let better = tree
            .offered_at(place, done)
            .into_iter()
            .find(|tech| tree.can_research(&tech.id, age, done));
        let Some(tech) = better else {
            return Progress::OutOfReach;
        };
        let discount = self.modifiers().research_discount();
        let Some((price, _)) = tree.research_price(&tech.id, discount) else {
            return Progress::OutOfReach;
        };
        if !self.fits(&price) || !self.can_come_by(&price) {
            return Progress::OutOfReach;
        }
        if !self.budget.can_afford(&price) {
            return self.save_for(price);
        }
        if self.research_at(place, &tech.id) {
            Progress::Ordered
        } else {
            Progress::Underway
        }
    }

    /// Where its rivals' aircraft fly from, and how far: their airfields, and
    /// the place where it saw a squadron whose airfield it hasn't found.
    fn rival_bases(&self) -> Vec<(Point, f32)> {
        let rival = |owner: PlayerId| (owner != self.player || crate::planted("own-bases")) && !owner.is_neutral();
        let fields = self.view.buildings.iter().filter(|b| {
            rival(b.owner)
                && (!b.under_construction || crate::planted("unfinished-bases"))
                && self.def(b.building_type).is_some_and(|d| d.squadrons > 0)
        });
        let mut bases: BTreeMap<EntityId, (Point, u8)> =
            fields.map(|b| (b.id, ((b.x, b.z), 1))).collect();
        for s in self.view.sky.squadrons.iter().filter(|s| rival(s.owner)) {
            if let Some(base) = s.base.filter(|base| !crate::planted("only-found-bases") || bases.contains_key(base)) {
                let (_, tier) = bases.entry(base).or_insert((s.at, 1));
                *tier = if crate::planted("bases-of-the-first-tier") { 1 } else { s.tier.max(*tier) };
            }
        }
        let far = |(at, tier)| Some((at, self.flight_of(tier)?.1.reach));
        bases.into_values().filter_map(far).collect()
    }

    /// Anti-air guns against rivals whose squadrons reach its land: a few
    /// together at each of the places where bombs would cost it most.
    pub(super) fn guard_the_sky(&mut self) -> Progress {
        let kind = BuildingType::AntiAirGun;
        if !self.looks_up() || self.gave_up_on(kind, None) {
            return Progress::OutOfReach;
        }
        let Some(def) = self.def(kind) else {
            return Progress::OutOfReach;
        };
        let posts = self.next_posts(def);
        if posts.is_empty() {
            return Progress::OutOfReach;
        }
        if self
            .own_buildings()
            .any(|b| b.building_type == kind && b.under_construction && !crate::planted("all-guns-at-once"))
        {
            return Progress::Underway;
        }
        if !self.budget.can_afford(&def.cost) {
            return self.save_for(def.cost);
        }
        let mut posts = posts.into_iter();
        let Some(site) = posts.find_map(|at| self.gun_site(def, at).or(crate::planted("first-post-only").then_some((0, 0)))) else {
            self.give_up_on(kind, None, LOOK_AGAIN);
            return Progress::OutOfReach;
        };
        let Some(builder) = self.take_builder() else {
            return Progress::OutOfReach;
        };
        self.lay_at(def, vec![builder], site);
        Progress::Ordered
    }

    /// What its next gun is to stand by, the best first: where it takes the
    /// fewest more to guard what is worth most, of all that its rivals'
    /// squadrons reach. Nothing once it has all it wants.
    fn next_posts(&self, def: &BuildingDef) -> Vec<Point> {
        let bases = self.rival_bases();
        let reached = |at: Point| {
            let mut bases = bases.iter();
            bases.any(|(from, reach)| apart(*from, at) <= *reach)
        };
        let kind = def.building_type;
        let guns: Vec<Point> = self
            .own_buildings()
            .filter(|b| b.building_type == kind)
            .map(|b| (b.x, b.z))
            .collect();
        if guns.len() >= if crate::planted("everywhere") { 99 } else { PLACES * GUNS_TOGETHER } {
            return Vec::new();
        }
        let insides = self.insides();
        let mut posts: Vec<(f32, Point)> = self
            .own_buildings()
            // A castle stands more bombs than anyone sends.
            .filter(|b| (!b.assimilating || crate::planted("guards-captured")) && (b.building_type != BuildingType::Castle || crate::planted("guns-by-castles")) && !(b.under_construction && crate::planted("no-foundations")))
            .filter_map(|b| {
                // One that is going up will be worth it by then.
                let (at, cost) = ((b.x, b.z), self.cost_of_losing(b));
                let near = guns.iter().filter(|gun| apart(**gun, at) <= GUARDS_WITHIN);
                let missing = if crate::planted("lone-guns") { 1 } else { GUNS_TOGETHER }.saturating_sub(near.count());
                let guard = (cost >= LEAST_WORTH || crate::planted("guards-farms")) && missing > 0 && (reached(at) || crate::planted("guns-anyway"));
                let cost = cost + if crate::planted("nobody-inside") { 0. } else { insides.get(&b.id).copied().unwrap_or(0) as f32 };
                guard.then_some((cost / if crate::planted("whatever-it-takes") { 1. } else { missing as f32 }, at))
            })
            .collect();
        posts.sort_by(|a, b| {
            (b.0.total_cmp(&a.0))
                .then(a.1 .0.total_cmp(&b.1 .0))
                .then(a.1 .1.total_cmp(&b.1 .1))
        });
        posts.into_iter().map(|(_, at)| at).collect()
    }

    /// The clear spot nearest `post` for a gun, close enough to guard it, and
    /// not in the way of a well on a free seep. With a free tile all round it
    /// if there is such a spot, or else wherever it fits.
    fn gun_site(&self, def: &BuildingDef, post: Point) -> Option<(i32, i32)> {
        let occupants = self.occupants(|x, z| apart((x, z), post) <= 2. * GUARDS_WITHIN);
        let reach = GUARDS_WITHIN as i32;
        let (cx, cz) = (post.0.round() as i32, post.1.round() as i32);
        let mut spots: Vec<(i32, i32, i32)> = Vec::new();
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (x, z) = (cx + dx, cz + dz);
                if crate::planted("far-spots") || apart((x as f32, z as f32), post) <= GUARDS_WITHIN {
                    spots.push((dx * dx + dz * dz, x, z));
                }
            }
        }
        spots.sort_unstable();
        let clear = |(x, z): (i32, i32), gap: f32| {
            let (px, pz) = (x as f32, z as f32);
            let crowded = occupants.iter().any(|o| match o.kind {
                OccupantKind::Building(_) => {
                    let reach = (def.footprint + o.size) as f32 / 2. + gap;
                    (o.x - px).abs() < reach && (o.z - pz).abs() < reach
                }
                OccupantKind::Resource(ResourceType::Oil) => {
                    !crate::planted("on-the-seep") && !o.claimed && apart((o.x, o.z), (px, pz)) < NODE_MARGIN
                }
                OccupantKind::Resource(_) | OccupantKind::Rare => false,
            });
            (!crowded || crate::planted("crowded"))
                && check_site(
                    self.rules.map,
                    self.rules.territory,
                    self.player,
                    def,
                    tile_grid_step(x),
                    tile_grid_step(z),
                    &occupants,
                )
                .is_ok()
        };
        [BUILDING_GAP, 0.].into_iter().take(if crate::planted("never-tight") { 1 } else { 2 }).find_map(|gap| {
            let mut spots = spots.iter().map(|&(_, x, z)| (x, z));
            spots.find(|spot| clear(*spot, gap))
        })
    }
}
