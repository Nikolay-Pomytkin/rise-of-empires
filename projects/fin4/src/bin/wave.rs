// wave key=value...: the same wave under several rules. A match between two computers goes on, player 1 at peace (PEACE=1: it defends itself and never sets
// out). Each time player 2's army sets out, the state from at most two seconds before is taken, and from there the next `seconds` are played once for every
// strength of player 1's guard, every raid and every rule. So what differs in the end is the rule, not the match.
//   map=riverlands seed=77 level=hard from=5 to=40 every=2 seconds=300 guards=25,50,100 raids=0 rules=new,was:OLD=2:UNDO=tactics,none:FIXED=2:SPARES=999
// guards  how many of player 1's soldiers are left, in percent of those who set out against it (the others are gone the moment it begins); all: everyone.
//         The town keeps that many: it replaces who falls, but trains no more (a soldier takes two seconds). keeps=0: it trains as it likes
// raids   so many of player 1's soldiers, in percent of those who set out, come for player 2's capital `after` seconds (90) after they left; 0: nobody
// bait    0 or 1: 1 with a horseman of player 1's who meets them on their way, half a minute after they left, and leads them off (`Bait`); `on` in the line: how
//         many seconds at least half of those near him ran after him
// walls   1: walls all round player 1's land (within 60 tiles of its capital), with a gate every ninth tile, from the moment they set out;
//         2: only on the side that faces player 2's capital; 3: all round but for a gap of nine tiles on the far side
// tell    so many seconds between two lines that tell what the wave does (TELL, 0: none): its phase, how far off it is, whom or what its soldiers are at, who
//         stands about, and what is left of the walls. only=<minute>: nothing but the wave that sets out at that minute
// chart   with tell: draws the ground round the wave as well (`draws` says what is what), from that second on
// rules   a name, then the switches it plays by, with : between them (and + for a comma within one)
// A line each: WAVE map seed level minute sent guards raid rule | what came of it (with bait=1 the raid is written as 1). wave.py sums them up.
use shared::*;
use sim::SimRuntime;
use std::collections::BTreeMap;
type P = (f32, f32);
const ONE: PlayerId = PlayerId(1);
const TWO: PlayerId = PlayerId(2);
fn d(a: P, b: P) -> f32 { distance(a.0, a.1, b.0, b.1) }
fn at(e: &EntitySnapshot) -> P { (e.position[0], e.position[2]) }
fn unit(e: &EntitySnapshot) -> Option<UnitType> { match e.entity_type { EntityType::Unit(u) => Some(u), _ => None } }
fn soldier(e: &EntitySnapshot) -> bool { unit(e).is_some_and(|u| u.is_land_military()) }
fn town(e: &EntitySnapshot, who: PlayerId) -> bool { e.owner == Some(who) && e.entity_type == EntityType::Building(BuildingType::TownCenter) && e.construction.is_none() }

struct Rule { name: String, env: Vec<(String, String)> }
impl Rule {
    fn all(list: &str) -> Vec<Rule> {
        list.split(',').map(|r| { let mut parts = r.split(':'); Rule { name: parts.next().unwrap().into(), env: parts.filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.replace('+', ","))).collect() } })
            // FIXED without FIX is with every remedy there is: here it is with none but those named.
            .map(|mut r: Rule| { let has = |k: &str| r.env.iter().any(|(n, _)| n == k); if has("FIXED") && !has("FIX") { r.env.push(("FIX".into(), "-".into())); } r }).collect()
    }
    fn begin(&self) { for (k, v) in &self.env { std::env::set_var(k, v); } }
    fn end(&self) { for (k, _) in &self.env { std::env::remove_var(k); } }
}

/// Everyone there: whose, what, what it costs, and what share of its health it has.
type Roll = BTreeMap<EntityId, (PlayerId, EntityType, f32, f32)>;
fn roll(rt: &SimRuntime, prices: &mut BTreeMap<EntityId, f32>) -> Roll {
    rt.get_snapshot().unwrap().entities.iter().filter_map(|e| {
        let (owner, (hp, max)) = (e.owner?, e.health?);
        if e.construction.is_some() { return None }
        let price = match e.entity_type { EntityType::Building(b) => rt.building_def(b).map_or(0., |def| def.cost.total() as f32), EntityType::Unit(_) => *prices.entry(e.id).or_insert_with(|| rt.lab_price(e.id) as f32), _ => return None };
        Some((e.id, (owner, e.entity_type, price, hp as f32 / max.max(1) as f32)))
    }).collect()
}

