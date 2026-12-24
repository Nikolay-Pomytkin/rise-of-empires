// spar key=value...: a person plays a plan against computer opponents, as far as two orders a second go.
//   plan=rush level=hard map=riverlands seed=77 n=1 minutes=45 victory=capital opening=random log=1 (2: every order of player 1 too)
// The computer runs the person's town (SEAT1=hard unless set) and leaves the soldiers to the plan (HANDS=1). Every half second the plan looks at
// what player 1 sees or remembers, never at more, and may give an order, which takes effect half a second later. What the town trains and how far it
// goes the plan tells it like a person would (`town`), and what it wants bought first it keeps the price of (`wants`).
// WATCH=2 prints every order the opponent's army gets, and what became of its expeditions.
// To compare with: plan=town (the computer runs the town and defends it, nobody attacks) and plan=mirror (the computer plays all of it).
use shared::*;
use sim::systems::LAB_TOWN;
use sim::SimRuntime;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::rc::Rc;
type P = (f32, f32);
const ME: PlayerId = PlayerId(1);
/// Ticks between two looks, and from an order to when it takes effect.
const HALF: u64 = 10;
/// Eight ways out.
const OUT: [P; 8] = [(1., 0.), (0.7, 0.7), (0., 1.), (-0.7, 0.7), (-1., 0.), (-0.7, -0.7), (0., -1.), (0.7, -0.7)];
fn d(a: P, b: P) -> f32 { distance(a.0, a.1, b.0, b.1) }
/// The point `by` tiles from `a` on the way to `b` (past it, or away from it if negative).
fn toward(a: P, b: P, by: f32) -> P { let far = d(a, b).max(0.01); (a.0 + (b.0 - a.0) * by / far, a.1 + (b.1 - a.1) * by / far) }
fn clock(t: u64) -> String { format!("{}:{:02}", t / 1200, t / 20 % 60) }
fn minutes(m: f32) -> u64 { (m * 1200.) as u64 }
fn rides(u: UnitType) -> bool { matches!(u, UnitType::Cavalry | UnitType::MountedArcher) }
fn engine(u: UnitType) -> bool { matches!(u, UnitType::Catapult | UnitType::Trebuchet) }
fn shoots(u: UnitType) -> bool { matches!(u, UnitType::Archer | UnitType::MountedArcher) }
fn ship(u: UnitType) -> bool { matches!(u, UnitType::Warship | UnitType::HeavyWarship) }

#[derive(Clone, Copy, Debug)]
struct Man { id: EntityId, kind: UnitType, owner: PlayerId, at: P, hp: u32, max: u32, inside: bool, striking: bool, foe: Option<EntityId>, works: bool, moves: bool, hacks: bool }
impl Man {
    fn fit(&self) -> f32 { self.hp as f32 / self.max.max(1) as f32 }
    /// Whether it is at blows with somebody, not with a building (`hacks`).
    fn fights(&self) -> bool { self.striking && !self.hacks }
}
#[derive(Clone, Debug)]
struct House { id: EntityId, kind: BuildingType, owner: PlayerId, at: P, hp: u32, max: u32, size: u32, done: bool, settling: bool, queue: Vec<QueueKind>, nodes: Vec<EntityId> }

fn mid(men: &[Man]) -> P { let n = men.len().max(1) as f32; (men.iter().map(|m| m.at.0).sum::<f32>() / n, men.iter().map(|m| m.at.1).sum::<f32>() / n) }
/// What a group is worth in a fight, in healthy infantrymen, as a person sizes it up.
fn power(men: &[Man]) -> f32 {
    men.iter().map(|m| match m.kind { UnitType::Cavalry => 1.4, UnitType::MountedArcher => 1.1, UnitType::Catapult => 0.7, UnitType::Trebuchet => 0.4, UnitType::Citizen | UnitType::Scout => 0.1, _ => 1. } * (0.3 + 0.7 * m.fit())).sum()
}

/// What player 1 sees now, and what it remembers.
#[derive(Default)]
struct See { men: Vec<Man>, homes: Vec<House>, foes: Vec<Man>, houses: Vec<House>, met: Vec<(Man, u64)>, stock: ResourceBundle, age: u32, techs: Vec<String>, pop: u32, cap: u32, home: P, away: BTreeMap<PlayerId, EntityId> }
impl See {
    fn soldiers(&self) -> Vec<Man> { self.men.iter().filter(|m| m.kind.is_land_military() && !m.inside).copied().collect() }
    fn threats(&self) -> Vec<Man> { self.foes.iter().filter(|m| m.kind.is_land_military() && !m.inside).copied().collect() }
    fn count(&self, kind: UnitType) -> usize { self.men.iter().filter(|m| m.kind == kind).count() + self.homes.iter().flat_map(|h| &h.queue).filter(|q| **q == QueueKind::Unit(kind)).count() }
    fn has(&self, kind: BuildingType) -> usize { self.homes.iter().filter(|h| h.kind == kind).count() }
    fn done(&self, kind: BuildingType) -> usize { self.homes.iter().filter(|h| h.kind == kind && h.done && !h.settling).count() }
    fn cities(&self) -> impl Iterator<Item = &House> { self.houses.iter().filter(|h| h.kind == BuildingType::TownCenter && h.done) }
}

/// How far it is on foot (or over the water too, for those who row) from everywhere to one place: the way there, as anyone reads it off the map.
struct Way { to: P, sea: bool, half: i32, side: i32, far: Vec<f32> }
const STEP: i32 = 3;
impl Way {
    fn new(map: &GameMap, to: P, sea: bool) -> Self {
        let half = map.half(); let side = 2 * half / STEP + 1; let mut w = Way { to, sea, half, side, far: vec![f32::INFINITY; (side * side) as usize] };
        let open: Vec<bool> = (0..side * side).map(|i| { let p = w.place(i); map.on_map(p.0, p.1) && (sea || map.is_land(p.0, p.1)) }).collect();
        let first = w.cell(to); w.far[first as usize] = 0.; let mut queue = BinaryHeap::from([(Reverse(0u32), first)]);
        while let Some((Reverse(so_far), i)) = queue.pop() {
            let here = w.far[i as usize]; if so_far as f32 > here * 16. + 1. { continue }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (x, z) = (i % side + dx, i / side + dz); if x < 0 || z < 0 || x >= side || z >= side { continue }
                let j = z * side + x; let far = here + STEP as f32 * if dx != 0 && dz != 0 { 1.414 } else { 1. };
                if open[j as usize] && far + 0.01 < w.far[j as usize] { w.far[j as usize] = far; queue.push((Reverse((far * 16.) as u32), j)); }
            }
        }
        w
    }
    fn cell(&self, p: P) -> i32 { let f = |v: f32| ((v.round() as i32 + self.half) / STEP).clamp(0, self.side - 1); f(p.1) * self.side + f(p.0) }
    fn place(&self, i: i32) -> P { ((i % self.side * STEP - self.half) as f32, (i / self.side * STEP - self.half) as f32) }
    fn round(&self, i: i32) -> impl Iterator<Item = i32> + '_ { (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| (i % self.side + dx, i / self.side + dz))).filter(move |(x, z)| *x >= 0 && *z >= 0 && *x < self.side && *z < self.side).map(move |(x, z)| z * self.side + x) }
    /// How far it is from `p`.
    fn from(&self, p: P) -> f32 { let far = self.round(self.cell(p)).map(|i| self.far[i as usize] + d(p, self.place(i))).fold(f32::INFINITY, f32::min); if far.is_finite() { far } else { d(p, self.to) * 1.3 } }
    /// Where one is `by` tiles further along the way from `p`.
    fn along(&self, p: P, by: f32) -> P {
        let goal = self.from(p) - by; if goal <= 2. { return self.to }
        let mut i = self.round(self.cell(p)).min_by(|a, b| self.far[*a as usize].total_cmp(&self.far[*b as usize])).unwrap_or(0);
        while self.far[i as usize].is_finite() && self.far[i as usize] > goal { let next = self.round(i).min_by(|a, b| self.far[*a as usize].total_cmp(&self.far[*b as usize])).unwrap(); if next == i { break } i = next; }
        if self.far[i as usize].is_finite() { self.place(i) } else { toward(p, self.to, by) }
    }
}

