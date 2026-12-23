//! Aircraft, for the levels that use them ([`AiProfile::squadrons`]): an
//! airfield and a few squadrons, raids where they cost a rival more than
//! they cost it, and anti-air guns where a rival's bombs would hurt it most.
//!
//! What a raid is worth and what it costs are counted alike, in resources of
//! any kind and by the game's own numbers: what falls, whoever is inside and
//! what they bring in on one side; on the other the oil, and the squadrons
//! that guns, riflemen and fighters are likely to shoot down ([`Flak`]). It
//! guards its own by the same reckoning.
//!
//! All of that goes by what it knows (`intel.rs`). With nothing worth bombs
//! that it knows of, a squadron flies over a city nobody has looked at for a
//! while.
use super::*;
use crate::data::{FlightDef, UnitDef};

type Point = (f32, f32);

/// It sets out against nothing worth less than this: a farm or a mine is up
/// again before the squadrons are back.
const LEAST_WORTH: f32 = 250.;
/// What a raid is worth is at least this many times what it costs.
const MARGIN: f32 = 1.5;
/// Siege engines this near one of its cities, in tiles, are on their way to
/// it, and count twice.
const MARCHING_ON_US: f32 = 45.;
/// What a rival's city is worth to the army about to take it: a raid on its
/// town center is worth the share of its hit points the bombs take. Whatever
/// else shoots at that army there counts twice.
const CITY_WORTH: f32 = 3_000.;
/// So many of its soldiers this near a rival's town center, in tiles, are
/// attacking it.
const ATTACKERS: usize = 3;
const AT_THE_CITY: f32 = 14.;
/// What stands this near a city under attack, in tiles, helps to hold it.
const HELPS_WITHIN: f32 = 20.;
/// A raid is sent this much less far than it could go, in tiles: what it is
/// after may move on.
const REACH_TO_SPARE: f32 = 3.;
/// Much of a foundation may go up while a raid is on its way, in percent of
/// all its hit points.
const GOES_UP: u32 = 8;

/// What guns do to a raid, as a share of all its hit points, when the first
/// squadron falls, and when the last does ([`Flak`]): measured in staged
/// raids.
const FIRST_FALLS: f32 = 0.4;
const ALL_FALL: f32 = 1.1;
/// How long a raid takes to turn about over its target, in half circles.
const TURNS_ABOUT: f32 = 1.6;
/// Bursts a squadron that comes up to meet a raid gets in.
const DOGFIGHT: f32 = 12.;

/// Guns are laid this near what they guard, in tiles, and those a little
/// farther off still reach most of the way round it.
const GUARDS_WITHIN: f32 = 6.;
const GUARDS_AS_WELL: f32 = 1.5;
/// Most guns together at one place, and most such places.
const BATTERY: usize = 4;
const BATTERIES: usize = 4;
/// An airfield is worth its price where at least this much of its rivals' is
/// in reach: about what one of their cities has standing in it.
const LEAST_IN_REACH: f32 = 1_000.;
/// What is in reach of two sites is as good as the same up to this much.
const AS_GOOD: f32 = 500.;
/// How much nearer to its rivals than the middle of a city an airfield there
/// may stand, in tiles.
const FORWARD: f32 = 14.;
/// Builders who lay an airfield.
const FIELD_CREW: usize = 3;
/// Losing this share of a squadron on average is too much to pay for a look
/// at a city.
const DEAR_LOOK: f32 = 0.5;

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
    /// Raids on the opponent that it has come through, for a rival's as an
    /// opponent knows of it.
    pub raids: u32,
}