/// What a side lost: soldiers, their worth (wounds too), citizens, houses' worth, cities, and when its first city and its capital fell (0: not at all).
#[derive(Default, Clone, Copy)]
struct Cost { soldiers: u32, arms: f32, citizens: u32, houses: f32, cities: u32, first: u64, capital: u64 }

fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string(); let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap();
    let (map, level, seed) = (opt("map", "riverlands"), opt("level", "hard"), num("seed", "77")); let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-");
    let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap_or_else(|| panic!("no map {map}"));
    if std::env::var("SEAT1").is_err() { std::env::set_var("SEAT1", &level); }
    if std::env::var("PEACE").is_err() { std::env::set_var("PEACE", "1"); }
    let rules = Rule::all(&opt("rules", "new,was:OLD=2:UNDO=tactics")); let guards: Vec<u32> = opt("guards", "25,50,100").split(',').map(|g| g.parse().unwrap_or(9999)).collect(); let raids: Vec<u32> = opt("raids", "0").split(',').map(|g| g.parse().unwrap()).collect();
    let (from, to, every, seconds, after) = (num("from", "5") * 1200, num("to", "40") * 1200, num("every", "2") * 1200, num("seconds", "300"), num("after", "90"));
    let (keeps, bait, walls) = (num("keeps", "1") > 0, num("bait", "0") > 0, num("walls", "0")); let (tell, only) = (num("tell", "0"), num("only", "9999"));
    let setup = SkirmishSetup { map: kind, ..SkirmishSetup::against_ai(1, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, seed, &setup); rt.capture_snapshot(); let mut kept = None; let mut next = from; let mut was_out = false; let mut last_out = None;
    while rt.current_tick() < to {
        let t = rt.current_tick();
        if t % 40 == 0 && t + 40 >= next && !was_out { kept = rt.save(); }
        rt.step();
        let out = if rt.current_tick() % 20 == 0 || level != "easy" { sets_out(&rt, level == "easy") } else { last_out }; last_out = out; let (now_out, sent) = (out.is_some(), out.map_or(0, |s| s.1));
        if now_out && !was_out && rt.current_tick() >= next { if let Some(saved) = kept.take() {
            let minute = rt.current_tick() / 1200; next = rt.current_tick() + every;
            if only != 9999 && only != minute { was_out = now_out; continue }
            for guard in &guards { for raid in &raids { for rule in &rules {
                if tell > 0 { println!("TELL {map} {seed} {level} {minute} {sent} {guard} {raid} {}", rule.name); }
                rule.begin(); let came = play(&saved, sent, *guard, *raid, after, seconds, keeps, bait, walls, level == "easy", tell); rule.end();
                println!("WAVE {map} {seed} {level} {minute} {sent} {guard} {} {} | {came}", raid + u32::from(bait), rule.name);
            } } }
        } }
        was_out = now_out;
        if rt.current_tick() % 20 == 0 && rt.get_snapshot().unwrap().players.iter().any(|p| p.status != PlayerStatus::Playing) { println!("OVER {map} {seed} {level} at minute {}", rt.current_tick() / 1200); break }
    }
    println!("END {map} {seed} {level}");
}

/// For which city its wave is out and how many went. Easy has no expeditions, so there it is two soldiers or more well off its land, on their way to the nearest city.
fn sets_out(rt: &SimRuntime, easy: bool) -> Option<(u64, u32)> {
    if !easy { return rt.lab_sortie(TWO) }
    let s = rt.get_snapshot()?; let homes: Vec<P> = s.entities.iter().filter(|e| town(e, TWO)).map(at).collect(); let away: Vec<P> = s.entities.iter().filter(|e| e.owner == Some(TWO) && soldier(e) && homes.iter().all(|h| d(at(e), *h) > 45.)).map(at).collect();
    if away.len() < 2 { return None }
    s.entities.iter().filter(|e| town(e, ONE)).min_by(|a, b| d(at(a), away[0]).total_cmp(&d(at(b), away[0]))).map(|e| (e.id.0, away.len() as u32))
}

