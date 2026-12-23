//! Aircraft, for the levels that use them ([`AiProfile::squadrons`]): an
//! airfield whose squadrons count in the army it wants, raids where they
//! cost a rival more than they cost it, and anti-air guns where a rival's
//! bombs would hurt it most.
//!
//! What a raid is worth and what it costs are counted alike, in resources of
//! any kind and by the game's own numbers: what falls, whoever is inside and
//! what they bring in on one side; on the other the oil, and the squadrons
//! that guns, riflemen and fighters are likely to shoot down ([`Flak`]). It
//! guards its own by the same reckoning.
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

/// A share of a raid's hit points that guns do before anyone falls, and what
/// more it takes until everyone has ([`Flak`]): measured in staged raids.
const FIRST_FALLS: f32 = 0.4;
const ALL_FALL: f32 = 1.1;
/// How long a raid takes to turn about over its target, in half circles.
const TURNS_ABOUT: f32 = 1.6;
/// Bursts a squadron that comes up to meet a raid gets in.
const DOGFIGHT: f32 = 12.;

/// Guns this near what they guard, in tiles, reach all round it.
const GUARDS_WITHIN: f32 = 6.;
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
    /// At home with nothing to do, armed and fuelled.
    pub ready: bool,
    /// What it is on its way to bomb.
    pub bombing: Option<EntityId>,
}

/// A gun that shoots at aircraft, as its owner's age has it.
#[derive(Clone, Copy, Debug)]
pub(super) struct GunView {
    pub owner: PlayerId,
    pub at: Point,
    /// How far from its middle it reaches, in tiles.
    pub range: f32,
    /// What each burst does to a squadron without armour, and the ticks from
    /// one to the next.
    pub attack: u32,
    pub every: u32,
}

/// Everyone's squadrons and guns. Empty in a match without them.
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