/// An airfield of a rival's, and the squadrons that live there. One that has
/// none yet counts for two: they won't be long.
#[derive(Clone, Copy, Debug)]
struct RivalBase {
    at: Point,
    squadrons: u32,
    tier: u8,
    /// Raids on it that the most seasoned of them has come through.
    raids: u32,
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
            Mission::Raid { target, .. } if squadron.laden => target,
            _ => None,
        };
        sky.squadrons.push(SquadronView {
            id: sim.id,
            owner: owner.player_id,
            at,
            tier: unit.tier,
            base: squadron.base,
            flying,
            ready: squadron.ready(),
            comes_for: bombs
                .and_then(target)
                .filter(|(_, target)| apart(*target, at) <= shared::RAID_WARNING),
            raids: 0,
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
                range: guns.range + b.footprint as f32 / 2.,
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
    /// What part of the work is worth as large a part of that: it is under
    /// attack on the ground as well, so nobody mends it.
    piecemeal: bool,
    /// Its army needs it done now: it holds up the assault on a city, or is
    /// on its way to one of its own.
    pressing: bool,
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

/// How many are inside a building or work there, and what those inside cost.
type Crews = BTreeMap<EntityId, (u32, u32)>;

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
                .is_some_and(|def| self.age_allows(def))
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
        (self.own_squadrons().count() + queued + ordered) as u32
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
        (housed as u32) < berths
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

    /// Who is inside each building or works there.
    fn crews(&self) -> Crews {
        let mut crews = Crews::new();
        for u in &self.view.units {
            let works = match u.task {
                Some(Task::Work { building, .. }) => Some(building),
                _ => None,
            };
            let Some(building) = u.inside.or(works) else {
                continue;
            };
            let (hands, price) = crews.entry(building).or_default();
            *hands += 1;
            if u.inside.is_some() {
                let def = self.rules.data.unit_defs.for_tier(u.unit_type, u.tier);
                *price += def.map_or(0, |def| def.cost.total());
            }
        }
        crews
    }

    /// What losing building `b` costs its owner: its price, whoever dies
    /// inside it, and a minute of what those who work there bring in.
    fn cost_of_losing(&self, b: &BuildingView, crews: &Crews) -> f32 {
        let Some(def) = self.def(b.building_type) else {
            return 0.;
        };
        let (hands, inside) = crews.get(&b.id).copied().unwrap_or_default();
        let mut cost = def.cost.total();
        // A garrison comes out alive.
        if def.garrison.is_none() {
            cost += inside;
        }
        cost += def.work.map_or(0, |work| work.per_minute * hands);
        cost as f32
    }

    /// Rivals' town centers its soldiers are attacking.
    fn under_attack(&self) -> Vec<&'a BuildingView> {
        let army: Vec<Point> = self
            .soldiers()
            .filter(|u| u.inside.is_none() && u.engaged)
            .map(|u| (u.x, u.z))
            .collect();
        if army.len() < ATTACKERS {
            return Vec::new();
        }
        self.enemy_cities()
            .filter(|town| {
                let there = |at: &&Point| apart(**at, (town.x, town.z)) <= AT_THE_CITY;
                army.iter().filter(there).count() >= ATTACKERS
            })
            .collect()
    }

    /// Everything of its rivals' that it knows of and its squadrons could bomb
    /// for a gain, near or far.
    fn marks(&self, wing: &Wing) -> Vec<Mark> {
        let rival = |owner: PlayerId| owner != self.player && !owner.is_neutral();
        let besieged = self.under_attack();
        let crews = self.crews();
        let mut marks = Vec::new();
        for b in self.view.buildings.iter().filter(|b| rival(b.owner)) {
            let Some(def) = self.def(b.building_type) else {
                continue;
            };
            let at = (b.x, b.z);
            let load = wing.on_building(def.armor);
            let town = b.building_type == BuildingType::TownCenter && !b.under_construction;
            let helps = besieged
                .iter()
                .any(|t| t.owner == b.owner && apart(at, (t.x, t.z)) <= HELPS_WITHIN);
            let mut mark = Mark {
                at,
                hp: b.hit_points,
                load,
                worth: 0.,
                piecemeal: false,
                pressing: false,
            };
            if town {
                // Only for the army that is taking it: bombs don't.
                if besieged.iter().all(|t| t.id != b.id) {
                    continue;
                }
                let floor = shared::city_floor(b.most_hit_points);
                mark.hp = b.hit_points.saturating_sub(floor);
                let share = mark.hp as f32 / b.most_hit_points.max(1) as f32;
                (mark.worth, mark.piecemeal) = (CITY_WORTH * share, true);
                mark.pressing = true;
            } else if def.is_wonder() {
                if !b.under_construction {
                    continue;
                }
                mark.hp += b.most_hit_points * GOES_UP / 100;
                mark.worth = def.cost.total() as f32;
            } else if b.under_construction {
                // Up before anyone is there.
                continue;
            } else {
                mark.worth = self.cost_of_losing(b, &crews);
                if helps && def.attack.is_some() {
                    (mark.worth, mark.piecemeal) = (mark.worth * 2., true);
                    mark.pressing = true;
                }
            }
            marks.push(mark);
        }
        let cities: Vec<Point> = self.towns().map(|t| (t.x, t.z)).collect();
        let units = &self.rules.data.unit_defs;
        for u in self.view.units.iter().filter(|u| rival(u.owner)) {
            if u.inside.is_some() || wing.def.percent_vs(u.unit_type) < 100 {
                continue;
            }
            let Some(def) = units.for_tier(u.unit_type, u.tier) else {
                continue;
            };
            let at = (u.x, u.z);
            let marching = ENGINES.contains(&u.unit_type)
                && cities.iter().any(|c| apart(at, *c) <= MARCHING_ON_US);
            let twice = if marching { 2. } else { 1. };
            marks.push(Mark {
                at,
                hp: u.hit_points,
                load: wing.on_unit(u.unit_type, def.armor),
                worth: def.cost.total() as f32 * twice,
                piecemeal: false,
                pressing: marching,
            });
        }
        // Engines and ships that stood somewhere when it last saw them may
        // still be there, as good as its own by now: the longer ago, the less
        // it counts on that.
        let modifiers = self.modifiers();
        for s in self.view.remembered.iter().filter(|s| s.there && s.halted) {
            if wing.def.percent_vs(s.unit_type) < 100 {
                continue;
            }
            let Some(def) = units.for_tier(s.unit_type, modifiers.tier(s.unit_type)) else {
                continue;
            };
            marks.push(Mark {
                at: s.point(),
                hp: def.hp,
                load: wing.on_unit(s.unit_type, def.armor),
                worth: def.cost.total() as f32 * s.freshness(self.now),
                piecemeal: false,
                pressing: false,
            });
        }
        // Nobody can bomb a place they have never seen.
        marks.retain(|mark| mark.worth >= LEAST_WORTH && self.has_explored(mark.at));
        marks
    }

    /// What a raid from `from` on `to` flies into.
    fn flak(&self, wing: &Wing, from: Point, to: Point, gunners: &[(Point, f32, f32)]) -> Flak {
        let armor = wing.def.armor;
        let fast = wing.def.speed;
        let light = fast * wing.flight.light_percent as f32 / 100.;
        let mut flak = Flak::default();
        for gun in self.view.sky.guns.iter().filter(|g| g.owner != self.player) {
            let way = within(from, to, gun.at, gun.range);
            if way <= 0. {
                continue;
            }
            let a_second = gun.attack.saturating_sub(armor) as f32 * 20. / gun.every as f32;
            let mut long = way / fast + way / light;
            if apart(gun.at, to) <= gun.range {
                long += wing.flight.turn * TURNS_ABOUT / fast;
            }
            flak.going_in += a_second * way / fast;
            flak.all += a_second * long;
        }
        // Soldiers get a shot in each, over the target.
        for (_, _, blow) in gunners
            .iter()
            .filter(|(at, reach, _)| apart(*at, to) <= *reach + 1.)
        {
            flak.going_in += blow / 2.;
            flak.all += blow;
        }
        // And squadrons that live near it come up.
        for s in self.view.sky.squadrons.iter() {
            if s.owner == self.player || !s.ready {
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

    /// Rivals' soldiers on the ground who can hit a squadron, and aren't busy
    /// with anyone: where, how far they reach, and what a shot does.
    fn gunners(&self, wing: &Wing) -> Vec<(Point, f32, f32)> {
        self.view
            .units
            .iter()
            .filter(|u| u.owner != self.player && u.inside.is_none() && !u.in_range)
            .filter_map(|u| {
                let def = self.rules.data.unit_defs.for_tier(u.unit_type, u.tier)?;
                (def.vs_air > 0).then(|| {
                    let blow = def.damage_to_aircraft(wing.def.armor, 0) as f32;
                    ((u.x, u.z), def.attack_range, blow)
                })
            })
            .collect()
    }

    /// The raid on `mark` that is worth most for what it costs, out of what
    /// is `ready`. `None` if there aren't squadrons enough to do any good,
    /// or it would cost too much.
    fn plan(
        &self,
        wing: &Wing,
        mark: Mark,
        ready: &Ready,
        gunners: &[(Point, f32, f32)],
    ) -> Option<Plan> {
        let near: Vec<&(EntityId, Point, u32)> = ready
            .iter()
            .filter(|(_, at, _)| apart(*at, mark.at) <= wing.reach())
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
        let flak = self.flak(wing, from, mark.at, gunners);
        let hp = wing.def.hp as f32;
        let short = flak.short_of_it(hp);
        let loads = mark.hp.div_ceil(mark.load.max(1)).max(1);
        // Enough to bring it down with those who get there. What is being
        // taken anyway is worth any help.
        let sent = if mark.piecemeal {
            (loads + short).min(have)
        } else {
            loads + short
        };
        if sent > have || sent <= short {
            return None;
        }
        let share = (sent - short) as f32 / loads as f32;
        let worth = mark.worth * share.min(1.);
        let cost = flak.lost(sent, hp) * wing.price + (sent * wing.flight.oil) as f32;
        (worth >= cost * MARGIN).then_some(Plan {
            mark,
            squadrons: sent,
            gain: worth - cost,
        })
    }

    /// Whether it can burn `oil` without waiting for its next age because of
    /// it: it has that beside the price, or has it back before it has the
    /// rest of the price.
    fn has_oil_to_burn(&self, oil: u32) -> bool {
        let stock = self.state.resources;
        if stock.oil < oil {
            return false;
        }
        let Some(next) = self.next_age() else {
            return true;
        };
        let tree = &self.rules.data.tech_tree;
        let discount = self.modifiers().research_discount();
        let Some((price, _)) = tree.research_price(&next.id, discount) else {
            return true;
        };
        let missing = (price.oil + oil).saturating_sub(stock.oil);
        if missing == 0 || self.advancing_into(next) {
            return true;
        }
        let income = self.state.income;
        ResourceType::ALL
            .into_iter()
            .filter(|r| *r != ResourceType::Oil)
            .any(|r| {
                let short = price.get(r).saturating_sub(stock.get(r));
                u64::from(short) * u64::from(income.oil)
                    > u64::from(missing) * u64::from(income.get(r))
            })
    }

    /// Its bases that can send squadrons now. Those with a raid on its way to
    /// something they guard keep theirs at home: they go up to meet it.
    fn ready_to_go(&self) -> Ready {
        let mut ready: Ready = Vec::new();
        for base in self
            .own_buildings()
            .filter(|b| !b.under_construction && !b.assimilating)
            .filter(|b| self.def(b.building_type).is_some_and(|d| d.squadrons > 0))
        {
            let at = (base.x, base.z);
            let home = |s: &&&SquadronView| s.base == Some(base.id) && s.ready;
            let count = self.own_squadrons().filter(|s| home(&s)).count() as u32;
            let raided = self.view.sky.squadrons.iter().any(|s| {
                s.comes_for.is_some_and(|(owner, target)| {
                    owner == self.player && apart(target, at) <= shared::GUARD_RADIUS
                })
            });
            if count > 0 && !raided {
                ready.push((base.id, at, count));
            }
        }
        ready
    }

    /// Send its squadrons where they do most for what it costs, one raid
    /// after another while there are any to send. While its army closes in on
    /// a city in their reach they stay for that. Otherwise, with nothing left
    /// worth bombs that it knows of, one has a look at a city.
    pub(super) fn send_raids(&mut self, campaign: &Campaign) {
        if self.profile.squadrons == 0 || self.own_squadrons().next().is_none() {
            return;
        }
        let Some(wing) = self.wing() else { return };
        let mut ready = self.ready_to_go();
        if ready.is_empty() {
            return;
        }
        let gunners = self.gunners(&wing);
        let mut marks = self.marks(&wing);
        let assaulted = campaign.assaults().and_then(|city| {
            let mut cities = self.enemy_cities();
            cities.find(|t| t.id == city).map(|t| (t.x, t.z))
        });
        let theirs = |at: Point| assaulted.is_some_and(|city| apart(at, city) <= wing.reach());
        let wait = ready.iter().any(|(_, at, _)| theirs(*at));
        if wait {
            marks.retain(|mark| mark.pressing);
        }
        // What is worth most first: once a raid gains more than anything
        // after it could be worth, there is no need to look on.
        marks.sort_by(|a, b| {
            (b.worth.total_cmp(&a.worth))
                .then(a.at.0.total_cmp(&b.at.0))
                .then(a.at.1.total_cmp(&b.at.1))
        });
        let mut burnt = 0;
        while !ready.is_empty() {
            let mut best: Option<Plan> = None;
            for mark in &marks {
                if best.is_some_and(|best| best.gain >= mark.worth) {
                    break;
                }
                if let Some(plan) = self.plan(&wing, *mark, &ready, &gunners) {
                    if best.is_none_or(|best| plan.gain > best.gain) {
                        best = Some(plan);
                    }
                }
            }
            let Some(plan) = best else { break };
            burnt += plan.squadrons * wing.flight.oil;
            if !self.has_oil_to_burn(burnt) {
                return;
            }
            marks.retain(|mark| mark.at != plan.mark.at);
            self.raid(&wing, &mut ready, plan.mark.at, plan.squadrons);
        }
        if !wait && self.has_oil_to_burn(burnt + wing.flight.oil) {
            self.look_at_a_city(&wing, &mut ready, &gunners);
        }
    }

    /// Order `squadrons` of those `ready` to bomb `place`: from the nearest
    /// base first, as the sim takes them.
    fn raid(&mut self, wing: &Wing, ready: &mut Ready, place: Point, squadrons: u32) {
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

    /// Send a squadron over the nearest of its rivals' cities that nobody has
    /// looked at for a while, unless the guns on the way would likely cost it
    /// that. It goes as a raid of one: a base told to cover a place sends
    /// everyone it has.
    fn look_at_a_city(&mut self, wing: &Wing, ready: &mut Ready, gunners: &[(Point, f32, f32)]) {
        let mut best: Option<(f32, EntityId, Point)> = None;
        for city in self.enemy_cities().filter(|city| self.wants_a_look(city)) {
            let Some(place) = self.explored_part_of(city) else {
                continue;
            };
            for (_, from, _) in ready.iter() {
                let far = apart(*from, place);
                let nearer = best.is_none_or(|(least, ..)| far < least);
                if !nearer || far > wing.reach() {
                    continue;
                }
                let flak = self.flak(wing, *from, place, gunners);
                if flak.lost(1, wing.def.hp as f32) < DEAR_LOOK {
                    best = Some((far, city.id, place));
                }
            }
        }
        if let Some((_, city, place)) = best {
            self.has_sent_to(city);
            self.raid(wing, ready, place, 1);
        }
    }

    /// The place nearest the middle of `city` that it has explored: nobody
    /// can be sent to bomb any other.
    fn explored_part_of(&self, city: &BuildingView) -> Option<Point> {
        let steps = || -SITE_REACH..=SITE_REACH;
        let places = steps().flat_map(|dz| steps().map(move |dx| (dx, dz)));
        places
            .map(|(dx, dz)| {
                let at = (city.x + dx as f32, city.z + dz as f32);
                (dx * dx + dz * dz, at)
            })
            .filter(|&(_, at)| self.rules.map.on_map(at.0, at.1) && self.has_explored(at))
            .min_by_key(|(far, _)| *far)
            .map(|(_, at)| at)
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
        let tier = upgrade.unwrap_or_else(|| self.modifiers().tier(UnitType::Squadron));
        self.flight_of(tier).map_or(0., |(_, flight)| flight.reach)
    }

    /// What its squadrons could bomb from `from` if they flew `reach` far:
    /// all of that together, in resources.
    fn worth_in_reach(marks: &[Mark], from: Point, reach: f32) -> f32 {
        let near = marks.iter().filter(|m| apart(from, m.at) <= reach);
        near.map(|m| m.worth).sum()
    }

    /// Where it lays its next airfield: the city without one from which
    /// squadrons that fly `reach` far get at most of what its rivals have, and
    /// among several the one nearest to any of theirs. With all they could
    /// bomb. `None` while no city has enough in reach to be worth it.
    fn city_for_an_airfield(&self, reach: f32) -> Option<(&'a BuildingView, Vec<Mark>)> {
        let kind = BuildingType::Airfield;
        let marks = self.marks(&self.wing()?);
        let rivals: Vec<Point> = self.enemy_cities().map(|t| (t.x, t.z)).collect();
        let fields: Vec<Option<EntityId>> = self
            .own_buildings()
            .filter(|b| b.building_type == kind)
            .map(|b| self.city_of(b.x, b.z))
            .collect();
        let town = self
            .towns()
            .filter(|town| !town.assimilating && !fields.contains(&Some(town.id)))
            .filter(|town| !self.gave_up_on(kind, Some(town.id)))
            .filter_map(|town| {
                let at = (town.x, town.z);
                let worth = Self::worth_in_reach(&marks, at, reach + FORWARD);
                let nearest = rivals
                    .iter()
                    .map(|r| apart(*r, at))
                    .fold(f32::INFINITY, f32::min);
                (worth >= LEAST_IN_REACH).then_some(((worth / AS_GOOD) as u32, nearest, town))
            })
            .min_by(|a, b| {
                (b.0.cmp(&a.0))
                    .then(a.1.total_cmp(&b.1))
                    .then(a.2.id.cmp(&b.2.id))
            })
            .map(|(.., town)| town)?;
        Some((town, marks))
    }

    /// The site for an airfield in `town`: of the clear ones, one with as
    /// much as any in reach, the nearest such to the middle of the city.
    /// None if there is no room, or too little in reach from where there is.
    fn field_site(
        &self,
        def: &BuildingDef,
        town: &BuildingView,
        marks: &[Mark],
        reach: f32,
    ) -> Option<(i32, i32)> {
        // Most are in reach from anywhere in the city, or from nowhere.
        let across = SITE_REACH as f32 * std::f32::consts::SQRT_2 + 1.;
        let far = |mark: &Mark| apart((town.x, town.z), mark.at);
        let near = marks.iter().filter(|m| far(m) <= reach - across);
        let always: f32 = near.map(|mark| mark.worth).sum();
        let mut some = marks.to_vec();
        some.retain(|mark| far(mark) > reach - across && far(mark) <= reach + across);
        let mut offsets: Vec<(u32, (i32, i32))> = site_offsets()
            .into_iter()
            .filter_map(|(dx, dz)| {
                let at = (town.x + dx as f32, town.z + dz as f32);
                let worth = always + Self::worth_in_reach(&some, at, reach);
                (worth >= LEAST_IN_REACH).then_some(((worth / AS_GOOD) as u32, (dx, dz)))
            })
            .collect();
        // The nearest first among those as good: the sort keeps their order.
        offsets.sort_by_key(|(worth, _)| std::cmp::Reverse(*worth));
        let offsets: Vec<(i32, i32)> = offsets.into_iter().map(|(_, offset)| offset).collect();
        // On its tidy grid, or else anywhere it fits.
        self.find_site_among(def, Some(town), &offsets, |_| true)
            .or_else(|| self.search_sites(def, Some(town), &offsets, |_| true, true, false))
    }

    /// Squadrons it wants: its level's to each of its airfields, but to no
    /// more than its level keeps, however many it has captured.
    fn squadrons_wanted(&self) -> u32 {
        let fields = self.fields().count() as u32;
        self.profile.squadrons * fields.min(self.profile.airfields)
    }

    /// Whether it can have aircraft now, and nothing for them is going up.
    fn may_fly(&self) -> bool {
        self.looks_up() && self.state.income.oil > 0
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
        if busy {
            self.train_a_squadron()
        } else {
            Progress::OutOfReach
        }
    }

    /// The rest of its aircraft, behind most of its army: an airfield from
    /// which the best its age allows get at something, if need be in a city
    /// founded for it, squadrons, the research that makes better ones of
    /// them, and once it has its whole army and its last age another
    /// airfield, where its level keeps two.
    pub(super) fn raise_an_air_arm(&mut self) -> Progress {
        if !self.may_fly() {
            return Progress::OutOfReach;
        }
        let fields = self.count_buildings(BuildingType::Airfield);
        let reach = self.reach_it_may_have() - REACH_TO_SPARE;
        if fields == 0 {
            return match self.lay_an_airfield(reach) {
                Progress::OutOfReach => self.settle_nearer(reach),
                progress => progress,
            };
        }
        if self.count_squadrons() < self.squadrons_wanted() {
            let trained = self.train_a_squadron();
            if trained != Progress::OutOfReach {
                return trained;
            }
        }
        let better = self.better_squadrons();
        if matches!(better, Progress::Ordered | Progress::Saving) {
            return better;
        }
        if fields < self.profile.airfields
            && self.next_age().is_none()
            && self.army_size() >= self.army_wanted()
        {
            return self.lay_an_airfield(reach);
        }
        Progress::Underway
    }

    /// Lay an airfield from which squadrons that fly `reach` far get at most
    /// of what its rivals have, or save up for one.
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
        let Some((town, marks)) = self.city_for_an_airfield(reach) else {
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
        let Some(site) = self.field_site(def, town, &marks, reach) else {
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

    /// With too little of its rivals' in reach of any city it has, one more on
    /// that side of its land to fly from: once its age has the aircraft that
    /// fly farthest, and only where they then get to something.
    fn settle_nearer(&mut self, reach: f32) -> Progress {
        let tree = &self.rules.data.tech_tree;
        let (age, done) = (&self.state.current_age.0, &self.state.researched_techs);
        let mut better = tree.offered_at(BuildingType::Airfield, done).into_iter();
        if better.any(|tech| !tree.can_research(&tech.id, age, done)) {
            return Progress::OutOfReach;
        }
        let kind = BuildingType::TownCenter;
        let growing = self
            .own_buildings()
            .any(|b| b.building_type == kind && b.under_construction);
        if growing {
            return Progress::Underway;
        }
        let Some(def) = self.def(kind).filter(|_| !self.gave_up_on(kind, None)) else {
            return Progress::OutOfReach;
        };
        let site = self.wing().and_then(|wing| {
            let marks = self.marks(&wing);
            self.best_city_site(def, |(x, z)| {
                let at = (x as f32, z as f32);
                (Self::worth_in_reach(&marks, at, reach + FORWARD) / LEAST_IN_REACH) as u32
            })
        });
        let Some(site) = site else {
            self.give_up_on(kind, None, LOOK_AGAIN);
            return Progress::OutOfReach;
        };
        if self.count_buildings(kind) >= self.modifiers().city_limit() {
            return self.raise_the_city_limit();
        }
        if !self.budget.can_afford(&def.cost) {
            return self.save_for(def.cost);
        }
        self.settle_at(def, site)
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

    /// Its rivals' airfields, in id order.
    fn rival_bases(&self) -> Vec<RivalBase> {
        let mut bases: BTreeMap<EntityId, RivalBase> = BTreeMap::new();
        let new = |at| RivalBase {
            at,
            squadrons: 0,
            tier: 1,
            raids: 0,
        };
        for b in self.view.buildings.iter().filter(|b| {
            b.owner != self.player
                && !b.owner.is_neutral()
                && !b.under_construction
                && !b.assimilating
                && self.def(b.building_type).is_some_and(|d| d.squadrons > 0)
        }) {
            bases.insert(b.id, new((b.x, b.z)));
        }
        for s in self.view.sky.squadrons.iter() {
            if s.owner == self.player || s.owner.is_neutral() {
                continue;
            }
            let Some(base) = s.base else { continue };
            // A base that is no building is where those at home there are.
            let base = bases.entry(base).or_insert_with(|| new(s.at));
            base.squadrons += 1;
            base.tier = base.tier.max(s.tier);
            base.raids = base.raids.max(s.raids);
        }
        for base in bases.values_mut() {
            base.squadrons = base.squadrons.max(2);
        }
        bases.into_values().collect()
    }

    /// Whether squadrons from `base` get as far as `place`.
    fn gets_to(&self, base: &RivalBase, place: Point) -> bool {
        let flight = self.flight_of(base.tier);
        flight.is_some_and(|(_, flight)| apart(base.at, place) <= flight.reach)
    }

    /// Anti-air guns against rivals whose squadrons reach its land: a few
    /// together where bombs would cost it most, and at another such place for
    /// every raid on it that they have come through.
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
            .any(|b| b.building_type == kind && b.under_construction)
        {
            return Progress::Underway;
        }
        if !self.budget.can_afford(&def.cost) {
            return self.save_for(def.cost);
        }
        let mut posts = posts.into_iter();
        let Some(site) = posts.find_map(|at| self.gun_site(def, at)) else {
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
    /// fewest more to keep most from what its rivals have in reach. Nothing
    /// once it has enough.
    fn next_posts(&self, def: &BuildingDef) -> Vec<Point> {
        let bases = self.rival_bases();
        if bases.is_empty() {
            return Vec::new();
        }
        let kind = def.building_type;
        let guns: Vec<Point> = self
            .own_buildings()
            .filter(|b| b.building_type == kind)
            .map(|b| (b.x, b.z))
            .collect();
        // What it would lose, building by building, and the guns it takes to
        // make that dear. One that is going up will be worth it by then, and
        // no bomb touches a finished wonder.
        let crews = self.crews();
        let mut exposed: Vec<(f32, Point, usize)> = Vec::new();
        let mut raids = vec![0; bases.len()];
        for b in self
            .own_buildings()
            .filter(|b| !b.assimilating && b.building_type != kind)
        {
            let cost = self.cost_of_losing(b, &crews);
            let wonder = self.def(b.building_type).is_some_and(|def| def.is_wonder());
            if cost < LEAST_WORTH || wonder {
                continue;
            }
            let at = (b.x, b.z);
            let (mut raiders, mut tier) = (0, 1);
            for (base, raids) in bases.iter().zip(&mut raids) {
                if self.gets_to(base, at) {
                    raiders += base.squadrons;
                    tier = tier.max(base.tier);
                    *raids = base.raids.min(BATTERIES as u32);
                }
            }
            let Some((squadron, flight)) = self.flight_of(tier).filter(|_| raiders > 0) else {
                continue;
            };
            let armor = self.def(b.building_type).map_or(0, |def| def.armor);
            let bombs = squadron.damage_to_building(armor, 0) * flight.bombs * raiders;
            // What they can't bring down in one go is soon mended.
            let falls = bombs >= b.most_hit_points && b.building_type != BuildingType::TownCenter;
            let cost = if falls { cost } else { cost / 4. };
            let battery = 1 + raiders.div_ceil(3) as usize + usize::from(tier > 1);
            exposed.push((cost, at, battery.min(BATTERY)));
        }
        let places = 1 + raids.iter().sum::<u32>() as usize;
        let battery = exposed.iter().map(|(.., battery)| *battery).max();
        if guns.len() >= places.min(BATTERIES) * battery.unwrap_or(0) {
            return Vec::new();
        }
        let guarding = |at: Point, reach: f32| {
            let near = guns.iter().filter(|g| apart(**g, at) <= reach);
            near.count()
        };
        let mut posts: Vec<(f32, Point)> = exposed
            .iter()
            .filter_map(|&(_, at, battery)| {
                let missing = battery
                    .checked_sub(guarding(at, GUARDS_WITHIN + GUARDS_AS_WELL))
                    .filter(|missing| *missing > 0)?;
                let close = exposed
                    .iter()
                    .filter(|(_, other, _)| apart(*other, at) <= GUARDS_WITHIN - 1.);
                let kept: f32 = close.map(|(cost, ..)| cost).sum();
                Some((kept / missing as f32, at))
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
                if dx * dx + dz * dz <= reach * reach {
                    spots.push((dx * dx + dz * dz, cx + dx, cz + dz));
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
                    !o.claimed && apart((o.x, o.z), (px, pz)) < NODE_MARGIN
                }
                OccupantKind::Resource(_) | OccupantKind::Rare => false,
            });
            !crowded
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
        [BUILDING_GAP, 0.].into_iter().find_map(|gap| {
            let mut spots = spots.iter().map(|&(_, x, z)| (x, z));
            spots.find(|spot| clear(*spot, gap))
        })
    }
}