/// The next `seconds` from `saved`, with a guard and a raid in percent of the `sent` who set out.
fn play(saved: &sim::SavedMatch, sent: u32, guard: u32, raid: u32, after: u64, seconds: u64, keeps: bool, bait: bool, walls: u64, easy: bool, tell: u64) -> String {
    let chart: u64 = std::env::args().find_map(|a| a.strip_prefix("chart=").and_then(|n| n.parse().ok())).unwrap_or(0);
    let mut rt = SimRuntime::restore(saved).unwrap_or_else(|_| panic!("can't carry on")); rt.capture_snapshot(); let mut prices = BTreeMap::new(); let mut sequence = 1_000_000u64;
    let s = rt.get_snapshot().unwrap().clone(); let capital = |who| s.entities.iter().filter(|e| town(e, who)).min_by_key(|e| e.id).map(|e| (e.id, at(e))); let (Some((home, home_at)), Some((theirs, theirs_at))) = (capital(TWO), capital(ONE)) else { return "nobody there".into() };
    let mut there: Vec<EntityId> = s.entities.iter().filter(|e| e.owner == Some(ONE) && soldier(e)).map(|e| e.id).collect(); there.sort();
    let stay = if guard == 9999 { there.len() } else { ((sent * guard + 50) / 100).max(1) as usize }; let had = there.len().min(stay);
    // Those who are left are spread over all of them, so that they are of every kind there is.
    let left: Vec<EntityId> = if stay >= there.len() { there.clone() } else { (0..stay).map(|i| there[i * there.len() / stay]).collect() };
    for id in &there { if !left.contains(id) { rt.lab_kill(*id); } }
    if keeps && guard != 9999 { rt.lab_steward(ONE, |p| { p.soldiers = had.max(1) as u32; p.army_share = 0; }); }
    if walls > 0 { wall_in(&mut rt, theirs_at, home_at, walls); }
    rt.step(); let mut before = roll(&rt, &mut prices); let began = before.clone(); let (mut they, mut we) = (Cost::default(), Cost::default()); let mut men: Vec<EntityId> = vec![]; let mut raiders_lost = 0; let mut goal: Option<P> = None; let (mut peak, mut came, mut met, mut way, mut engines) = (0, 0, 0, 0, 0); let mut last: BTreeMap<EntityId, P> = BTreeMap::new(); let mut rider: Option<Bait> = None; let mut on = 0; let regions = rt.map().land_regions();
    for second in 0..seconds {
        if bait && rider.is_none() && (30..90).contains(&second) { if let Some(goal) = goal { rider = Bait::meets(&mut rt, &regions, home_at, goal); if rider.is_some() { rt.capture_snapshot(); before = roll(&rt, &mut prices); } } }
        if raid > 0 && second == after { men = put_raiders(&mut rt, ((sent * raid + 50) / 100).max(3) as usize, home_at, theirs_at); rt.capture_snapshot(); before = roll(&rt, &mut prices); }
        if !men.is_empty() && second % 5 == 0 {
            // A person's hand: straight for the town center, and at it as soon as nobody is in the way.
            let s = rt.get_snapshot().unwrap().clone(); let raiders: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| men.contains(&e.id)).collect(); let foes: Vec<P> = s.entities.iter().filter(|e| e.owner == Some(TWO) && soldier(e) && e.inside.is_none()).map(at).collect(); let near = |p: P| foes.iter().any(|f| d(*f, p) < 9.);
            let city = s.entities.iter().any(|e| town(e, TWO) && e.id == home); let (mut go, mut hack) = (vec![], vec![]);
            for e in &raiders { if near(at(e)) { if !e.combat.is_some_and(|c| c.in_range) { go.push(e.id); } } else if d(at(e), home_at) < 14. { hack.push(e.id); } else { go.push(e.id); } }
            let mut tell = |command: GameCommand| { sequence += 1; let tick = rt.current_tick() + 1; rt.enqueue_commands(vec![StampedCommand { tick, player_id: ONE, sequence, command }]); };
            if city && !go.is_empty() { tell(GameCommand::AttackMove { entities: go, target_x: home_at.0, target_z: home_at.1 }); } if city && !hack.is_empty() { tell(GameCommand::Attack { entities: hack, target: home }); }
        }
        for half in 0..2 {
            if let (Some(rider), Some(goal)) = (rider.as_mut(), goal) { if let Some((to, led)) = rider.rides(&rt, &regions, home_at, goal) {
                on += u32::from(led && half == 0); sequence += 1; let tick = rt.current_tick() + 1;
                rt.enqueue_commands(vec![StampedCommand { tick, player_id: ONE, sequence, command: GameCommand::Move { entities: vec![rider.id], target_x: to.0, target_z: to.1, facing: None } }]);
            } }
            for _ in 0..10 { rt.step(); }
        }
        // The most of its soldiers who are at the city it goes for at the same time.
        if let Some((city, _)) = sets_out(&rt, easy) { goal = rt.get_snapshot().unwrap().entities.iter().find(|e| e.id.0 == city).map(at).or(goal); }
        if let Some(goal) = goal {
            let s = rt.get_snapshot().unwrap(); let near = |who: PlayerId, r: f32| s.entities.iter().filter(|e| e.owner == Some(who) && soldier(e) && d(at(e), goal) < r).count(); let n = near(TWO, 18.);
            if came == 0 && n >= 3.min(sent as usize) { came = second + 1; met = near(ONE, 25.); } peak = peak.max(n); engines = engines.max(s.entities.iter().filter(|e| e.owner == Some(TWO) && matches!(unit(e), Some(UnitType::Catapult | UnitType::Trebuchet)) && d(at(e), goal) < 45.).count());
            // Who died on the way there or back, not at the city.
            let now: BTreeMap<EntityId, P> = s.entities.iter().filter(|e| e.owner == Some(TWO) && soldier(e)).map(|e| (e.id, at(e))).collect(); way += last.iter().filter(|(id, p)| !now.contains_key(id) && d(**p, goal) > 25.).count(); last = now;
        }
        if tell > 0 && second % tell == 0 { if let Some(goal) = goal { println!("  {second:3} s  {}", tells(&mut rt, goal)); if chart > 0 && second >= chart { println!("{}", draws(&mut rt, goal)); } } }
        let now = roll(&rt, &mut prices);
        for (id, (owner, what, price, _)) in &before {
            let gone = match now.get(id) { None => true, Some((new, ..)) => new != owner }; if !gone { continue }
            if men.contains(id) || rider.as_ref().is_some_and(|r| r.id == *id) { raiders_lost += 1; continue }
            let cost = if *owner == TWO { &mut they } else { &mut we };
            match what { EntityType::Unit(u) if u.is_land_military() => { cost.soldiers += 1; cost.arms += price; } EntityType::Unit(UnitType::Citizen) => cost.citizens += 1, EntityType::Building(b) => { cost.houses += price; if *b == BuildingType::TownCenter { cost.cities += 1; if cost.first == 0 { cost.first = second + 1; } if *id == home || *id == theirs { cost.capital = second + 1; } } } _ => {} }
        }
        before = now;
        if rt.get_snapshot().unwrap().players.iter().any(|p| p.status != PlayerStatus::Playing) { break }
    }
    // Wounds count for the share of the price that the health lost is; for those who were hurt before, only what is new.
    for (id, (owner, what, price, health)) in &before { if let EntityType::Unit(u) = what { if u.is_land_military() && !men.contains(id) && rider.as_ref().is_none_or(|r| r.id != *id) { let was = began.get(id).map_or(1., |b| b.3); let cost = if *owner == TWO { &mut they } else { &mut we }; cost.arms += (was - health).max(0.) * price; } } }
    let sum = |c: Cost| format!("{} {:.0} {} {:.0} {} {} {}", c.soldiers, c.arms, c.citizens, c.houses, c.cities, c.first, c.capital);
    format!("had {had} they {} we {} raiders {} {raiders_lost} peak {peak} came {came} met {met} way {way} on {on} engines {engines}", sum(they), sum(we), men.len() + usize::from(rider.is_some()))
}