#[derive(Clone, Copy, Debug)]
enum Do { Walk(P), Advance(P), Strike(EntityId), Halt }
impl Do {
    fn same(&self, other: &Do) -> bool { match (self, other) { (Do::Walk(a), Do::Walk(b)) | (Do::Advance(a), Do::Advance(b)) => d(*a, *b) < 4., (Do::Strike(a), Do::Strike(b)) => a == b, (Do::Halt, Do::Halt) => true, _ => false } }
}
#[derive(Clone, Debug)]
enum Thing { House(BuildingType), Unit(UnitType), Tech(&'static str), Wall }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode { Muster, March, Assault, Hold, Back }
/// What a side has lost, and the most it had.
#[derive(Default, Clone)]
struct Losses { soldiers: u32, worth: u32, citizens: u32, others: u32, houses: u32, cities: u32, had: u32 }

/// Soldiers of the opponents' near a city of player 1's, from the first who came until they are gone: how many came at most, how many of player 1's
/// were there, the least health a town center was down to (in percent), and what everyone had lost before.
#[derive(Clone)]
struct Wave { from: u64, last: u64, most: usize, met: usize, low: u32, before: BTreeMap<u8, Losses> }

struct Game {
    rt: SimRuntime, now: u64, log: u64, plan: String, regions: LandRegions, sight: BTreeMap<UnitType, f32>, speed: BTreeMap<UnitType, f32>, opt: BTreeMap<String, f32>,
    /// Orders it may give now: two more a second, three saved up at most.
    ready: f32, given: u32, sequence: u64, told: BTreeMap<EntityId, (Do, u64)>,
    known: BTreeMap<EntityId, House>, met: BTreeMap<EntityId, (Man, u64)>, was: BTreeMap<EntityId, P>,
    ways: Vec<Rc<Way>>, spots: BTreeMap<EntityId, (P, u64)>, skipped: BTreeSet<(i32, i32)>,
    mode: Mode, since: u64, army: BTreeSet<EntityId>, need: usize, tries: u32, fighting: bool, sent: f32,
    /// Whether the army, once it stands before their land, waits for something; and where it gathers before it goes in, if not on the straight way.
    waits: bool, hides: Option<P>,
    /// Those with a job of their own (raiders, a lure, ships), and how it stands.
    apart: BTreeSet<EntityId>, errand: P, until: u64, been: BTreeMap<EntityId, u64>, fleeing: bool, healing: bool, leading: bool, quiet: u64, kills: u32, ring: Vec<P>, corner: usize,
    wants: Vec<(Thing, usize)>, paying: (ResourceBundle, u64), town: (u32, u32, [u32; 4]), laid: u64, wall: usize, peak: f32, broken: bool, started: bool,
    lost: BTreeMap<u8, Losses>, wave: Option<Wave>, roll: BTreeMap<EntityId, (u8, EntityType, u32, bool)>, first: BTreeMap<&'static str, u64>,
}

impl Game {
    fn number(&self, key: &str, usual: f32) -> f32 { self.opt.get(key).copied().unwrap_or(usual) }
    fn say(&self, what: impl AsRef<str>) { if self.log > 0 { println!("ME {} {}", clock(self.now), what.as_ref()); } }
    fn mark(&mut self, what: &'static str) { let now = self.now; self.first.entry(what).or_insert(now); }

    // ---- what player 1 sees ----

    fn look(&mut self) -> See {
        let s = self.rt.get_snapshot().unwrap(); let mut now_at = BTreeMap::new(); let buildings: BTreeSet<EntityId> = s.entities.iter().filter(|e| matches!(e.entity_type, EntityType::Building(_))).map(|e| e.id).collect();
        let me = s.players.iter().find(|p| p.id == ME).unwrap();
        let mut v = See { stock: me.resources, techs: me.researched_techs.clone(), pop: me.population, cap: me.population_cap, ..Default::default() };
        v.age = 1 + self.rt.tech_tree().ages.iter().position(|a| a.id == me.current_age.0).unwrap_or(0) as u32;
        let at = |e: &EntitySnapshot| (e.position[0], e.position[2]);
        let mut eyes: Vec<(P, f32)> = vec![];
        for e in s.entities.iter().filter(|e| e.owner == Some(ME)) {
            let far = match e.entity_type { EntityType::Unit(u) => self.sight.get(&u).copied().unwrap_or(7.), EntityType::Building(b) => self.rt.building_def(b).map_or(0., |def| def.sight), _ => continue };
            eyes.push((at(e), far * far));
        }
        let sees = |p: P| eyes.iter().any(|(e, far)| (e.0 - p.0) * (e.0 - p.0) + (e.1 - p.1) * (e.1 - p.1) <= *far);
        let mut there: BTreeSet<EntityId> = BTreeSet::new();
        for e in &s.entities {
            let (Some(owner), (hp, max)) = (e.owner, e.health.unwrap_or((1, 1))) else { continue };
            match e.entity_type {
                EntityType::Unit(kind) => {
                    if owner != ME && (e.inside.is_some() || !sees(at(e))) { continue }
                    let man = Man { id: e.id, kind, owner, at: at(e), hp, max, inside: e.inside.is_some(), striking: e.combat.is_some_and(|c| c.in_range), foe: e.combat.map(|c| c.target), works: e.citizen.as_ref().is_some_and(|c| c.building.is_some()), moves: self.was.get(&e.id).is_some_and(|p| d(*p, at(e)) > 0.2), hacks: e.combat.is_some_and(|c| buildings.contains(&c.target)) };
                    now_at.insert(e.id, at(e));
                    if owner == ME { v.men.push(man) } else { v.foes.push(man); if kind.is_military() { self.met.insert(e.id, (man, self.now)); } }
                }
                EntityType::Building(kind) => {
                    let size = self.rt.building_def(kind).map_or(1, |def| def.footprint);
                    let house = House { id: e.id, kind, owner, at: at(e), hp, max, size, done: e.construction.is_none(), settling: e.assimilating.is_some(), queue: e.production_queue.as_ref().map_or(vec![], |q| q.items.iter().map(|i| i.kind.clone()).collect()), nodes: e.workplace.as_ref().map_or(vec![], |w| w.nodes.clone()) };
                    if owner == ME { self.known.remove(&e.id); v.homes.push(house) } else if sees(at(e)) { there.insert(e.id); self.known.insert(e.id, house); }
                }
                _ => {}
            }
        }
        self.was = now_at;
        // What it remembers goes when it looks there and finds it gone.
        self.known.retain(|id, h| there.contains(id) || !sees(h.at));
        let now = self.now; self.met.retain(|_, (m, when)| *when == now || now < *when + 3 * 1200 && !sees(m.at));
        // Whose borders it sees it knows the city of, as the map shows it.
        for claim in self.rt.territory().cities().filter(|c| c.owner != ME && !self.known.contains_key(&EntityId(c.id))) {
            let (cx, cz, reach) = (claim.x.round() as i32, claim.z.round() as i32, claim.radius as i32);
            let shows = (-reach..=reach).step_by(3).any(|dz| (-reach..=reach).step_by(3).any(|dx| self.rt.has_seen(ME, cx + dx, cz + dz) && self.rt.territory().owner(cx + dx, cz + dz) == Some(claim.owner)));
            if shows { v.houses.push(House { id: EntityId(claim.id), kind: BuildingType::TownCenter, owner: claim.owner, at: (claim.x, claim.z), hp: 1, max: 1, size: 5, done: true, settling: false, queue: vec![], nodes: vec![] }); }
        }
        v.houses.extend(self.known.values().cloned()); v.met = self.met.values().copied().collect();
        for p in s.players.iter().filter(|p| p.id != ME && p.status == PlayerStatus::Playing) { if let Some(c) = p.capital { v.away.insert(p.id, c); } }
        let capital = me.capital.and_then(|c| v.homes.iter().find(|h| h.id == c));
        v.home = capital.or(v.homes.iter().find(|h| h.kind == BuildingType::TownCenter)).map_or((0., 0.), |h| h.at);
        v
    }

    /// The rival city it goes for: a capital it knows, the nearest one, or the nearest city.
    fn goal(&self, v: &See) -> Option<House> {
        let far = |h: &House| d(h.at, v.home) - if v.away.get(&h.owner) == Some(&h.id) { 200. } else { 0. };
        v.cities().min_by(|a, b| far(a).total_cmp(&far(b))).cloned()
    }
    fn land(&self, p: P) -> P { let edge = self.rt.map().half() as f32 - 3.; self.rt.map().nearest_land(p.0.clamp(-edge, edge), p.1.clamp(-edge, edge), 12).unwrap_or(p) }
    fn overseas(&self, a: P, b: P) -> bool { self.regions.at(a.0, a.1) != self.regions.at(b.0, b.1) }
    fn mine(&self, p: P) -> bool { self.rt.territory().owner_at(p.0, p.1) == Some(ME) }
    fn theirs(&self, p: P) -> bool { self.rt.territory().owner_at(p.0, p.1).is_some_and(|o| o != ME) }

    // ---- orders ----

    fn give(&mut self, command: GameCommand) -> bool {
        if self.ready < 1. { return false }
        if self.log > 1 { let text = format!("{command:?}"); println!("GIVE {} {}", clock(self.now), &text[..text.len().min(150)]); }
        self.ready -= 1.; self.given += 1; self.sequence += 1;
        self.rt.enqueue_commands(vec![StampedCommand::new(self.now + HALF, ME, 1 << 40 | self.sequence, command)]); true
    }
    /// One order to those of `who` it is news to (or who got it `again` ticks ago and neither fight anyone nor strike what they were told to). Whether it was given.
    fn tell(&mut self, who: &[Man], what: Do, again: u64) -> bool {
        if self.ready < 1. { return false }
        let ids: Vec<EntityId> = who.iter().filter(|m| self.told.get(&m.id).is_none_or(|(was, when)| !was.same(&what) || self.now >= when + again && !m.fights())).filter(|m| !matches!(what, Do::Strike(target) if m.foe == Some(target))).map(|m| m.id).collect();
        if ids.is_empty() { return false }
        for id in &ids { self.told.insert(*id, (what, self.now)); }
        self.give(match what {
            Do::Walk((target_x, target_z)) => GameCommand::Move { entities: ids, target_x, target_z, facing: None },
            Do::Advance((target_x, target_z)) => GameCommand::AttackMove { entities: ids, target_x, target_z },
            Do::Strike(target) => GameCommand::Attack { entities: ids, target },
            Do::Halt => GameCommand::Stop { entities: ids },
        })
    }

    // ---- the town ----

    /// What the town goes by: (soldiers in its first age, their share of its people later, shares of infantry, archers, horsemen, mounted archers).
    fn town(&mut self, soldiers: u32, share: u32, mix: [u32; 4]) {
        if self.town == (soldiers, share, mix) { return }
        self.town = (soldiers, share, mix); LAB_TOWN.lock().unwrap().mix = mix;
        self.rt.lab_steward(ME, |p| { p.soldiers = soldiers; p.army_share = share; });
        self.say(format!("town: {soldiers} soldiers, {share}% later, {mix:?}"));
    }

    /// Buy the first thing it wants and hasn't got, and keep the price of it from the town meanwhile.
    fn shop(&mut self, v: &See) {
        // The price of an order just given stays put by until it has been carried out; and before anything else the town needs its first workplaces.
        let mut keep = if self.now < self.paying.1 { self.paying.0 } else { ResourceBundle::ZERO };
        // One of each kind: with two farms and no mine there was never any stone for the barracks, and the town, which put by for those, stood still.
        let begun = [BuildingType::Farm, BuildingType::LumberCamp, BuildingType::Mine].iter().all(|kind| v.homes.iter().any(|h| h.kind == *kind)) || self.now > 6000;
        if self.now >= self.paying.1 && begun { for (thing, many) in self.wants.clone() {
            let studies = |id: &str| v.techs.iter().any(|t| t == id) || v.homes.iter().any(|h| h.queue.iter().any(|q| matches!(q, QueueKind::Research(r) if r == id)));
            let cost = match &thing {
                Thing::House(kind) if v.has(*kind) < many => self.rt.building_def(*kind).filter(|def| def.locked_for(&v.techs).is_none() && def.required_age.as_deref().is_none_or(|age| self.rt.tech_tree().ages.iter().position(|a| a.id == age).is_some_and(|i| i < v.age as usize)) && def.requires.iter().all(|r| !matches!(r, Requirement::Buildings { building, count } if v.done(*building) < *count as usize))).map(|def| def.cost),
                Thing::Unit(unit) if v.count(*unit) < many && v.homes.iter().any(|h| h.done && self.rt.building_def(h.kind).is_some_and(|def| def.trains.contains(unit))) => Some(self.rt.lab_cost(ME, *unit)),
                Thing::Tech(id) if !studies(id) => self.rt.get_snapshot().unwrap().players.iter().find(|p| p.id == ME).filter(|p| self.rt.tech_tree().can_research(id, &p.current_age.0, &p.researched_techs)).and_then(|_| self.rt.lab_research(ME, id)),
                Thing::Wall if self.wall < many && v.age >= 2 => Some(ResourceBundle::new(0, 0, 240)),
                _ => None,
            };
            let Some(cost) = cost else { continue };
            keep = cost;
            if v.stock.can_afford(&cost) && self.buy(v, &thing) { self.paying = (cost, self.now + 2 * HALF); }
            break;
        } }
        LAB_TOWN.lock().unwrap().keep = keep;
    }
    fn buy(&mut self, v: &See, thing: &Thing) -> bool {
        if self.ready < 1. { return false }
        let hand = |at: P| { let mut c: Vec<&Man> = v.men.iter().filter(|m| m.kind == UnitType::Citizen).collect(); c.sort_by(|a, b| (a.works && a.striking, d(a.at, at) as i32).cmp(&(b.works && b.striking, d(b.at, at) as i32)).then(a.id.cmp(&b.id))); c.iter().take(2).map(|m| m.id).collect::<Vec<_>>() };
        match thing {
            Thing::House(kind) => {
                if self.now < self.laid + 40 { return false }
                let Some((x, z)) = self.site(v, *kind) else { if self.now % 1200 < HALF { self.say(format!("no room for a {kind:?}")); } return false };
                self.laid = self.now; self.say(format!("lays a {kind:?} at {x},{z}"));
                self.give(GameCommand::Build { builders: hand((x as f32, z as f32)), building_type: *kind, grid_x: tile_grid_step(x), grid_z: tile_grid_step(z) })
            }
            Thing::Unit(unit) => {
                let Some(at) = v.homes.iter().filter(|h| h.done && !h.settling && h.queue.len() < 2 && self.rt.building_def(h.kind).is_some_and(|def| def.trains.contains(unit))).min_by_key(|h| (h.queue.len(), h.id)) else { return false };
                self.give(GameCommand::QueueUnit { building: at.id, unit_type: *unit })
            }
            Thing::Tech(id) => {
                let place = self.rt.tech_tree().researched_at(id).unwrap_or(BuildingType::Library);
                let Some(at) = v.homes.iter().find(|h| h.kind == place && h.done && h.queue.len() < 2) else { return false };
                self.give(GameCommand::ResearchTech { building: at.id, tech_id: TechId::new(*id) })
            }
            // A stretch of wall along the border, from one of eight ways out of the capital to the next, those facing the rival first.
            Thing::Wall => {
                let face = self.goal(v).map_or((0., 0.), |g| g.at); let way = toward(v.home, face, 1.);
                let first = (0..8).max_by(|a, b| { let dot = |i: usize| { let w = way; (w.0 - v.home.0) * OUT[i].0 + (w.1 - v.home.1) * OUT[i].1 }; dot(*a).total_cmp(&dot(*b)) }).unwrap();
                let stretch = [0, 7, 1, 6, 2, 5, 3, 4][self.wall % 8]; self.wall += 1;
                let edge = |i: usize| { let (dx, dz) = OUT[(first + stretch + i) % 8]; let mut p = (v.home.0.round() as i32, v.home.1.round() as i32); for r in 10..70 { let q = (v.home.0 + dx * r as f32, v.home.1 + dz * r as f32); if !self.mine(q) || !self.rt.map().is_land(q.0, q.1) { break } p = (q.0.round() as i32, q.1.round() as i32); } [p.0, p.1] };
                let (from, to) = (edge(0), edge(1)); self.say(format!("walls from {from:?} to {to:?}"));
                self.give(GameCommand::BuildWall { builders: hand((from[0] as f32, from[1] as f32)), from, to })
            }
        }
    }
    /// A clear site for `kind` on its land: near the town, a castle on the side that faces the rival, a dockyard on the shore nearest them.
    fn site(&self, v: &See, kind: BuildingType) -> Option<(i32, i32)> {
        let def = self.rt.building_def(kind)?; let goal = self.goal(v).map(|g| g.at);
        let near = match (kind, goal) { (BuildingType::Castle, Some(g)) => toward(v.home, g, 9.), (BuildingType::Dockyard, Some(g)) => toward(v.home, g, 60.), _ => v.home };
        let taken: BTreeSet<EntityId> = v.homes.iter().flat_map(|h| h.nodes.iter().copied()).collect();
        let mut ground: Vec<Occupant> = v.homes.iter().chain(&v.houses).map(|h| Occupant { x: h.at.0, z: h.at.1, size: h.size, kind: OccupantKind::Building(h.kind), owner: Some(h.owner), claimed: false }).collect();
        ground.extend(self.rt.nodes().iter().filter(|n| d((n.position[0], n.position[2]), v.home) < 75.).map(|n| Occupant { x: n.position[0], z: n.position[2], size: n.resource.footprint(), kind: OccupantKind::Resource(n.resource), owner: None, claimed: taken.contains(&n.id) }));
        ground.extend(self.rt.rares().iter().filter(|r| d(r.at(), v.home) < 75.).map(|r| Occupant { x: r.at().0, z: r.at().1, size: SITE_SIZE, kind: OccupantKind::Rare, owner: None, claimed: false }));
        let towns: Vec<P> = v.homes.iter().filter(|h| h.kind == BuildingType::TownCenter && h.done).map(|h| h.at).collect();
        let mut sites: Vec<(f32, i32, i32)> = vec![];
        for t in &towns { for dz in -30..=30i32 { for dx in -30..=30i32 { let (x, z) = (t.0.round() as i32 + dx, t.1.round() as i32 + dz); if self.mine((x as f32, z as f32)) && (kind == BuildingType::Dockyard || dx.abs().max(dz.abs()) >= 5) { sites.push((d((x as f32, z as f32), near), x, z)); } } } }
        sites.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        for gap in [1.2, 0.] {
            let found = sites.iter().find(|(_, x, z)| {
                let at = (*x as f32, *z as f32);
                let tight = ground.iter().any(|o| matches!(o.kind, OccupantKind::Building(_)) && (o.x - at.0).abs() < (def.footprint + o.size) as f32 / 2. + gap && (o.z - at.1).abs() < (def.footprint + o.size) as f32 / 2. + gap);
                !tight && check_site(self.rt.map(), self.rt.territory(), ME, def, tile_grid_step(*x), tile_grid_step(*z), &ground).is_ok()
            });
            if let Some((_, x, z)) = found { return Some((*x, *z)) }
        }
        None
    }

    // ---- the army ----

    fn turn(&mut self, mode: Mode, why: &str) { if self.mode != mode { self.say(format!("{mode:?}: {why}")); self.mode = mode; self.since = self.now; self.fighting = false; } }

    /// The way on foot to `to` from everywhere (over the water too if `sea`), as the map shows it.
    fn way(&mut self, to: P, sea: bool) -> Rc<Way> {
        if let Some(w) = self.ways.iter().find(|w| d(w.to, to) < 2. && w.sea == sea) { return w.clone() }
        if self.ways.len() >= 24 { self.ways.remove(0); }
        let w = Rc::new(Way::new(self.rt.map(), to, sea)); self.ways.push(w.clone()); w
    }
    /// A place on land on the way there from `from`, `short` tiles before the end of it (or where they come ashore, if that is nearer).
    fn before(&self, way: &Way, from: P, short: f32) -> P {
        let mut p = way.along(from, way.from(from) - short);
        while (!self.rt.map().is_land(p.0, p.1) || self.overseas(p, way.to)) && way.from(p) > 8. { p = way.along(p, 3.); }
        self.land(p)
    }

    /// A group goes to `to` together: whoever would be there well before the slowest waits for them. Whether most of them are there.
    fn column(&mut self, men: &[Man], to: P, sea: bool, again: u64) -> bool {
        let way = self.way(to, sea);
        let left = |m: &Man| way.from(m.at) / self.speed.get(&m.kind).copied().unwrap_or(2.6);
        let mut times: Vec<f32> = men.iter().map(left).collect(); times.sort_by(f32::total_cmp);
        let slow = times.get(times.len() * 4 / 5).or(times.last()).copied().unwrap_or(0.);
        let (mut go, mut wait) = (vec![], vec![]);
        for m in men.iter().filter(|m| !m.fights() && d(m.at, to) >= 4.) {
            let time = left(m); let ashore = self.rt.map().is_land(m.at.0, m.at.1);
            if time > slow - 5. || !ashore { go.push(*m) } else if time < slow - 9. && m.moves { wait.push(*m) }
        }
        if !self.tell(&wait, Do::Halt, 20) { self.tell(&go, Do::Walk(to), again); }
        men.iter().filter(|m| d(m.at, to) < 9.).count() * 5 >= men.len() * 4
    }

    /// Everyone free turns on the nearest of `foes`.
    fn brawl(&mut self, men: &[Man], foes: &[Man]) {
        let at = mid(men); let Some(near) = foes.iter().min_by(|a, b| d(a.at, at).total_cmp(&d(b.at, at)).then(a.id.cmp(&b.id))) else { return };
        let free: Vec<Man> = men.iter().filter(|m| !m.fights()).copied().collect(); self.tell(&free, Do::Advance(near.at), 60);
    }

    /// Those at home: meet whoever comes, together, or else wait on the side the rival is on.
    fn defend(&mut self, v: &See, men: &[Man]) {
        let near: Vec<Man> = v.threats().into_iter().filter(|f| self.mine(f.at) || v.homes.iter().any(|h| d(h.at, f.at) < 9.)).collect();
        let post = match self.goal(v) { Some(g) => { let sea = self.overseas(v.home, g.at); let way = self.way(g.at, sea); self.land(way.along(v.home, 10.)) } None => self.land(toward(v.home, (0., 0.), 9.)) };
        if let Some(f) = near.iter().min_by(|a, b| d(a.at, v.home).total_cmp(&d(b.at, v.home)).then(a.id.cmp(&b.id))) {
            if power(men) * 1.6 >= power(&near) || d(f.at, v.home) < 9. { let free: Vec<Man> = men.iter().filter(|m| !m.fights()).copied().collect(); self.tell(&free, Do::Advance(f.at), 60); } else { self.tell(men, Do::Walk(v.home), 200); }
            return;
        }
        let idle: Vec<Man> = men.iter().filter(|m| m.foe.is_none() && d(m.at, post) > 7.).copied().collect();
        self.tell(&idle, Do::Walk(post), 200);
    }

    /// What it knows to be near a city of theirs: soldiers seen there in the last minute and a half, in infantrymen.
    fn holders(&self, v: &See, city: P) -> f32 { let men: Vec<Man> = v.met.iter().filter(|(m, when)| m.kind.is_land_military() && self.now < when + 1800 && d(m.at, city) < 30.).map(|(m, _)| *m).collect(); power(&men) }

    /// The main army: gather until there are `need`, march to just short of their land, go in together, fight whoever comes and else strike the city;
    /// hold it once taken; go home when it goes badly, and come again with more.
    fn war(&mut self, v: &See, men: &[Man], need: usize) {
        self.army.retain(|id| men.iter().any(|m| m.id == *id));
        let (field, rest): (Vec<Man>, Vec<Man>) = men.iter().partition(|m| self.army.contains(&m.id));
        let Some(goal) = self.goal(v) else {
            // Everything known is taken, or nobody found yet.
            if self.mode == Mode::Hold { self.hold(v, men); } else { self.army.clear(); self.defend(v, men); }
            return;
        };
        let taken = v.homes.iter().any(|h| h.settling && h.kind == BuildingType::TownCenter);
        if taken && self.mode != Mode::Hold { self.mark("took a city"); self.turn(Mode::Hold, "took it"); }
        let sea = self.overseas(v.home, goal.at);
        if sea && v.has(BuildingType::Dockyard) == 0 && !self.wants.iter().any(|(t, _)| matches!(t, Thing::House(BuildingType::Dockyard))) { self.wants.insert(0, (Thing::House(BuildingType::Dockyard), 1)); }
        let may_go = !sea || v.done(BuildingType::Dockyard) > 0; let at_home = v.threats().iter().any(|f| self.mine(f.at));
        let way = self.way(goal.at, sea); let nerve = self.number("nerve", 1.7);
        let meet = match self.hides { Some(p) => p, None => self.before(&way, v.home, self.number("meet", 34.)) };
        if self.mode == Mode::Muster {
            self.defend(v, men);
            let (we, known) = (power(men), self.holders(v, goal.at));
            if men.len() >= need && may_go && !at_home && men.iter().map(Man::fit).sum::<f32>() >= 0.75 * men.len() as f32 && (we > known * 1.2 || men.len() >= need * 2) {
                self.army = men.iter().map(|m| m.id).collect(); self.tries += 1; self.sent = we; self.mark("set out");
                self.turn(Mode::March, &format!("{} go for the city at {:.0},{:.0}, {:.0} tiles on foot; {known:.1} known there", men.len(), goal.at.0, goal.at.1, way.from(v.home)));
            }
            return;
        }
        if field.is_empty() { self.need = need + need / 4 + 1; self.turn(Mode::Muster, "all lost"); return }
        // Those who followed the first come up by themselves.
        let (front, behind): (Vec<Man>, Vec<Man>) = if matches!(self.mode, Mode::Assault | Mode::Hold) { field.iter().partition(|m| way.from(m.at) < 48.) } else { (field.clone(), vec![]) };
        if !behind.is_empty() { self.column(&behind, meet, sea, 200); }
        let foes: Vec<Man> = v.threats().into_iter().filter(|f| front.iter().any(|m| d(m.at, f.at) < 11.)).collect();
        let (we, they) = (power(&front), power(&foes));
        match self.mode {
            Mode::Muster => {}
            Mode::March => {
                let passed = self.now - self.since; let usual = (way.from(v.home) / 2.6 * 1.7) as u64 * 20 + 1200;
                if we < self.sent * 0.45 { self.need = need + need / 4 + 1; self.turn(Mode::Back, &format!("{we:.1} left of {:.1} on the way", self.sent)); return }
                if they > we * 0.2 { self.brawl(&front, &foes); return }
                let most = self.column(&front, meet, sea, 200); let near = front.iter().filter(|m| d(m.at, meet) < 11.).count();
                if most || passed > usual && near * 2 >= front.len() {
                    self.mark("stood before them");
                    let known = self.holders(v, goal.at);
                    if self.waits { } else if known > we * nerve { self.need = (need + need / 3).max(known as usize); self.turn(Mode::Back, &format!("{we:.1} are too few against {known:.1}")); }
                    else { self.mark("went in"); self.turn(Mode::Assault, &format!("{near} of {} there, {we:.1} against {known:.1} known", front.len())); }
                } else if passed > usual * 2 { self.turn(Mode::Back, &format!("only {near} of {} there", front.len())); }
            }
            Mode::Assault => {
                if they > we * nerve && foes.len() >= 3 { self.need = need + need / 4 + 1; self.turn(Mode::Back, &format!("{we:.1} against {they:.1}")); return }
                self.fighting = !foes.is_empty() && they > we * if self.fighting { 0.08 } else { 0.2 };
                let close = front.iter().filter(|m| d(m.at, goal.at) < 15.).count();
                // Whoever comes to stop them first, all of them together; then in one body past the farms to the city, and strike it.
                // hunt=4: so many of them go for the nearest citizen at work right beside the city, whoever mends it.
                let hunters: BTreeSet<EntityId> = { let many = self.number("hunt", 0.) as usize; let at = mid(&front);
                    let mender = v.foes.iter().filter(|f| many > 0 && !self.fighting && f.kind == UnitType::Citizen && d(f.at, goal.at) < 5.5 && close * 3 >= front.len()).min_by(|a, b| d(a.at, at).total_cmp(&d(b.at, at)).then(a.id.cmp(&b.id))).copied();
                    match mender { None => BTreeSet::new(), Some(m) => { let mut near: Vec<Man> = front.clone(); near.sort_by(|a, b| d(a.at, m.at).total_cmp(&d(b.at, m.at)).then(a.id.cmp(&b.id))); near.truncate(many); self.tell(&near, Do::Strike(m.id), 40); near.iter().map(|n| n.id).collect() } } };
                let front: Vec<Man> = if hunters.is_empty() { front } else { front.into_iter().filter(|m| !hunters.contains(&m.id)).collect() };
                if self.fighting { self.brawl(&front, &foes); }
                else if close * 3 < front.len() { self.column(&front, goal.at, sea, 100); }
                else {
                    let (archers, others): (Vec<Man>, Vec<Man>) = front.iter().partition(|m| shoots(m.kind));
                    // Once it has been seen: until then on toward the middle of its land.
                    let strike = if self.known.contains_key(&goal.id) { Do::Strike(goal.id) } else { Do::Walk(goal.at) };
                    if !foes.is_empty() { self.brawl(&archers, &foes); }
                    if !self.tell(&others, strike, 100) && foes.is_empty() { let near = self.land(toward(goal.at, mid(&front), 5.)); let away: Vec<Man> = archers.iter().filter(|m| m.foe.is_none() && d(m.at, near) > 4.).copied().collect(); self.tell(&away, Do::Walk(near), 100); }
                }
            }
            Mode::Hold => { if !taken { self.turn(Mode::Muster, "it has settled, or is lost"); self.army.clear(); } else { self.hold(v, &front); } }
            Mode::Back => {
                let post = self.land(way.along(v.home, 6.)); let there = front.iter().filter(|m| d(m.at, post) < 14.).count();
                if there * 3 >= front.len() * 2 || self.now > self.since + 3600 { self.army.clear(); self.turn(Mode::Muster, "home again"); } else { self.tell(&front, Do::Walk(post), 200); }
            }
        }
        // Those who came later: stay, or follow in a group while it goes well.
        let more = self.number("more", (need as f32 / 2.).max(5.)) as usize;
        if matches!(self.mode, Mode::Assault | Mode::Hold) && rest.len() >= more && !at_home && may_go { self.say(format!("{} more follow", rest.len())); self.army.extend(rest.iter().map(|m| m.id)); } else { self.defend(v, &rest); }
    }
    /// Keep the city just taken: fight whoever comes near it, and stay close.
    fn hold(&mut self, v: &See, men: &[Man]) {
        let Some(city) = v.homes.iter().filter(|h| h.settling && h.kind == BuildingType::TownCenter).map(|h| h.at).next() else { return };
        let foe = v.threats().into_iter().filter(|f| d(f.at, city) < 24.).min_by(|a, b| d(a.at, city).total_cmp(&d(b.at, city)).then(a.id.cmp(&b.id)));
        let free: Vec<Man> = men.iter().filter(|m| !m.fights() && (foe.is_some() || d(m.at, city) > 7.)).copied().collect();
        self.tell(&free, match foe { Some(f) => Do::Advance(f.at), None => Do::Walk(city) }, 60);
    }

    // ---- looking around ----

    /// Scouts look for the rival. Once they are found, one watches the way out of their town and looks in
    /// every two minutes, and any other watches the middle of the way: from beside it, where they see who passes and whoever passes doesn't see them.
    fn explore(&mut self, v: &See, eyes: &[Man]) {
        if eyes.is_empty() { return }
        let sails = v.done(BuildingType::Dockyard) > 0;
        let Some(goal) = self.goal(v) else {
            self.spots.retain(|id, _| eyes.iter().any(|s| s.id == *id));
            for s in eyes {
                if let Some((p, since)) = self.spots.get(&s.id).copied() {
                    let stuck = self.now > since + 60 && !s.moves; if stuck { self.skipped.insert((p.0 as i32, p.1 as i32)); }
                    if !stuck && !self.looked_at(p) { self.tell(&[*s], Do::Walk(p), 400); continue }
                }
                match self.spot(v, s, sails) { Some(p) => { self.spots.insert(s.id, (p, self.now)); self.tell(&[*s], Do::Walk(p), 0); } None => { self.spots.remove(&s.id); } }
            }
            return;
        };
        let sea = self.overseas(v.home, goal.at); if sea && !sails { return } let way = self.way(goal.at, sea);
        for (i, s) in eyes.iter().enumerate() {
            let near = v.threats().into_iter().filter(|f| d(f.at, s.at) < 9.).min_by(|a, b| d(a.at, s.at).total_cmp(&d(b.at, s.at)));
            if let Some(f) = near { let p = self.land(toward(s.at, f.at, -14.)); self.tell(&[*s], Do::Walk(p), 40); continue }
            let looks_in = i == 0 && self.now % 2400 < 500;
            let to = if looks_in { self.land(toward(goal.at, s.at, 12.)) } else { let short = if i == 0 { 44. } else { way.from(v.home) * 0.5 }; let road = self.before(&way, v.home, short); let on = self.before(&way, v.home, short + 9.); self.aside(road, on, 11.) };
            if d(s.at, to) > 3. { self.tell(&[*s], Do::Walk(to), 200); }
        }
    }
    /// Whether it has seen enough of the land about `p` to know that nobody lives there: borders show from far off.
    fn looked_at(&self, p: P) -> bool { OUT.iter().map(|o| (p.0 + o.0 * 14., p.1 + o.1 * 14.)).chain([p]).any(|q| self.rt.has_seen(ME, q.0 as i32, q.1 as i32)) }
    /// Where scout `s` looks next: far from home, where the rival is likeliest to be, but not much out of its way, nor where another scout is looking.
    fn spot(&self, v: &See, s: &Man, sails: bool) -> Option<P> {
        let way = Way::new(self.rt.map(), s.at, sails); let half = self.rt.map().half(); let mut best: Option<(f32, P)> = None;
        for z in (24 - half..half).step_by(44) { for x in (24 - half..half).step_by(44) {
            let Some(p) = self.rt.map().nearest_land(x as f32, z as f32, 14) else { continue };
            if self.skipped.contains(&(p.0 as i32, p.1 as i32)) || d(p, v.home) < 90. || !sails && self.overseas(p, s.at) || self.looked_at(p) || self.spots.iter().any(|(id, (q, _))| *id != s.id && d(*q, p) < 80.) { continue }
            let score = way.from(p) - 1.5 * d(v.home, p).min(256.); if best.is_none_or(|(b, _)| score < b) { best = Some((score, p)); }
        } }
        best.map(|(_, p)| p)
    }
    /// Their soldiers in sight who are off their land.
    fn wave(&self, v: &See) -> Vec<Man> { v.threats().into_iter().filter(|f| !self.theirs(f.at)).collect() }

    // ---- errands ----

    /// Set `many` horsemen apart for an errand of their own (and have the town train them first, then `mix`): them, and the others.
    fn riders(&mut self, v: &See, men: &[Man], many: usize, soldiers: u32, mix: [u32; 4]) -> (Vec<Man>, Vec<Man>) {
        self.apart.retain(|id| men.iter().any(|m| m.id == *id));
        for m in men { if m.kind == UnitType::Cavalry && self.apart.len() < many && !self.army.contains(&m.id) { self.apart.insert(m.id); } }
        if v.done(BuildingType::Stable) > 0 { self.town(soldiers, 45, if self.apart.len() < many { [0, 0, 1, 0] } else { mix }); }
        men.iter().partition(|m| self.apart.contains(&m.id))
    }
    /// Whether those on an errand go home to mend, below `low` of their health until they are well again; and go there.
    fn mend(&mut self, v: &See, men: &[Man], low: f32) -> bool {
        let fit = men.iter().map(Man::fit).sum::<f32>() / men.len().max(1) as f32;
        if fit < low && !self.healing { self.healing = true; self.say(format!("they go home to mend, {} left", men.len())); }
        if fit > 0.85 { self.healing = false; }
        if self.healing { let away = self.goal(v).map_or((0., 0.), |g| g.at); let post = self.land(toward(v.home, away, -6.)); self.tell(men, Do::Walk(post), 300); }
        self.healing
    }

    /// Ride round their soldiers and kill those at work; leave when soldiers come, and go home to mend.
    fn raid(&mut self, v: &See, men: &[Man]) {
        let Some(goal) = self.goal(v) else { self.defend(v, men); return };
        if men.is_empty() || self.mend(v, men, 0.45) { return }
        let at = mid(men);
        let foes = v.threats(); let near: Vec<Man> = foes.iter().filter(|f| men.iter().any(|m| d(m.at, f.at) < if shoots(f.kind) { 8. } else { 6.5 })).copied().collect();
        // A fight only against a few.
        if !near.is_empty() && power(&near) * 2.5 > power(men) {
            if !self.fleeing || self.now > self.until || d(at, self.errand) < 4. {
                let from = mid(&near); let known: Vec<P> = v.met.iter().filter(|(m, when)| m.kind.is_land_military() && self.now < when + 400).map(|(m, _)| m.at).collect();
                let away = |p: P| known.iter().map(|k| d(*k, p)).fold(40f32, f32::min) + if d(p, from) < d(at, from) + 4. { -60. } else { 0. } + if self.overseas(p, at) { -200. } else { 0. };
                self.errand = OUT.iter().map(|o| self.land((at.0 + o.0 * 20., at.1 + o.1 * 20.))).max_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap(); self.until = self.now + 100; self.fleeing = true;
            }
            self.tell(men, Do::Walk(self.errand), 60); return;
        }
        if self.fleeing && self.now < self.until && d(at, self.errand) > 4. { self.tell(men, Do::Walk(self.errand), 60); return }
        self.fleeing = false;
        // Whoever works within sight, or else where they work, away from soldiers and where it hasn't just been.
        let prey = v.foes.iter().filter(|f| !f.kind.is_military() && f.kind != UnitType::Scout && !self.overseas(f.at, at) && d(f.at, at) < 13.).min_by(|a, b| d(a.at, at).total_cmp(&d(b.at, at)).then(a.id.cmp(&b.id)));
        if let Some(prey) = prey { self.mark("raided"); let free: Vec<Man> = men.iter().filter(|m| !m.fights()).copied().collect(); if near.is_empty() { self.tell(&free, Do::Advance(prey.at), 40); } else { self.tell(&free, Do::Strike(prey.id), 40); } return }
        let soldiers: Vec<P> = v.met.iter().filter(|(m, when)| m.kind.is_land_military() && self.now < when + 300).map(|(m, _)| m.at).collect();
        let now = self.now; let score = |h: &House| d(h.at, at) + if soldiers.iter().any(|s| d(*s, h.at) < 12.) { 60. } else { 0. } + if self.been.get(&h.id).is_some_and(|when| now < when + 800) { 90. } else { 0. };
        let place = v.houses.iter().filter(|h| h.done && matches!(h.kind, BuildingType::Farm | BuildingType::LumberCamp | BuildingType::Mine | BuildingType::OilWell) && !self.overseas(h.at, at)).min_by(|a, b| score(a).total_cmp(&score(b)).then(a.id.cmp(&b.id))).cloned();
        match place {
            Some(h) if d(h.at, at) < 4. => { self.been.insert(h.id, now); }
            Some(h) => { self.tell(men, Do::Walk(h.at), 100); }
            // Nothing seen yet: round the town to look.
            None => { let round = [(20., 0.), (0., 20.), (-20., 0.), (0., -20.)][(self.now / 300 % 4) as usize]; let p = self.land((goal.at.0 + round.0, goal.at.1 + round.1)); self.tell(men, Do::Walk(p), 100); }
        }
    }

    /// Shoot from the saddle and ride off before anyone gets close.
    fn kite(&mut self, v: &See, men: &[Man]) {
        let Some(goal) = self.goal(v) else { self.defend(v, men); return };
        if men.is_empty() || self.mend(v, men, 0.4) { return }
        let at = mid(men); let foes = v.threats(); let gap = |f: &Man| men.iter().map(|m| d(m.at, f.at)).fold(99f32, f32::min);
        let close = foes.iter().filter(|f| !shoots(f.kind) && !engine(f.kind) && gap(f) < if rides(f.kind) { 5. } else { 3.2 }).min_by(|a, b| gap(a).total_cmp(&gap(b)));
        if let (Some(close), true) = (close, self.now >= self.until) { self.errand = self.land(toward(at, close.at, -9.)); if self.overseas(self.errand, at) { self.errand = self.land(toward(at, v.home, 9.)); } self.until = self.now + 30; }
        if self.now < self.until { self.tell(men, Do::Walk(self.errand), 60); return }
        let prey = foes.iter().chain(v.foes.iter().filter(|f| f.kind == UnitType::Citizen)).filter(|f| gap(f) < 14. && !self.overseas(f.at, at)).min_by(|a, b| (gap(a) + a.fit() * 2.).total_cmp(&(gap(b) + b.fit() * 2.)).then(a.id.cmp(&b.id)));
        match prey { Some(f) => { self.mark("shot"); self.tell(men, Do::Strike(f.id), 60); } None => { self.tell(men, Do::Advance(goal.at), 100); } }
    }

    /// Show themselves at their town until some of them come after them, and ride home before these, never far ahead of the first.
    fn lead(&mut self, v: &See, men: &[Man]) {
        let Some(goal) = self.goal(v) else { self.defend(v, men); return };
        if men.is_empty() { self.leading = false; return }
        if self.overseas(v.home, goal.at) { self.defend(v, men); return }
        let at = mid(men); let back = self.way(v.home, false); let foes = v.threats(); let gap = |f: &Man| men.iter().map(|m| d(m.at, f.at)).fold(99f32, f32::min);
        let after = foes.iter().filter(|f| gap(f) < 24.).count(); let closest = foes.iter().map(gap).fold(99f32, f32::min);
        if self.leading {
            if after > 0 { self.quiet = self.now; }
            // Home, where everyone turns on them; or nobody follows any more.
            if back.from(at) < 16. { if self.now > self.quiet + 300 { self.leading = false; let n = self.killed() - self.kills; self.say(format!("nobody follows any more, {n} of theirs dead since")); } self.defend(v, men); return }
            if self.now > self.quiet + 200 { self.leading = false; self.say("they have given up"); return }
            if closest < 8.5 { let p = self.land(back.along(at, 10.)); self.tell(men, Do::Walk(p), 30); } else if closest > 12. && men.iter().any(|m| m.moves) { self.tell(men, Do::Halt, 20); }
            return;
        }
        if self.mend(v, men, 0.5) { return }
        if self.mode != Mode::Muster { self.defend(v, men); return }
        let (near, fit) = (foes.iter().filter(|f| gap(f) < 10. && self.theirs(f.at)).count(), men.iter().map(Man::fit).sum::<f32>() / men.len() as f32);
        if near >= self.number("pull", 3.) as usize || near > 0 && fit < 0.8 { self.leading = true; self.quiet = self.now; self.kills = self.killed(); self.mark("they follow"); self.say(format!("{after} of theirs near, home with them")); return }
        let p = self.land(toward(goal.at, at, 8.)); self.tell(men, Do::Walk(p), 100);
    }
    /// One who shows himself to their army on its way and leads it off, round and round out there, never far ahead of the first. Whether they follow.
    fn decoy(&mut self, v: &See, men: &[Man]) -> bool {
        let Some(goal) = self.goal(v) else { return false }; if men.is_empty() || self.overseas(v.home, goal.at) { return false }
        let at = mid(men); let way = self.way(goal.at, false); let all = way.from(v.home);
        let out = self.wave(v); let gap = |f: &Man| men.iter().map(|m| d(m.at, f.at)).fold(99f32, f32::min);
        let first = out.iter().filter(|f| gap(f) < 26. && !self.mine(f.at)).min_by(|a, b| gap(a).total_cmp(&gap(b)).then(a.id.cmp(&b.id))).copied();
        let Some(first) = first else {
            // Nobody there: wait on their way, some way before our town.
            if self.now > self.quiet + 160 { self.leading = false; }
            if !self.leading { let post = self.before(&way, v.home, all - (all * 0.45).min(90.)); if d(at, post) > 4. { self.tell(men, Do::Walk(post), 200); } }
            return self.leading;
        };
        self.quiet = self.now;
        // Round a wide ring about the middle of the way, from the corner furthest from them on.
        let from = mid(&out);
        if self.ring.is_empty() { let centre = way.along(v.home, all * 0.5); self.ring = OUT.iter().map(|o| self.land((centre.0 + o.0 * 75., centre.1 + o.1 * 75.))).filter(|p| !self.overseas(*p, at) && !self.theirs(*p) && !self.mine(*p)).collect(); }
        if self.ring.is_empty() { return true }
        if !self.leading {
            self.leading = true; self.tries += 1; self.mark("led them off"); self.say(format!("{} of theirs come: they are led off", out.len()));
            self.corner = (0..self.ring.len()).max_by(|a, b| { let far = |i: usize| d(self.ring[i], from) - 0.5 * d(self.ring[i], at); far(*a).total_cmp(&far(*b)) }).unwrap_or(0);
        }
        if d(at, self.ring[self.corner % self.ring.len()]) < 14. { self.corner += 1; }
        // Close enough for them to see him until most of them run after him; from then on well out of their reach.
        let group: Vec<&Man> = out.iter().filter(|f| gap(f) < 26.).collect(); let after = group.iter().filter(|f| f.foe.is_some_and(|t| men.iter().any(|m| m.id == t))).count();
        let (close, far) = if after * 5 >= group.len() * 3 { (10., 14.) } else { (6., 7.5) }; let near = gap(&first);
        let to = self.ring[self.corner % self.ring.len()]; let on = self.way(to, false);
        if near < close { let p = self.land(on.along(at, 12.)); self.tell(men, Do::Walk(p), 30); } else if near > far { let p = self.land(toward(at, first.at, near - close - 1.)); self.tell(men, Do::Walk(p), 30); } else if men.iter().any(|m| m.moves) { self.tell(men, Do::Halt, 20); }
        true
    }
    /// Soldiers of the opponents' who have died: a person counts those that fall before their own.
    fn killed(&self) -> u32 { self.lost.iter().filter(|(p, _)| **p != 1).map(|(_, l)| l.soldiers).sum() }

    /// Engines strike the nearest building from as far as they reach; the guards stand by them and meet whoever comes.
    fn siege(&mut self, v: &See, engines: &[Man], guards: &[Man], need: usize) {
        let all: Vec<Man> = guards.iter().chain(engines).copied().collect();
        let Some(goal) = self.goal(v) else { self.defend(v, &all); return };
        let taken = v.homes.iter().any(|h| h.settling && h.kind == BuildingType::TownCenter);
        if taken { self.mark("took a city"); self.hold(v, &all); return }
        let many = self.number("engines", 4.) as usize; let sea = self.overseas(v.home, goal.at); let way = self.way(goal.at, sea);
        if self.mode == Mode::Muster { if engines.len() >= many && guards.len() >= need && !v.threats().iter().any(|f| self.mine(f.at)) { self.mark("set out"); self.tries += 1; self.army = all.iter().map(|m| m.id).collect(); self.turn(Mode::March, &format!("{} engines and {} guards", engines.len(), guards.len())); } else { self.defend(v, &all); return } }
        let (engines, home): (Vec<Man>, Vec<Man>) = engines.iter().partition(|m| self.army.contains(&m.id)); let (guards, rest): (Vec<Man>, Vec<Man>) = guards.iter().partition(|m| self.army.contains(&m.id));
        self.defend(v, &rest); self.defend(v, &home);
        if engines.is_empty() { self.army.clear(); self.turn(Mode::Muster, "no engines left"); return }
        let field: Vec<Man> = guards.iter().chain(&engines).copied().collect(); let at = mid(&engines); let meet = self.before(&way, v.home, 40.);
        let foes: Vec<Man> = v.threats().into_iter().filter(|f| d(f.at, at) < 15.).collect();
        if self.mode == Mode::March {
            if !foes.is_empty() { self.brawl(&guards, &foes); return }
            if self.column(&field, meet, sea, 300) { self.mark("went in"); self.turn(Mode::Assault, "in front of their land"); }
            return;
        }
        if !foes.is_empty() { self.brawl(&guards, &foes); }
        else { let away: Vec<Man> = guards.iter().filter(|m| d(m.at, at) > 5.).copied().collect(); if self.tell(&away, Do::Walk(toward(at, goal.at, 3.)), 100) { return } }
        // What shoots first, then what is nearest; the city itself once few are left to stop it.
        let reach = engines.iter().map(|m| if m.kind == UnitType::Trebuchet { 11. } else { 7. }).fold(7f32, f32::min);
        let mark = v.houses.iter().filter(|h| !h.kind.is_wall() && !h.kind.is_wonder()).min_by(|a, b| { let f = |h: &House| d(h.at, at) - reach - if matches!(h.kind, BuildingType::Castle) { 12. } else if h.id == goal.id { 14. } else { 0. }; f(a).total_cmp(&f(b)).then(a.id.cmp(&b.id)) });
        match mark { Some(h) => { let id = h.id; self.tell(&engines, Do::Strike(id), 200); } None => { self.tell(&engines, Do::Advance(goal.at), 200); } }
    }

    /// A few fast ones who show themselves on the far side of the town and lead whoever comes away from it. Whether most of their soldiers follow.
    fn tease(&mut self, v: &See, men: &[Man], from: P) -> bool {
        let Some(goal) = self.goal(v) else { self.defend(v, men); return false };
        if men.is_empty() { return false }
        let at = mid(men); let stage = self.land(toward(goal.at, from, -17.)); let foes = v.threats();
        let near: Vec<Man> = foes.iter().filter(|f| men.iter().any(|m| d(m.at, f.at) < if shoots(f.kind) { 9. } else { 7. })).copied().collect();
        if !near.is_empty() && self.now >= self.until {
            let good = |p: P| foes.iter().map(|f| d(f.at, p)).fold(25f32, f32::min) + (d(p, goal.at) - 18.).min(0.) * 2. + if d(p, goal.at) > 30. { -4. } else { 0. } + if self.overseas(p, at) { -200. } else { 0. };
            self.errand = OUT.iter().map(|o| self.land((at.0 + o.0 * 13., at.1 + o.1 * 13.))).max_by(|a, b| good(*a).total_cmp(&good(*b))).unwrap(); self.until = self.now + 40;
        } else if near.is_empty() && self.now >= self.until { self.errand = stage; }
        let goes = self.errand; self.tell(men, Do::Walk(goes), 60);
        // As far as it sees: more of them out here than about the town.
        let (out, about) = (foes.iter().filter(|f| d(f.at, at) < 16.).count(), v.met.iter().filter(|(m, when)| m.kind.is_land_military() && self.now < when + 1200 && d(m.at, goal.at) < 14.).count());
        out >= 2 && out > about
    }

    /// At home behind what shoots: in the castle when they come in numbers, and out when they are few again.
    fn shelter(&mut self, v: &See, men: &[Man]) {
        let near: Vec<Man> = v.threats().into_iter().filter(|f| d(f.at, v.home) < 34.).collect(); let (they, we) = (power(&near), power(men));
        self.peak = if near.is_empty() { self.peak * 0.995 } else { self.peak.max(they) };
        if self.peak >= 4. && they <= self.peak * 0.3 && !self.broken { self.broken = true; self.mark("their attack broke"); self.say(format!("their attack broke: {they:.1} of {:.1} left", self.peak)); }
        let castle = v.homes.iter().find(|h| h.kind == BuildingType::Castle && h.done && !h.settling).cloned();
        if let Some(c) = castle {
            let inside = v.men.iter().filter(|m| m.inside && m.kind.is_land_military()).count();
            if they > 0.6 * we && inside < 10 {
                let ids: Vec<EntityId> = men.iter().filter(|m| shoots(m.kind) || they > we).take(10 - inside).map(|m| m.id).collect();
                if !ids.is_empty() && self.now % 100 < HALF { self.give(GameCommand::Garrison { entities: ids, building: c.id }); return }
            } else if they < 0.3 * we.max(inside as f32) && inside > 0 && near.iter().all(|f| d(f.at, c.at) > 9.) { self.give(GameCommand::Ungarrison { building: c.id }); return }
        }
        self.defend(v, men);
    }

    /// Ships lie in the water on their way over and shoot whoever rows; with nobody there, they shoot up what stands by the shore.
    fn cruise(&mut self, v: &See, ships: &[Man]) {
        let Some(goal) = self.goal(v) else { return }; if ships.is_empty() { return }
        let at = mid(ships); let wet = |p: P| self.rt.map().on_map(p.0, p.1) && !self.rt.map().is_land(p.0, p.1);
        let far = d(v.home, goal.at); let way: Vec<P> = (0..far as i32).map(|i| toward(v.home, goal.at, i as f32)).filter(|p| wet(*p)).collect();
        let post = way.get(way.len() / 2).copied().and_then(|p| self.rt.map().nearest_for(Domain::Sea, p.0, p.1, 6)).unwrap_or(at);
        if self.first.get("ships ready").is_none() { self.mark("ships ready"); let ids = ships.iter().map(|m| m.id).collect(); self.give(GameCommand::SetStance { entities: ids, stance: Stance::Aggressive }); return }
        let gap = |f: &Man| ships.iter().map(|m| d(m.at, f.at)).fold(99f32, f32::min);
        let boats = v.foes.iter().filter(|f| wet(f.at) && gap(f) < 16.).min_by(|a, b| (gap(a) - if ship(a.kind) { 3. } else { 0. }).total_cmp(&(gap(b) - if ship(b.kind) { 3. } else { 0. })).then(a.id.cmp(&b.id)));
        if let Some(f) = boats { self.mark("met boats"); let id = f.id; self.tell(ships, Do::Strike(id), 100); return }
        // By the shore: whatever their guns reach from the water.
        let shore = |h: &House| (-7..=7).step_by(2).any(|dz| (-7..=7).step_by(2).any(|dx| wet((h.at.0 + dx as f32, h.at.1 + dz as f32))));
        let mark = v.houses.iter().filter(|h| !h.kind.is_wall() && !h.kind.is_wonder() && h.kind != BuildingType::TownCenter && shore(h)).min_by(|a, b| { let f = |h: &House| d(h.at, at) - if h.kind == BuildingType::Dockyard { 40. } else { 0. }; f(a).total_cmp(&f(b)).then(a.id.cmp(&b.id)) });
        match mark { Some(h) if self.number("shore", 1.) > 0. => { self.mark("shelled the shore"); let id = h.id; self.tell(ships, Do::Strike(id), 300); } _ => { self.tell(ships, Do::Walk(post), 400); } }
    }

    // ---- the plans ----

    fn act(&mut self, v: &See) {
        self.ready = (self.ready + 1.).min(3.);
        let mut men = v.soldiers(); let plan = self.plan.clone();
        if !self.started { self.started = true; self.open(); }
        let mut eyes: Vec<Man> = v.men.iter().filter(|m| m.kind == UnitType::Scout && !m.inside).copied().collect();
        // Without a scout the first soldier goes and looks.
        if eyes.is_empty() && self.goal(v).is_none() && self.number("eyes", 1.) > 0. && !men.is_empty() { eyes.push(men.remove(0)); }
        // One of the scouts may have an errand of his own.
        let bait: Vec<Man> = if plan == "decoy" { if self.number("riders", 0.) > 0. { men.iter().filter(|m| m.kind == UnitType::Cavalry).take(1).copied().collect() } else { eyes.iter().skip(1).take(1).copied().collect() } } else { vec![] };
        eyes.retain(|s| !bait.iter().any(|b| b.id == s.id)); men.retain(|m| !bait.iter().any(|b| b.id == m.id));
        self.explore(v, &eyes);
        let need = self.need;
        match plan.as_str() {
            // The first soldiers go at once, and those who follow after them.
            "rush" => { self.war(v, &men, need); if self.tries > 0 && self.now > minutes(self.number("grow", 9.)) && !self.broken { self.broken = true; self.rt.lab_steward(ME, |p| { p.work_share = 42; p.last_age = 8; p.improves = true; p.scouts = 1; }); self.town(14, 45, [3, 2, 1, 0]); } }
            // The usual army of its town, all together, once there are `need`.
            "army" => self.war(v, &men, need),
            // Horsemen at their fields while the army grows.
            "raid" => {
                let many = self.number("riders", 5.) as usize; let grown = self.now > minutes(self.number("grow", 9.));
                let (raiders, rest) = self.riders(v, &men, many, if grown { 16 } else { many as u32 + 3 }, if grown { [3, 2, 2, 0] } else { [1, 0, 0, 0] });
                if raiders.len() * 5 >= many * 4 && !self.broken { self.broken = true; self.mark("raiders set out"); self.say(format!("{} raiders set out", raiders.len())); }
                // leave=20: they stay at home from minute 20 on, to see what becomes of those they raided. until=2: from when no more than two citizens are left
                // there (which a player couldn't know).
                if self.broken && self.opt.contains_key("until") && self.now < minutes(self.number("leave", 999.)) {
                    let left = self.rt.get_snapshot().unwrap().entities.iter().filter(|e| e.owner == Some(PlayerId(2)) && e.entity_type == EntityType::Unit(UnitType::Citizen)).count();
                    if left as f32 <= self.number("until", 0.) { self.say(format!("{left} of its citizens are left: the raiders go home")); self.mark("raiders left"); self.opt.insert("leave".into(), self.now as f32 / 1200.); }
                }
                if self.broken && self.now < minutes(self.number("leave", 999.)) { self.raid(v, &raiders); } else { self.defend(v, &raiders); }
                self.war(v, &rest, if self.number("finish", 1.) > 0. { need } else { 999 });
            }
            // Mounted archers who shoot and ride off.
            "kite" => {
                let (riders, rest): (Vec<Man>, Vec<Man>) = men.iter().partition(|m| m.kind == UnitType::MountedArcher);
                if v.done(BuildingType::Stable) > 0 { self.town(16, 45, if riders.len() < 8 { [0, 0, 0, 1] } else { [2, 0, 0, 3] }); }
                if riders.len() >= self.number("riders", 6.) as usize && !self.broken { self.broken = true; self.mark("riders set out"); self.say(format!("{} mounted archers set out", riders.len())); }
                if riders.len() < 2 { self.broken = false; }
                if self.broken { self.kite(v, &riders); } else { self.defend(v, &riders); } self.war(v, &rest, need);
            }
            // One or two horsemen draw their army off while ours, on the other side, goes in.
            "lure" => {
                let many = self.number("riders", 2.) as usize; let (bait, rest) = self.riders(v, &men, many, need as u32 + 4, [3, 1, 1, 0]);
                self.waits = self.mode == Mode::March && !bait.is_empty() && !self.broken;
                let before = self.mode; self.war(v, &rest, need); if self.mode == Mode::March && before != Mode::March { self.broken = false; self.quiet = 0; }
                let ours = if self.army.is_empty() { v.home } else { mid(&rest.iter().filter(|m| self.army.contains(&m.id)).copied().collect::<Vec<_>>()) };
                let Some(g) = self.goal(v) else { self.defend(v, &bait); return self.shop(v) };
                // Once ours stand before their land.
                if self.mode == Mode::March && d(ours, g.at) < 45. && self.quiet == 0 { self.quiet = self.now; }
                let stood = self.mode == Mode::March && self.quiet > 0;
                if stood || self.mode == Mode::Assault { let off = self.tease(v, &bait, ours); if off && stood && !self.broken { self.broken = true; self.mark("lured"); self.say("they follow the lure"); } if stood && self.now > self.quiet + 1200 { self.broken = true; } }
                else if self.mode == Mode::March { let aside = self.land(toward(g.at, ours, -36.)); self.tell(&bait, Do::Walk(aside), 200); }
                else { self.defend(v, &bait); }
            }
            // Two horsemen lead whoever comes after them home to where everyone waits; once that has cost them, all go.
            "lead" => {
                let many = self.number("riders", 2.) as usize; let (bait, rest) = self.riders(v, &men, many, 14, [3, 3, 1, 0]);
                let enough = self.killed() >= self.number("kills", 6.) as u32 + self.peak as u32;
                if enough && !self.leading && self.mode == Mode::Muster && !self.broken { self.broken = true; self.say(format!("{} of theirs are dead: all go", self.killed())); }
                let before = self.mode; self.war(v, &rest, if self.broken { need } else { 999 });
                if self.mode == Mode::Muster && before != Mode::Muster { self.broken = false; self.peak = self.killed() as f32; }
                self.lead(v, &bait);
            }
            // Wait at home until a wave of theirs has died there, and go for their town at once with everyone.
            "counter" => {
                if self.mode == Mode::Muster {
                    let here = v.threats().iter().filter(|f| d(f.at, v.home) < 45.).count();
                    if here >= 3 && self.leading == false { self.leading = true; self.kills = self.killed(); self.say(format!("{here} of theirs are here")); }
                    if self.leading && here == 0 { self.leading = false; let n = self.killed() - self.kills; self.say(format!("{n} of theirs died here")); if n >= 4 { self.broken = true; self.quiet = self.now; self.mark("beat their wave"); } }
                    if self.broken && self.now > self.quiet + 1200 { self.broken = false; }
                }
                self.war(v, &men, if self.broken { need } else { 999 }); if self.mode != Mode::Muster { self.broken = false; }
            }
            // Behind a castle and walls until their army has broken itself, then out with all.
            "turtle" => {
                if v.age >= 3 && self.town.0 != 13 { self.town(13, 40, [2, 3, 1, 0]); }
                if self.mode == Mode::Muster && !self.broken { self.shelter(v, &men); } else { self.war(v, &men, 6.max(need / 2)); if self.mode == Mode::Muster && self.now > self.since + 1200 { self.broken = false; self.peak = 0.; } }
            }
            // No soldiers until `calm` minutes, then twice the army.
            "boom" => {
                if self.now >= minutes(self.number("calm", 13.)) { self.town(need as u32, 65, [3, 2, 2, 1]); }
                self.war(v, &men, need);
            }
            // Engines that outreach whatever shoots, and a few guards.
            "siege" => { let (engines, guards): (Vec<Man>, Vec<Man>) = men.iter().partition(|m| engine(m.kind)); self.siege(v, &engines, &guards, need); }
            // Three at a time, one lot after another.
            "trickle" => {
                let lot = self.number("lot", 3.) as usize; let every = (self.number("every", 40.) * 20.) as u64;
                self.army.retain(|id| men.iter().any(|m| m.id == *id)); let (out, home): (Vec<Man>, Vec<Man>) = men.iter().partition(|m| self.army.contains(&m.id));
                if let (Some(g), true) = (self.goal(v), home.len() >= lot && self.now >= self.until) { self.until = self.now + every; self.tries += 1; self.mark("set out"); for m in home.iter().take(lot) { self.army.insert(m.id); } let lot: Vec<Man> = home.iter().take(lot).copied().collect(); self.tell(&lot, Do::Advance(g.at), 0); }
                if let Some(g) = self.goal(v) { let idle: Vec<Man> = out.iter().filter(|m| m.foe.is_none()).copied().collect(); self.tell(&idle, Do::Advance(g.at), 200); } self.defend(v, &home);
            }
            // Warships at the crossing.
            "ships" => {
                let ships: Vec<Man> = v.men.iter().filter(|m| ship(m.kind)).copied().collect(); let many = self.number("ships", 3.) as usize;
                if ships.len() >= many || self.first.contains_key("ships ready") { self.cruise(v, &ships); } self.war(v, &men, if self.number("finish", 0.) > 0. { need } else { 999 });
            }
            // A few horsemen on their land, always somewhere else, so that their army never sets out.
            "block" => {
                let many = self.number("riders", 3.) as usize; let (few, rest) = self.riders(v, &men, many, 12, [3, 2, 2, 1]);
                if few.len() >= many && !self.broken { self.broken = true; self.mark("riders set out"); }
                if !self.broken || few.is_empty() { self.defend(v, &few); } else if !self.mend(v, &few, 0.4) { let from = v.home; self.tease(v, &few, from); }
                self.war(v, &rest, if self.number("finish", 0.) > 0. { need } else { 999 });
            }
            // When their army is on its way, a few horsemen at their town center call it home again (and those at home fall on it as it turns).
            "recall" => {
                let many = self.number("riders", 4.) as usize; let (few, rest) = self.riders(v, &men, many, 12, [3, 2, 2, 1]);
                let Some(g) = self.goal(v) else { self.defend(v, &few); self.war(v, &rest, 999); return self.shop(v) };
                let way = self.way(g.at, false); let out: Vec<Man> = self.wave(v).into_iter().filter(|f| way.from(f.at) > 60.).collect();
                if few.len() < many.min(2) || self.overseas(v.home, g.at) { self.defend(v, &few); }
                else {
                    let road = self.before(&way, v.home, 50.); let aside = self.aside(g.at, road, 42.);
                    if out.len() >= 3 && self.now > self.until + 600 && !self.healing { self.until = self.now + 700; self.quiet = self.now; self.tries += 1; self.mark("called them home"); self.say(format!("{} of theirs are on their way: {} ride for their town center", out.len(), few.len())); }
                    if self.now < self.until { let p = self.land(toward(g.at, aside, 6.)); if few.iter().any(|m| d(m.at, g.at) > 13.) { self.tell(&few, Do::Walk(p), 60); } else { self.tell(&few, Do::Advance(p), 60); } }
                    else if !self.mend(v, &few, 0.5) { self.tell(&few, Do::Walk(aside), 200); }
                }
                let near: Vec<Man> = out.into_iter().filter(|f| d(f.at, v.home) < 80.).collect();
                if self.tries > 0 && self.now < self.quiet + 1800 && !near.is_empty() && power(&rest) > power(&near) * 0.8 && self.mode == Mode::Muster { self.brawl(&rest, &near); } else { self.war(v, &rest, if self.number("finish", 0.) > 0. { need } else { 999 }); }
            }
            // The army waits beside the way, and takes the capital while theirs is out.
            "backdoor" => {
                if let Some(g) = self.goal(v) {
                    if self.hides.is_none() && self.mode == Mode::March { let sea = self.overseas(v.home, g.at); let way = self.way(g.at, sea); let road = self.before(&way, v.home, 50.); self.hides = Some(self.aside(g.at, road, 46.)); }
                    let out = self.wave(v); if out.len() >= 4 && out.iter().any(|f| d(f.at, g.at) > 40.) && !self.broken { self.mark("saw their army out"); self.say(format!("{} of theirs are out", out.len())); self.broken = true; }
                }
                self.waits = !self.broken; self.war(v, &men, need); if self.mode == Mode::Muster { self.broken = false; self.hides = None; }
            }
            // One scout leads their army off whenever it is on its way; with finish=1 the others take their capital meanwhile.
            "decoy" => {
                let led = self.decoy(v, &bait); let sent = self.mode != Mode::Muster;
                self.war(v, &men, if self.number("finish", 0.) > 0. && (led && self.now > self.since + 200 || sent) { need } else { 999 });
            }
            // As for the raids and the lures, but everyone stays at home: what those are compared with.
            "guard" => { let many = self.number("riders", 4.) as usize; let (few, rest) = self.riders(v, &men, many, 12, [3, 2, 2, 1]); self.defend(v, &few); self.war(v, &rest, 999); }
            // Nobody but a few guards: how long until it is over?
            "weak" => self.defend(v, &men),
            _ => self.war(v, &men, need),
        }
        if self.log > 0 && self.now % 100 == 0 { self.pull(v); }
        self.shop(v);
    }
    /// A place `far` tiles from `from`, square to the way from there to `to`, on whichever side there is land in reach.
    fn aside(&self, from: P, to: P, far: f32) -> P {
        let len = d(from, to).max(1.); let side = ((to.1 - from.1) / len, (from.0 - to.0) / len);
        let [a, b] = [far, -far].map(|f| self.land((from.0 + side.0 * f, from.1 + side.1 * f)));
        if self.overseas(a, from) || self.theirs(a) { b } else { a }
    }

    /// What it tells its town at the start.
    fn open(&mut self) {
        let need = |usual: f32, game: &Self| game.number("need", usual) as usize;
        let stable = || vec![(Thing::House(BuildingType::Barracks), 1), (Thing::House(BuildingType::Library), 1), (Thing::Tech("military_1"), 1), (Thing::House(BuildingType::Stable), 1)];
        match self.plan.as_str() {
            "rush" => { self.need = need(8., self); let hands = self.number("hands", 8.) as u32; self.rt.lab_steward(ME, |p| { p.citizens = hands; p.barracks_lead = 2; p.work_share = 1; p.last_age = 1; p.improves = false; p.expands = false; p.scouts = 1; p.breather = 0; p.whim = 0; }); self.town(3 * self.need as u32, 45, [1, 0, 0, 0]); }
            "raid" | "kite" => { self.need = need(14., self); self.rt.lab_steward(ME, |p| { p.scouts = 1; p.expands = false; p.breather = 40; }); self.town(3, 40, [1, 0, 0, 0]); self.wants = stable(); }
            "lure" | "block" | "recall" | "lead" | "guard" => { self.need = need(if self.plan == "lead" { 10. } else { 14. }, self); self.rt.lab_steward(ME, |p| { p.scouts = 1; p.breather = 40; }); self.town(4, 40, [1, 0, 0, 0]); self.wants = stable(); }
            "turtle" => { self.need = need(12., self); self.town(12, 40, [2, 3, 0, 0]); self.wants = vec![(Thing::House(BuildingType::Barracks), 1), (Thing::House(BuildingType::Castle), 1), (Thing::House(BuildingType::Castle), 2), (Thing::Wall, 8)]; }
            "boom" => { self.need = need(30., self); self.rt.lab_steward(ME, |p| { p.breather = 40; }); self.town(1, 0, [3, 2, 2, 1]); }
            "siege" => {
                self.need = need(6., self); let kind = if self.number("trebuchets", 0.) > 0. { UnitType::Trebuchet } else { UnitType::Catapult }; let many = self.number("engines", 4.) as usize; self.rt.lab_steward(ME, |p| { p.besieges = false; });
                self.wants = vec![(Thing::House(BuildingType::Barracks), 1), (Thing::House(BuildingType::Library), 1), (Thing::Tech("military_1"), 1), (Thing::Tech("military_2"), 1), (Thing::House(BuildingType::SiegeFactory), 1), (Thing::Unit(kind), many)];
            }
            "ships" => { self.need = need(14., self); let many = self.number("ships", 3.) as usize; self.wants = vec![(Thing::House(BuildingType::Barracks), 1), (Thing::House(BuildingType::Dockyard), 1), (Thing::Unit(UnitType::FishingBoat), 4), (Thing::Unit(UnitType::Warship), many)]; }
            "weak" => { let n = self.number("guards", 2.) as u32; self.rt.lab_steward(ME, |p| { p.fortifies = false; }); self.town(n, 6, [3, 2, 1, 1]); }
            "counter" => { self.need = need(5., self); }
            "decoy" => { self.need = need(8., self); self.wants = vec![(Thing::House(BuildingType::Barracks), 1), (Thing::Unit(UnitType::Scout), 2)]; if self.number("riders", 0.) > 0. { self.wants = stable(); } }
            _ => { self.need = need(if self.plan == "backdoor" { 10. } else { 14. }, self); }
        }
        // An Easy town keeps five soldiers at most, so a plan that left it at that never set out. A person trains as many there as the other plans tell it to.
        if matches!(self.plan.as_str(), "army" | "counter") { self.rt.lab_steward(ME, |p| if p.army_share < 24 { p.soldiers = 14; p.army_share = 45; }); }
        // A person can train riders whatever their opponent does (the town is run by a computer of the same level, and an Easy one never rides: told to train
        // horsemen only, it trained nobody and stopped growing).
        if self.wants.iter().any(|(t, _)| matches!(t, Thing::House(BuildingType::Stable))) { self.rt.lab_steward(ME, |p| { p.rides = true; }); }
        // Where everyone has land of their own, a dockyard right after the barracks: anyone who picks such a map knows that much.
        if matches!(self.rt.map().kind(), MapKind::Islands | MapKind::EastWest | MapKind::NorthSouth) && !matches!(self.plan.as_str(), "weak" | "boom" | "turtle") && !self.wants.iter().any(|(t, _)| matches!(t, Thing::House(BuildingType::Dockyard))) {
            if self.wants.is_empty() { self.wants.push((Thing::House(BuildingType::Barracks), 1)); } self.wants.insert(1, (Thing::House(BuildingType::Dockyard), 1));
        }
        // Whatever the plan, how the town is run: cities= in a match won by land, wonders=, work= (citizens, in percent of its people).
        let [cities, wonders, work] = ["cities", "wonders", "work"].map(|key| self.opt.get(key).map(|n| *n as u32));
        self.rt.lab_steward(ME, |p| { if let Some(n) = cities { p.land_cities = n; p.expands = true; } if let Some(n) = wonders { p.wonders = n; } if let Some(n) = work { p.work_share = n; } });
    }

    // ---- the reckoning: this sees everything, and tells the plan nothing ----

    fn count(&mut self) {
        let s = self.rt.get_snapshot().unwrap(); let mut roll = BTreeMap::new();
        for e in &s.entities {
            let Some(owner) = e.owner else { continue }; if matches!(e.entity_type, EntityType::ResourceNode(_)) { continue }
            let worth = match self.roll.get(&e.id) { Some((.., w, _)) if self.now % 1200 > HALF => *w, _ => match e.entity_type { EntityType::Building(b) => self.rt.building_def(b).map_or(0, |def| def.cost.total()), _ => self.rt.lab_price(e.id) } };
            roll.insert(e.id, (owner.0, e.entity_type, worth, e.construction.is_none()));
        }
        for (id, (owner, kind, worth, _)) in &self.roll {
            let l = self.lost.entry(*owner).or_default();
            match (roll.get(id), kind) {
                (None, EntityType::Unit(u)) if u.is_military() => { l.soldiers += 1; l.worth += worth; }
                (None, EntityType::Unit(UnitType::Citizen)) => { l.citizens += 1; l.worth += worth; }
                (None, EntityType::Unit(_)) => { l.others += 1; l.worth += worth; }
                (None, EntityType::Building(_)) => { l.houses += 1; l.worth += worth; }
                (Some((now, ..)), EntityType::Building(b)) if now != owner => { if *b == BuildingType::TownCenter { l.cities += 1; } l.houses += 1; l.worth += worth; }
                _ => {}
            }
        }
        for (owner, kind, ..) in roll.iter().filter(|(id, _)| !self.roll.contains_key(id)).map(|(_, r)| r) { if matches!(kind, EntityType::Unit(u) if u.is_military()) { self.lost.entry(*owner).or_default().had += 1; } }
        self.roll = roll;
    }
    /// The waves that reach a city of player 1's: a line for each once it is over (WAVE), and every two seconds of a fight at a town center, whose ever
    /// it is, what everyone there is doing (FIGHT, with log=1).
    fn assaults(&mut self, last: bool) {
        let s = self.rt.get_snapshot().unwrap(); let at = |e: &EntitySnapshot| (e.position[0], e.position[2]);
        let cities: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter) && e.construction.is_none()).collect();
        let army: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| matches!(e.entity_type, EntityType::Unit(u) if u.is_land_military()) && e.inside.is_none() && self.rt.map().is_land(e.position[0], e.position[2])).collect();
        let kind: BTreeMap<EntityId, &EntitySnapshot> = s.entities.iter().map(|e| (e.id, e)).collect();
        let mine = |e: &&&EntitySnapshot| e.owner == Some(ME); let close = |e: &EntitySnapshot, r: f32| cities.iter().filter(|c| c.owner == Some(ME)).any(|c| d(at(c), at(e)) < r);
        let came = army.iter().filter(|e| e.owner != Some(ME) && close(e, 40.)).count(); let met = army.iter().filter(mine).filter(|e| close(e, 40.)).count();
        let low = cities.iter().filter(|c| c.owner == Some(ME)).filter_map(|c| c.health).map(|(hp, max)| hp * 100 / max.max(1)).min().unwrap_or(0);
        match &mut self.wave {
            None => if came >= 2 { self.wave = Some(Wave { from: self.now, last: self.now, most: came, met, low, before: self.lost.clone() }); },
            Some(w) => { if came > 0 { w.last = self.now; } w.most = w.most.max(came); w.met = w.met.max(met); w.low = w.low.min(low); }
        }
        if let Some(w) = self.wave.clone().filter(|w| last || self.now > w.last + 300) {
            let since = |p: u8, what: &dyn Fn(&Losses) -> u32| self.lost.get(&p).map_or(0, what) - w.before.get(&p).map_or(0, what);
            let theirs = |what: &dyn Fn(&Losses) -> u32| self.lost.keys().filter(|p| **p != 1).map(|p| since(*p, what)).sum::<u32>();
            println!("WAVE {} to {}: {} came, {} of player 1's there; they lost {} soldiers worth {}, player 1 {} soldiers {} citizens {} buildings {} cities worth {}, a town center down to {}%", clock(w.from), clock(w.last), w.most, w.met, theirs(&|l| l.soldiers), theirs(&|l| l.worth), since(1, &|l| l.soldiers), since(1, &|l| l.citizens), since(1, &|l| l.houses), since(1, &|l| l.cities), since(1, &|l| l.worth), w.low);
            self.wave = None;
        }
        if self.log == 0 || self.now % 40 != 0 { return }
        for c in &cities {
            let foes: Vec<&&EntitySnapshot> = army.iter().filter(|e| e.owner != c.owner && d(at(e), at(c)) < 16.).collect(); if foes.len() < 3 { continue }
            let fit = foes.iter().filter_map(|e| e.health).map(|(hp, max)| hp as f32 / max as f32).sum::<f32>() / foes.len() as f32 * 100.; let ids: BTreeSet<EntityId> = foes.iter().map(|e| e.id).collect();
            let (mut city, mut soldiers, mut others, mut houses, mut walk) = (0, 0, 0, 0, 0);
            for e in &foes { match e.combat.filter(|x| x.in_range).and_then(|x| kind.get(&x.target)).map(|t| t.entity_type) { Some(EntityType::Building(BuildingType::TownCenter)) => city += 1, Some(EntityType::Building(_)) => houses += 1, Some(EntityType::Unit(u)) if u.is_military() => soldiers += 1, Some(_) => others += 1, None => walk += 1 } }
            let back = |f: &dyn Fn(UnitType) -> bool| s.entities.iter().filter(|e| e.owner == c.owner && matches!(e.entity_type, EntityType::Unit(u) if f(u)) && e.combat.is_some_and(|x| x.in_range && ids.contains(&x.target))).count();
            let has = |b: BuildingType| s.entities.iter().any(|e| e.owner == c.owner && e.entity_type == EntityType::Building(b) && e.construction.is_none() && d(at(e), at(c)) < 34.);
            let (hp, max) = c.health.unwrap_or((0, 1));
            println!("FIGHT {} at city {} of p{} ({}%{}{}): {} there, {fit:.0}% fit, {city} strike the town center, {soldiers} soldiers, {others} citizens, {houses} other buildings, {walk} nobody | {} soldiers and {} citizens strike them", clock(self.now), c.id.0, c.owner.map_or(0, |o| o.0), hp * 100 / max.max(1), if has(BuildingType::Temple) { ", a temple" } else { "" }, if has(BuildingType::Castle) { ", a castle" } else { "" }, foes.len(), back(&|u| u.is_military()), back(&|u| u == UnitType::Citizen));
        }
    }
    /// How much of their army answers those of player 1 who are on their land (or in sight of it): how many are near them or on their way.
    fn pull(&self, v: &See) {
        let out: Vec<P> = v.soldiers().iter().filter(|m| self.theirs(m.at)).map(|m| m.at).collect(); if out.is_empty() { return }
        let s = self.rt.get_snapshot().unwrap(); let theirs: Vec<P> = s.entities.iter().filter(|e| e.owner == Some(PlayerId(2)) && matches!(e.entity_type, EntityType::Unit(u) if u.is_land_military())).map(|e| (e.position[0], e.position[2])).collect();
        println!("PULL {} {} of ours on their land, {} of their {} within 12 tiles of them", clock(self.now), out.len(), theirs.iter().filter(|t| out.iter().any(|o| d(*o, **t) < 12.)).count(), theirs.len());
    }
    fn stands(&self, label: &str) {
        let s = self.rt.get_snapshot().unwrap();
        for p in &s.players {
            let c = |f: &dyn Fn(UnitType) -> bool| s.entities.iter().filter(|e| e.owner == Some(p.id) && matches!(e.entity_type, EntityType::Unit(u) if f(u))).count();
            let worth: u32 = self.roll.values().filter(|r| r.0 == p.id.0 && r.3).map(|r| r.2).sum(); let arms: u32 = self.roll.values().filter(|r| r.0 == p.id.0 && matches!(r.1, EntityType::Unit(u) if u.is_military())).map(|r| r.2).sum();
            let age = 1 + self.rt.tech_tree().ages.iter().position(|a| a.id == p.current_age.0).unwrap_or(0);
            println!("{label} {} p{} age {age} people {}/{} citizens {} inf {} arc {} cav {} mar {} eng {} ships {} cities {} worth {worth} arms {arms} income {} land {} stock {}/{}/{}/{}/{}", clock(self.now), p.id.0, p.population, p.population_cap, c(&|u| u == UnitType::Citizen), c(&|u| u == UnitType::Infantry), c(&|u| u == UnitType::Archer), c(&|u| u == UnitType::Cavalry), c(&|u| u == UnitType::MountedArcher), c(&engine), c(&ship),
                self.roll.values().filter(|r| r.0 == p.id.0 && r.3 && r.1 == EntityType::Building(BuildingType::TownCenter)).count(), p.income.total(), p.land_share, p.resources.food, p.resources.wood, p.resources.stone, p.resources.gold, p.resources.knowledge);
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap(); let (map, level, plan) = (opt("map", "riverlands"), opt("level", "hard"), opt("plan", "rush"));
    let usual = |key: &str, value: &str| if std::env::var(key).is_err() { std::env::set_var(key, value) };
    usual("SEAT1", "hard"); match plan.as_str() { "town" => usual("PEACE", "1"), "mirror" => {} _ => usual("HANDS", "1") }
    let kind = MapKind::parse(&map).unwrap_or_else(|| panic!("no map {map}")); let n = num("n", "1") as u8; let victory = VictoryCondition::parse(&opt("victory", "capital")).unwrap();
    let setup = SkirmishSetup { map: kind, victory, opening: Opening::parse(&opt("opening", "random")).unwrap(), ..SkirmishSetup::against_ai(n, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, num("seed", "77"), &setup); rt.capture_snapshot();
    let starts: Vec<P> = rt.map().starts().to_vec(); let regions = rt.map().land_regions(); let sight = UnitType::ALL.into_iter().map(|u| (u, rt.unit_def(u).map_or(7., |def| def.sight))).collect(); let speed = UnitType::ALL.into_iter().map(|u| (u, rt.unit_def(u).map_or(2.6, |def| def.speed))).collect();
    println!("MATCH {map} seed {} {:?}: {:.0},{:.0} and {:.0},{:.0} {:.0} tiles apart, {}", opt("seed", "77"), rt.map().opening(), starts[0].0, starts[0].1, starts[1].0, starts[1].1, d(starts[0], starts[1]), if regions.at(starts[0].0, starts[0].1) == regions.at(starts[1].0, starts[1].1) { "on one land" } else { "over the water" });
    for p in 1..=n + 1 { if let Some(profile) = rt.ai_profile(PlayerId(p)) { println!("PLAYS p{p} {}", profile.strategy.label()); } }
    let mut g = Game { rt, now: 0, log: num("log", "0"), plan: plan.clone(), regions, sight, speed, opt: a.iter().filter_map(|x| { let (k, v) = x.split_once('=')?; Some((k.to_string(), v.parse().ok()?)) }).collect(), ready: 0., given: 0, sequence: 0, told: BTreeMap::new(), known: BTreeMap::new(), met: BTreeMap::new(), was: BTreeMap::new(), ways: vec![], spots: BTreeMap::new(), skipped: BTreeSet::new(),
        mode: Mode::Muster, since: 0, army: BTreeSet::new(), need: 14, tries: 0, fighting: false, sent: 0., waits: false, hides: None, apart: BTreeSet::new(), errand: (0., 0.), until: 0, been: BTreeMap::new(), fleeing: false, healing: false, leading: false, quiet: 0, kills: 0, ring: vec![], corner: 0, wants: vec![], paying: (ResourceBundle::ZERO, 0), town: (0, 0, [3, 2, 2, 1]), laid: 0, wall: 0, peak: 0., broken: false, started: false, lost: BTreeMap::new(), wave: None, roll: BTreeMap::new(), first: BTreeMap::new() };
    let last = num("minutes", "45") * 1200; let mut end = "open"; let hands = !matches!(plan.as_str(), "town" | "mirror");
    while g.rt.current_tick() < last {
        g.rt.step(); g.now = g.rt.current_tick(); if g.now % HALF != 0 { continue }
        g.count(); g.assaults(false);
        let status = |p: PlayerId, g: &Game| g.rt.get_snapshot().unwrap().players.iter().find(|s| s.id == p).unwrap().status;
        match status(ME, &g) { PlayerStatus::Won => { end = "won"; break } PlayerStatus::Defeated => { end = "lost"; break } _ => {} }
        let v = g.look(); if !v.cities().next().is_none() { g.mark("found"); }
        if hands { g.act(&v); }
        if g.now % 6000 == 0 || g.log > 0 && g.now % 1200 == 0 { g.stands("AT"); }
    }
    g.assaults(true); g.stands("END");
    for (p, l) in &g.lost { println!("LOST p{p} soldiers {} of {} citizens {} others {} houses {} cities {} worth {}", l.soldiers, l.had, l.citizens, l.others, l.houses, l.cities, l.worth); }
    println!("FIRST {}", g.first.iter().map(|(k, t)| format!("{k}@{}", clock(*t))).collect::<Vec<_>>().join(", "));
    println!("SPAR {plan} {level} {map} {} {end} at {} sorties {} orders {}", opt("seed", "77"), clock(g.now), g.tries, g.given);
}