/// Everyone's squadrons, and the guns among `buildings`.
pub(super) fn look_up(
    squadrons: &AiSquadrons,
    buildings: &[BuildingView],
    players: &BTreeMap<u8, PlayerState>,
    data: &GameData,
) -> Sky {
    let mut sky = Sky::default();
    for (sim, owner, at, unit, squadron, health, airborne) in squadrons.iter() {
        if health.is_dead() {
            continue;
        }
        sky.squadrons.push(SquadronView {
            id: sim.id,
            owner: owner.player_id,
            at: (at.x, at.z),
            tier: unit.tier,
            base: squadron.base,
            ready: !airborne && squadron.ready(),
            bombing: match squadron.mission {
                Mission::Raid { target, .. } if airborne && squadron.laden => target,
                _ => None,
            },
        });
    }
    sky.squadrons.sort_by_key(|squadron| squadron.id);
    for b in buildings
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
    id: EntityId,
    at: Point,
    /// Hit points the bombs have to take, and what one squadron's do.
    hp: u32,
    load: u32,
    /// What it costs the rival if that is done.
    worth: f32,
    /// What part of the work is worth as large a part of that: it is under
    /// attack on the ground as well, so nobody mends it.
    piecemeal: bool,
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

    /// The places in the army it wants that its squadrons take.
    pub(super) fn places_in_the_air(&self) -> u32 {
        if self.profile.squadrons == 0 {
            return 0;
        }
        let def = self.rules.data.unit_defs.for_type(UnitType::Squadron);
        self.count_squadrons() * def.map_or(1, |def| def.population)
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

    /// Whether it may send a raid to `at`: it has been there.
    fn has_been(&self, at: Point) -> bool {
        let seen = self.rules.seen;
        seen.is_none_or(|seen| seen.has_seen(self.player, at.0, at.1))
    }

    /// What losing building `b` costs its owner: its price, whoever dies
    /// inside it, and a minute of what those who work there bring in.
    fn cost_of_losing(&self, b: &BuildingView) -> f32 {
        let Some(def) = self.def(b.building_type) else {
            return 0.;
        };
        let mut cost = def.cost.total();
        // A garrison comes out alive.
        if def.garrison.is_none() {
            let inside = self.view.units.iter().filter(|u| u.inside == Some(b.id));
            cost += inside
                .filter_map(|u| self.rules.data.unit_defs.for_tier(u.unit_type, u.tier))
                .map(|def| def.cost.total())
                .sum::<u32>();
        }
        if let Some(work) = def.work {
            let workers = self.view.units.iter().filter(|u| {
                u.inside == Some(b.id)
                    || matches!(u.task, Some(Task::Work { building, .. }) if building == b.id)
            });
            cost += work.per_minute * workers.count() as u32;
        }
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

    /// Everything of its rivals' its squadrons could bomb for a gain, near or
    /// far.
    fn marks(&self, wing: &Wing) -> Vec<Mark> {
        let rival = |owner: PlayerId| owner != self.player && !owner.is_neutral();
        let besieged = self.under_attack();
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
                id: b.id,
                at,
                hp: b.hit_points,
                load,
                worth: 0.,
                piecemeal: false,
            };
            if town {
                // Only for the army that is taking it: bombs don't.
                let floor = shared::city_floor(b.most_hit_points);
                if besieged.iter().all(|t| t.id != b.id) || b.hit_points <= floor + load / 2 {
                    continue;
                }
                mark.hp = b.hit_points - floor;
                let share = mark.hp as f32 / b.most_hit_points.max(1) as f32;
                (mark.worth, mark.piecemeal) = (CITY_WORTH * share, true);
            } else if def.is_wonder() {
                if !b.under_construction {
                    continue;
                }
                mark.hp += b.most_hit_points * GOES_UP / 100;
                mark.worth = def.cost.total() as f32;
            } else if b.under_construction || b.building_type.is_wall() {
                // Up before anyone is there, or not worth a bomb.
                continue;
            } else {
                mark.worth = self.cost_of_losing(b);
                if helps && def.attack.is_some() {
                    (mark.worth, mark.piecemeal) = (mark.worth * 2., true);
                }
            }
            marks.push(mark);
        }
        let cities: Vec<Point> = self.towns().map(|t| (t.x, t.z)).collect();
        for u in self.view.units.iter().filter(|u| rival(u.owner)) {
            if u.inside.is_some() || wing.def.percent_vs(u.unit_type) < 100 {
                continue;
            }
            let Some(def) = self.rules.data.unit_defs.for_tier(u.unit_type, u.tier) else {
                continue;
            };
            let at = (u.x, u.z);
            let mut worth = def.cost.total() as f32;
            let engine = ENGINES.contains(&u.unit_type);
            if engine && cities.iter().any(|c| apart(at, *c) <= MARCHING_ON_US) {
                worth *= 2.;
            }
            marks.push(Mark {
                id: u.id,
                at,
                hp: u.hit_points,
                load: wing.on_unit(u.unit_type, def.armor),
                worth,
                piecemeal: false,
            });
        }
        marks.retain(|mark| mark.worth >= LEAST_WORTH && self.has_been(mark.at));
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
            let raided = count > 0
                && self.view.sky.squadrons.iter().any(|s| {
                    s.owner != self.player
                        && s.bombing.is_some_and(|target| {
                            self.own_buildings().any(|b| {
                                b.id == target && apart((b.x, b.z), at) <= shared::GUARD_RADIUS
                            })
                        })
                });
            if count > 0 && !raided {
                ready.push((base.id, at, count));
            }
        }
        ready
    }

    /// Send its squadrons where they do most for what it costs, one raid
    /// after another while there are any to send.
    pub(super) fn send_raids(&mut self) {
        if self.profile.squadrons == 0 || self.own_squadrons().next().is_none() {
            return;
        }
        let mut ready = self.ready_to_go();
        if ready.is_empty() {
            return;
        }
        let Some(wing) = self.wing() else { return };
        let mut marks = self.marks(&wing);
        // What is worth most first: once a raid gains more than anything
        // after it could be worth, there is no need to look on.
        marks.sort_by(|a, b| b.worth.total_cmp(&a.worth).then(a.id.cmp(&b.id)));
        let gunners = self.gunners(&wing);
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
            let Some(plan) = best else { return };
            let oil = plan.squadrons * wing.flight.oil;
            if !self.has_oil_to_burn(burnt + oil) {
                return;
            }
            burnt += oil;
            // The sim takes them from the nearest base first.
            let mut bases: Vec<&mut (EntityId, Point, u32)> = ready
                .iter_mut()
                .filter(|(_, at, _)| apart(*at, plan.mark.at) <= wing.reach())
                .collect();
            bases.sort_by(|a, b| {
                apart(a.1, plan.mark.at)
                    .total_cmp(&apart(b.1, plan.mark.at))
                    .then(a.0.cmp(&b.0))
            });
            let mut left = plan.squadrons;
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
            marks.retain(|mark| mark.id != plan.mark.id);
            self.commands.push(GameCommand::Raid {
                bases: sent,
                target_x: plan.mark.at.0,
                target_z: plan.mark.at.1,
                squadrons: Some(plan.squadrons),
            });
        }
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

    /// Where it lays its next airfield: the city without one from which most
    /// of its rivals' cities are in reach, the one nearest to any of them
    /// among several. None while no city is in reach of any.
    fn city_for_an_airfield(&self) -> Option<&'a BuildingView> {
        let kind = BuildingType::Airfield;
        let reach = self.reach_it_may_have() - REACH_TO_SPARE;
        let rivals: Vec<Point> = self.enemy_cities().map(|t| (t.x, t.z)).collect();
        let fields: Vec<Option<EntityId>> = self
            .own_buildings()
            .filter(|b| b.building_type == kind)
            .map(|b| self.city_of(b.x, b.z))
            .collect();
        self.towns()
            .filter(|town| !town.assimilating && !fields.contains(&Some(town.id)))
            .filter(|town| !self.gave_up_on(kind, Some(town.id)))
            .filter_map(|town| {
                let far = rivals.iter().map(|r| apart(*r, (town.x, town.z)));
                let nearest = far.clone().fold(f32::INFINITY, f32::min);
                let reached = far.filter(|far| *far <= reach).count();
                (reached > 0).then_some((reached, nearest, town))
            })
            .min_by(|a, b| {
                (b.0.cmp(&a.0))
                    .then(a.1.total_cmp(&b.1))
                    .then(a.2.id.cmp(&b.2.id))
            })
            .map(|(.., town)| town)
    }

    /// Squadrons it wants: its level's to each of its airfields.
    fn squadrons_wanted(&self) -> u32 {
        let fields = self
            .own_buildings()
            .filter(|b| b.building_type == BuildingType::Airfield && !b.under_construction)
            .count() as u32;
        self.profile.squadrons * fields
    }

    /// Work toward its aircraft once oil comes in: an airfield, squadrons for
    /// it, the better ones as soon as its age has them, and another airfield
    /// in its last age where its level keeps two.
    pub(super) fn raise_an_air_arm(&mut self) -> Progress {
        if !self.looks_up() || self.state.income.oil == 0 {
            return Progress::OutOfReach;
        }
        let kind = BuildingType::Airfield;
        let fields = self.count_buildings(kind);
        if self
            .own_buildings()
            .any(|b| b.building_type == kind && b.under_construction)
        {
            return Progress::Underway;
        }
        if fields == 0 {
            return self.lay_an_airfield();
        }
        let better = self.better_squadrons();
        if matches!(better, Progress::Ordered | Progress::Saving) {
            return better;
        }
        if self.count_squadrons() < self.squadrons_wanted() {
            return self.train_a_squadron();
        }
        if fields < self.profile.airfields && self.next_age().is_none() {
            return self.lay_an_airfield();
        }
        Progress::Underway
    }

    fn lay_an_airfield(&mut self) -> Progress {
        let kind = BuildingType::Airfield;
        let Some(def) = self.def(kind) else {
            return Progress::OutOfReach;
        };
        let Some(town) = self.city_for_an_airfield() else {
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
        // On its tidy grid, or anywhere it fits in that city.
        let site = self
            .find_site_in(def, Some(town))
            .or_else(|| self.search_sites(def, Some(town), &site_offsets(), |_| true, true, false));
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

    fn train_a_squadron(&mut self) -> Progress {
        let kind = UnitType::Squadron;
        if self.train(kind, u32::MAX) {
            return Progress::Ordered;
        }
        let waits = self.own_buildings().any(|b| {
            b.building_type == BuildingType::Airfield
                && !b.under_construction
                && !b.assimilating
                && b.queue.is_empty()
                && self
                    .def(b.building_type)
                    .is_some_and(|def| self.has_a_berth(b, def.squadrons))
        });
        match self.price_of(kind).filter(|_| waits) {
            Some(price) if !self.budget.can_afford(&price) => self.save_for(price),
            _ => Progress::Underway,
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

    /// How many squadrons of its rivals' could bomb `place`, and the best
    /// tier among them. An airfield that has none yet counts for two: they
    /// won't be long.
    fn raiders_over(&self, place: Point) -> (u32, u8) {
        let mut bases: BTreeMap<EntityId, (Point, u32, u8)> = BTreeMap::new();
        for b in self.view.buildings.iter().filter(|b| {
            b.owner != self.player
                && !b.owner.is_neutral()
                && !b.under_construction
                && !b.assimilating
                && self.def(b.building_type).is_some_and(|d| d.squadrons > 0)
        }) {
            bases.insert(b.id, ((b.x, b.z), 0, 1));
        }
        for s in self.view.sky.squadrons.iter() {
            if s.owner == self.player || s.owner.is_neutral() {
                continue;
            }
            let Some(base) = s.base else { continue };
            // A base that is no building is where those at home there are.
            let entry = bases.entry(base).or_insert((s.at, 0, 1));
            entry.1 += 1;
            entry.2 = entry.2.max(s.tier);
        }
        let mut over = (0, 1);
        for (at, squadrons, tier) in bases.into_values() {
            let reach = self.flight_of(tier).map_or(0., |(_, flight)| flight.reach);
            if apart(at, place) <= reach {
                over = (over.0 + squadrons.max(2), over.1.max(tier));
            }
        }
        over
    }

    /// Anti-air guns against rivals whose squadrons reach its land: a few
    /// together where bombs would cost it most, then at the next such place,
    /// two at most to each squadron that could come.
    pub(super) fn guard_the_sky(&mut self) -> Progress {
        let kind = BuildingType::AntiAirGun;
        if !self.looks_up() || self.gave_up_on(kind, None) {
            return Progress::OutOfReach;
        }
        let Some(def) = self.def(kind) else {
            return Progress::OutOfReach;
        };
        let Some(at) = self.next_post(def) else {
            return Progress::OutOfReach;
        };
        if self
            .own_buildings()
            .any(|b| b.building_type == kind && b.under_construction)
        {
            return Progress::Underway;
        }
        if !self.budget.can_afford(&def.cost) {
            return self.save_for(def.cost);
        }
        let Some(site) = self.gun_site(def, at) else {
            self.give_up_on(kind, None, LOOK_AGAIN);
            return Progress::OutOfReach;
        };
        let Some(builder) = self.take_builder() else {
            return Progress::OutOfReach;
        };
        self.lay_at(def, vec![builder], site);
        Progress::Ordered
    }

    /// Where its next gun goes: to the place it has begun to guard, or else to
    /// the one where a raid by what its rivals have in reach costs it most.
    /// None once it has enough.
    fn next_post(&self, def: &BuildingDef) -> Option<Point> {
        let kind = def.building_type;
        let guns: Vec<Point> = self
            .own_buildings()
            .filter(|b| b.building_type == kind)
            .map(|b| (b.x, b.z))
            .collect();
        // What it would lose, building by building.
        let mut exposed: Vec<(f32, Point, u32, u8)> = Vec::new();
        for b in self
            .own_buildings()
            .filter(|b| !b.under_construction && !b.assimilating && b.building_type != kind)
        {
            let cost = self.cost_of_losing(b);
            if cost < LEAST_WORTH {
                continue;
            }
            let at = (b.x, b.z);
            let (raiders, tier) = self.raiders_over(at);
            if raiders == 0 {
                continue;
            }
            let Some((squadron, flight)) = self.flight_of(tier) else {
                continue;
            };
            let armor = self.def(b.building_type).map_or(0, |def| def.armor);
            let bombs = squadron.damage_to_building(armor, 0) * flight.bombs * raiders;
            // What they can't bring down in one go is soon mended.
            let falls = bombs >= b.most_hit_points && b.building_type != BuildingType::TownCenter;
            let cost = if falls { cost } else { cost / 4. };
            exposed.push((cost, at, raiders, tier));
        }
        let near = |at: Point| {
            guns.iter()
                .filter(|g| apart(**g, at) <= GUARDS_WITHIN)
                .count()
        };
        let mut posts: Vec<(bool, f32, Point, usize, usize)> = exposed
            .iter()
            .map(|&(_, at, raiders, tier)| {
                let covered = |(_, other, ..): &&(f32, Point, u32, u8)| {
                    apart(*other, at) <= GUARDS_WITHIN - 1.
                };
                let cost: f32 = exposed.iter().filter(covered).map(|e| e.0).sum();
                let battery = 1 + raiders.div_ceil(3) as usize + usize::from(tier > 1);
                let has = near(at);
                (has > 0, cost, at, has, battery.clamp(2, 4))
            })
            .collect();
        let most = 2 * exposed.iter().map(|e| e.2).max().unwrap_or(0) as usize;
        if guns.len() >= most {
            return None;
        }
        posts.retain(|(.., has, battery)| has < battery);
        posts.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then(b.1.total_cmp(&a.1))
                .then(a.2 .0.total_cmp(&b.2 .0))
                .then(a.2 .1.total_cmp(&b.2 .1))
        });
        posts.first().map(|&(_, _, at, ..)| at)
    }

    /// The clear spot nearest `post` for a gun, close enough to guard it, and
    /// not in the way of a well on a free seep.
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
        spots.into_iter().map(|(_, x, z)| (x, z)).find(|&(x, z)| {
            let (px, pz) = (x as f32, z as f32);
            let crowded = occupants.iter().any(|o| match o.kind {
                OccupantKind::Building(_) => {
                    let reach = (def.footprint + o.size) as f32 / 2. + BUILDING_GAP;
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
        })
    }
}