/// A horseman who leads them off, as a person would: he comes close until most of those near him run after him, stays just out of their reach then, and always
/// rides back the way they came, a little to one side.
struct Bait { id: EntityId, side: f32 }
impl Bait {
    /// Put 14 tiles before the middle of those on their way.
    fn meets(rt: &mut SimRuntime, regions: &LandRegions, home: P, goal: P) -> Option<Bait> {
        let s = rt.get_snapshot().unwrap().clone(); let out: Vec<P> = s.entities.iter().filter(|e| e.owner == Some(TWO) && soldier(e) && d(at(e), home) > 25.).map(at).collect(); if out.is_empty() { return None }
        let mid = (out.iter().map(|p| p.0).sum::<f32>() / out.len() as f32, out.iter().map(|p| p.1).sum::<f32>() / out.len() as f32); let mid = *out.iter().min_by(|a, b| d(**a, mid).total_cmp(&d(**b, mid))).unwrap();
        let p = dry(rt, regions, mid, (goal.1 - mid.1).atan2(goal.0 - mid.0), 14.)?; Some(Bait { id: rt.lab_put(ONE, ONE, UnitType::Cavalry, p), side: 0.6 })
    }
    /// Where he rides now, and whether at least half of those near him are after him. Nowhere once he is dead.
    fn rides(&mut self, rt: &SimRuntime, regions: &LandRegions, home: P, goal: P) -> Option<(P, bool)> {
        let s = rt.get_snapshot().unwrap(); let me = at(s.entities.iter().find(|e| e.id == self.id)?);
        let out: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(TWO) && soldier(e) && e.inside.is_none() && d(at(e), home) > 25.).collect();
        let first = out.iter().min_by(|a, b| d(at(a), me).total_cmp(&d(at(b), me)).then(a.id.cmp(&b.id)))?; let gap = d(at(first), me);
        let near: Vec<_> = out.iter().filter(|e| d(at(e), me) < 26.).collect(); let after = near.iter().filter(|e| e.combat.is_some_and(|c| c.target == self.id)).count(); let led = !near.is_empty() && after * 2 >= near.len();
        let (close, far) = if after * 5 >= near.len() * 3 { (10., 14.) } else { (6., 7.5) }; let there = at(first);
        if gap > far { let f = (gap - close) / gap; return Some(((me.0 + (there.0 - me.0) * f, me.1 + (there.1 - me.1) * f), led)) }
        // Away from the city they go for, and from the nearest of them.
        let (a, b) = (((me.0 - goal.0) / d(me, goal).max(1.), (me.1 - goal.1) / d(me, goal).max(1.)), ((me.0 - there.0) / gap.max(0.1), (me.1 - there.1) / gap.max(0.1))); let way = (b.1 + a.1 * 0.7).atan2(b.0 + a.0 * 0.7);
        let to = dry(rt, regions, me, way + self.side, 9.); if to.is_none_or(|p| d(p, there) < gap) { self.side = -self.side; }
        Some((to.unwrap_or(me), led))
    }
}
/// Dry ground `by` tiles from `p` on the same land, as near to the direction `angle` as there is any.
fn dry(rt: &SimRuntime, regions: &LandRegions, p: P, angle: f32, by: f32) -> Option<P> {
    let here = regions.at(p.0, p.1);
    (0..24).map(|i| angle + ((i + 1) / 2) as f32 * if i % 2 == 0 { 0.26 } else { -0.26 }).map(|a| (p.0 + a.cos() * by, p.1 + a.sin() * by)).find(|q| rt.map().on_map(q.0, q.1) && rt.map().is_land(q.0, q.1) && regions.at(q.0, q.1) == here)
}

/// Walls along the whole border of player 1's land round `home`, but where a building or a mountain stands.
fn wall_in(rt: &mut SimRuntime, home: P, foe: P, how: u64) {
    let s = rt.get_snapshot().unwrap().clone(); let on = |c: P, half: f32, p: P| (c.0 - p.0).abs() < half + 0.4 && (c.1 - p.1).abs() < half + 0.4;
    let taken = |p: P| s.entities.iter().any(|e| matches!(e.entity_type, EntityType::Building(b) if on(at(e), rt.building_def(b).map_or(0.5, |def| def.footprint as f32 / 2.), p)))
        || rt.nodes().iter().any(|n| n.resource != ResourceType::Wood && on((n.position[0], n.position[2]), n.resource.footprint() as f32 / 2., p));
    let (x0, z0) = (home.0.round() as i32, home.1.round() as i32);
    let ring: Vec<(i32, i32)> = (-60..=60).flat_map(|dz| (-60..=60).map(move |dx| (x0 + dx, z0 + dz))).filter(|&(x, z)| walls::on_border(rt.map(), rt.territory(), ONE, x, z) && !taken((x as f32, z as f32))).collect();
    let ring: Vec<(i32, i32)> = match how {
        2 => ring.into_iter().filter(|&(x, z)| (x as f32 - home.0) * (foe.0 - home.0) + (z as f32 - home.1) * (foe.1 - home.1) > 0.).collect(),
        3 => { let gap = ring.iter().copied().filter(|&(x, z)| rt.map().is_land(x as f32 * 1.1 - home.0 * 0.1, z as f32 * 1.1 - home.1 * 0.1)).max_by(|a, b| d((a.0 as f32, a.1 as f32), foe).total_cmp(&d((b.0 as f32, b.1 as f32), foe))); ring.into_iter().filter(|&(x, z)| gap.is_none_or(|g| d((x as f32, z as f32), (g.0 as f32, g.1 as f32)) > 4.5)).collect() }
        _ => ring,
    };
    for (x, z) in ring { rt.lab_build(ONE, if (x + z).rem_euclid(9) == 0 { BuildingType::Gate } else { BuildingType::Wall }, (x as f32, z as f32)); }
    rt.capture_snapshot();
}

/// `n` infantry and archers of player 1's just outside player 2's land, on the side they come from.
fn put_raiders(rt: &mut SimRuntime, n: usize, home: P, from: P) -> Vec<EntityId> {
    let regions = rt.map().land_regions(); let same = |p: P| rt.map().on_map(p.0, p.1) && rt.map().is_land(p.0, p.1) && regions.at(p.0, p.1) == regions.at(home.0, home.1);
    let first = (from.1 - home.1).atan2(from.0 - home.0); let ray = |angle: f32, r: f32| (home.0 + angle.cos() * r, home.1 + angle.sin() * r);
    let border = |angle: f32| (14..70).map(|r| r as f32).find(|r| { let p = ray(angle, *r); rt.territory().owner_at(p.0, p.1) != Some(TWO) }).unwrap_or(70.);
    let fits = |angle: f32| { let b = border(angle); (1..=9).all(|i| same(ray(angle, 12. + (b + 5. - 12.) * i as f32 / 9.))) };
    let Some(angle) = (0..48).map(|i| first + ((i + 1) / 2) as f32 * if i % 2 == 0 { 0.13 } else { -0.13 }).find(|angle| fits(*angle)) else { return vec![] };
    let start = ray(angle, border(angle) + 4.); let places: Vec<P> = (0..n).map(|i| { let p = (start.0 + (i % 5) as f32 - 2., start.1 + (i / 5) as f32); if same(p) { p } else { start } }).collect();
    places.into_iter().enumerate().map(|(i, p)| rt.lab_put(ONE, ONE, if i % 2 == 0 { UnitType::Infantry } else { UnitType::Archer }, p)).collect()
}

/// What player 2's wave does at the moment: those of its soldiers who are well off its own land.
fn tells(rt: &mut SimRuntime, goal: P) -> String {
    let going = rt.lab_under_way(); let says = rt.lab_says(TWO); let s = rt.get_snapshot().unwrap(); let what: BTreeMap<EntityId, &EntitySnapshot> = s.entities.iter().map(|e| (e.id, e)).collect();
    let is_wall = |e: &EntitySnapshot| matches!(e.entity_type, EntityType::Building(b) if b.is_wall()); let walls: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(ONE) && is_wall(e)).collect();
    let wave: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(TWO) && (soldier(e) || matches!(unit(e), Some(UnitType::Catapult | UnitType::Trebuchet))) && e.inside.is_none() && rt.territory().owner_at(at(e).0, at(e).1) != Some(TWO)).collect();
    let mut far: Vec<f32> = wave.iter().map(|e| d(at(e), goal)).collect(); far.sort_by(f32::total_cmp); let off = |i: usize| far.get(i).copied().unwrap_or(0.);
    let mut at_what: BTreeMap<String, usize> = BTreeMap::new(); let (mut inside, mut stand, mut strikes) = (0, 0, 0);
    for e in &wave {
        inside += usize::from(rt.territory().owner_at(at(e).0, at(e).1) == Some(ONE)); let foe = e.combat.and_then(|c| what.get(&c.target)); strikes += usize::from(e.combat.is_some_and(|c| c.in_range)); stand += usize::from(!going.contains_key(&e.id) && !e.combat.is_some_and(|c| c.in_range));
        let name = foe.map_or(if going.contains_key(&e.id) { "on the way".to_string() } else { "nothing".into() }, |f| match f.entity_type { EntityType::Unit(u) if u.is_land_military() => "soldiers".into(), EntityType::Unit(u) => format!("{u:?}"), EntityType::Building(b) => format!("{b:?}"), _ => "?".into() });
        *at_what.entry(name).or_default() += 1;
    }
    let afloat = wave.iter().filter(|e| !rt.map().is_land(at(e).0, at(e).1)).count();
    let weakest = walls.iter().filter_map(|w| w.health).map(|h| h.0).min().unwrap_or(0); let before = wave.iter().filter(|e| walls.iter().any(|w| d(at(w), at(e)) < 6.)).count(); let guards: Vec<f32> = s.entities.iter().filter(|e| e.owner == Some(ONE) && soldier(e) && e.inside.is_none()).map(|e| d(at(e), goal)).collect();
    format!("{says} | {} out, {:.0} {:.0} {:.0} tiles off, {inside} on their land, {afloat} in boats, {before} before a wall | {stand} stand, {strikes} strike | {} | {} walls, the weakest {weakest} | {} guards, {} within 25", wave.len(), off(0), off(far.len() / 2), off(far.len().saturating_sub(1)), at_what.iter().map(|(k, v)| format!("{v} {k}")).collect::<Vec<_>>().join(", "), walls.len(), guards.len(), guards.iter().filter(|g| **g < 25.).count())
}

/// The ground round the middle of player 2's wave, 40 tiles wide: # wall, G gate, T town center, B another building, t tree or rock, ~ water, , player 1's land; soldiers of
/// the wave by what they are at: w a wall, c the town center, m on the way, s a soldier, x anything else, 0 nothing; g player 1's soldiers.
fn draws(rt: &mut SimRuntime, goal: P) -> String {
    let going = rt.lab_under_way(); let s = rt.get_snapshot().unwrap(); let what: BTreeMap<EntityId, &EntitySnapshot> = s.entities.iter().map(|e| (e.id, e)).collect();
    let mut wave: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(TWO) && soldier(e) && e.inside.is_none() && rt.territory().owner_at(at(e).0, at(e).1) != Some(TWO)).collect(); if wave.is_empty() { return String::new() }
    wave.sort_by(|a, b| d(at(a), goal).total_cmp(&d(at(b), goal))); let (cx, cz) = at(wave[wave.len() / 2]); let (cx, cz) = (cx.round() as i32, cz.round() as i32);
    let mut tiles: BTreeMap<(i32, i32), char> = BTreeMap::new(); let tile = |p: P| (p.0.round() as i32, p.1.round() as i32);
    for z in cz - 20..=cz + 20 { for x in cx - 20..=cx + 20 { let p = (x as f32, z as f32); tiles.insert((x, z), if !rt.map().on_map(p.0, p.1) { ' ' } else if !rt.map().is_land(p.0, p.1) { '~' } else if rt.territory().owner_at(p.0, p.1) == Some(ONE) { ',' } else { '.' }); } }
    for e in &s.entities { let (x, z) = tile(at(e)); match e.entity_type {
        EntityType::Building(b) => { let c = match b { BuildingType::Wall => '#', BuildingType::Gate => 'G', BuildingType::TownCenter => 'T', _ => 'B' }; let half = if b.is_wall() { 0 } else { 1 }; for dz in -half..=half { for dx in -half..=half { if let Some(t) = tiles.get_mut(&(x + dx, z + dz)) { *t = c; } } } }
        EntityType::Unit(_) => {} _ => if let Some(t) = tiles.get_mut(&(x, z)) { *t = 't'; } } }
    for e in s.entities.iter().filter(|e| e.owner == Some(ONE) && soldier(e) && e.inside.is_none()) { if let Some(t) = tiles.get_mut(&tile(at(e))) { *t = 'g'; } }
    for e in &wave { let c = match e.combat.and_then(|c| what.get(&c.target)).map(|f| f.entity_type) { Some(EntityType::Building(b)) if b.is_wall() => 'w', Some(EntityType::Building(BuildingType::TownCenter)) => 'c', Some(EntityType::Unit(u)) if u.is_land_military() => 's', Some(_) => 'x', None if going.contains_key(&e.id) => 'm', None => '0' }; if let Some(t) = tiles.get_mut(&tile(at(e))) { *t = c; } }
    let mut out = format!("       the city lies {:.0} right, {:.0} down\n", goal.0 - cx as f32, goal.1 - cz as f32); for z in cz - 20..=cz + 20 { out += "       "; for x in cx - 20..=cx + 20 { out.push(tiles[&(x, z)]); out.push(' '); } out.push('\n'); } out
}
