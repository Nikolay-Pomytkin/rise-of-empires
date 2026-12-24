// march key=value...: one attack-move of a person's, under several rules. Two computers play, both at peace (they defend themselves and never set out). At fixed minutes the state is
// taken, and from there all of player 1's soldiers but a few are sent on one attack-move to player 2's capital; whoever stands about without an order far from it is sent on again
// every 20 seconds, as a person would. The next `seconds` are played once for every rule from exactly there. So what differs in the end is the rule, not the match.
//   map=riverlands seed=77 level=hard mine=hard from=12 to=36 every=4 seconds=300 walls=0 rules=new,was:TURNS=0
// level   player 2's, who defends; mine: player 1's, who only trains and works while his soldiers march
// walls   walls round player 2's land when they set out: 1 all round, 2 only the side that faces player 1's capital, 3 all round but for a gap of nine tiles on the far side
// rules   a name, then the switches it plays by, with : between them (and + for a comma within one)
// A line each: MARCH map seed level minute sent walls rule | what came of it. march.py sums them up.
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
    std::env::set_var("SEAT1", opt("mine", &level)); std::env::set_var("PEACE", "1,2");
    let rules = Rule::all(&opt("rules", "new,was:TURNS=0")); let walls: Vec<u64> = opt("walls", "0").split(',').map(|w| w.parse().unwrap()).collect(); let (from, to, every, seconds) = (num("from", "12"), num("to", "36"), num("every", "4"), num("seconds", "300"));
    let setup = SkirmishSetup { map: kind, ..SkirmishSetup::against_ai(1, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, seed, &setup); rt.capture_snapshot(); let mut minute = from;
    while minute <= to {
        while rt.current_tick() < minute * 1200 { rt.step(); }
        let Some(saved) = rt.save() else { panic!("can't save") };
        for walls in &walls { for rule in &rules {
            std::env::set_var("HANDS", "1"); rule.begin(); let came = play(&saved, seconds, *walls); rule.end(); std::env::remove_var("HANDS");
            println!("MARCH {map} {seed} {level} {minute} {walls} {} | {came}", rule.name);
        } }
        minute += every;
    }
    println!("END {map} {seed} {level}");
}

fn play(saved: &sim::SavedMatch, seconds: u64, walls: u64) -> String {
    let mut rt = SimRuntime::restore(saved).unwrap_or_else(|_| panic!("can't carry on")); rt.capture_snapshot(); let mut prices = BTreeMap::new(); let mut sequence = 1_000_000u64;
    let s = rt.get_snapshot().unwrap().clone(); let capital = |who| s.entities.iter().filter(|e| town(e, who)).min_by_key(|e| e.id).map(|e| (e.id, at(e))); let (Some((mine, mine_at)), Some((home, home_at))) = (capital(ONE), capital(TWO)) else { return "nobody there".into() };
    let regions = rt.map().land_regions(); let afar = |p: P| regions.at(p.0, p.1) != regions.at(home_at.0, home_at.1); if afar(mine_at) { return "over the water".into() }
    let mut men: Vec<EntityId> = s.entities.iter().filter(|e| e.owner == Some(ONE) && soldier(e) && e.inside.is_none()).map(|e| e.id).collect(); men.sort(); let sent = men.len(); let met = s.entities.iter().filter(|e| e.owner == Some(TWO) && soldier(e)).count(); if sent < 3 { return "too few".into() }
    if walls > 0 { wall_in(&mut rt, home_at, mine_at, walls); }
    rt.step(); let mut before = roll(&rt, &mut prices); let began = before.clone(); let (mut they, mut we) = (Cost::default(), Cost::default()); let mut came = 0; let mut was: BTreeMap<EntityId, P> = BTreeMap::new(); let mut struck = 0; let mut pieces = 0;
    for second in 0..seconds {
        if second % 20 == 0 {
            let s = rt.get_snapshot().unwrap(); let go: Vec<EntityId> = s.entities.iter().filter(|e| men.contains(&e.id) && (second == 0 || e.combat.is_none() && d(at(e), home_at) > 6. && was.get(&e.id).is_some_and(|w| d(*w, at(e)) < 0.05))).map(|e| e.id).collect();
            if !go.is_empty() { sequence += 1; let tick = rt.current_tick() + 1; rt.enqueue_commands(vec![StampedCommand { tick, player_id: ONE, sequence, command: GameCommand::AttackMove { entities: go, target_x: home_at.0, target_z: home_at.1 } }]); }
        }
        for _ in 0..20 { rt.step(); }
        let now = roll(&rt, &mut prices); let s = rt.get_snapshot().unwrap(); if second % 20 == 18 { was = s.entities.iter().filter(|e| men.contains(&e.id)).map(|e| (e.id, at(e))).collect(); }
        if came == 0 && s.entities.iter().any(|e| men.contains(&e.id) && d(at(e), home_at) < 14.) { came = second + 1; }
        // How many of them are struck by soldiers while they are at a building.
        let hit: Vec<EntityId> = s.entities.iter().filter(|e| e.owner == Some(TWO) && soldier(e)).filter_map(|e| e.combat.filter(|c| c.in_range).map(|c| c.target)).collect();
        struck += s.entities.iter().filter(|e| men.contains(&e.id) && hit.contains(&e.id) && e.combat.is_some_and(|c| c.in_range && now.get(&c.target).is_some_and(|t| matches!(t.1, EntityType::Building(_))))).count();
        for (id, (owner, what, price, _)) in &before {
            let gone = match now.get(id) { None => true, Some((new, ..)) => new != owner }; if !gone { continue }
            let cost = if *owner == TWO { &mut they } else { &mut we };
            match what { EntityType::Unit(u) if u.is_land_military() => { cost.soldiers += 1; cost.arms += price; } EntityType::Unit(UnitType::Citizen) => cost.citizens += 1, EntityType::Building(b) if b.is_wall() => pieces += 1, EntityType::Building(b) => { cost.houses += price; if *b == BuildingType::TownCenter { cost.cities += 1; if cost.first == 0 { cost.first = second + 1; } if *id == home || *id == mine { cost.capital = second + 1; } } } _ => {} }
        }
        before = now;
        if rt.get_snapshot().unwrap().players.iter().any(|p| p.status != PlayerStatus::Playing) { break }
    }
    for (id, (owner, what, price, health)) in &before { if let EntityType::Unit(u) = what { if u.is_land_military() { let was = began.get(id).map_or(1., |b| b.3); let cost = if *owner == TWO { &mut they } else { &mut we }; cost.arms += (was - health).max(0.) * price; } } }
    let sum = |c: Cost| format!("{} {:.0} {} {:.0} {} {} {}", c.soldiers, c.arms, c.citizens, c.houses, c.cities, c.first, c.capital);
    format!("sent {sent} met {met} we {} they {} came {came} struck {struck} pieces {pieces}", sum(we), sum(they))
}
/// Walls along the whole border of player 2's land round `home`, but where a building or a mountain stands.
fn wall_in(rt: &mut SimRuntime, home: P, foe: P, how: u64) {
    let s = rt.get_snapshot().unwrap().clone(); let on = |c: P, half: f32, p: P| (c.0 - p.0).abs() < half + 0.4 && (c.1 - p.1).abs() < half + 0.4;
    let taken = |p: P| s.entities.iter().any(|e| matches!(e.entity_type, EntityType::Building(b) if on(at(e), rt.building_def(b).map_or(0.5, |def| def.footprint as f32 / 2.), p)))
        || rt.nodes().iter().any(|n| n.resource != ResourceType::Wood && on((n.position[0], n.position[2]), n.resource.footprint() as f32 / 2., p));
    let (x0, z0) = (home.0.round() as i32, home.1.round() as i32);
    let ring: Vec<(i32, i32)> = (-60..=60).flat_map(|dz| (-60..=60).map(move |dx| (x0 + dx, z0 + dz))).filter(|&(x, z)| walls::on_border(rt.map(), rt.territory(), TWO, x, z) && !taken((x as f32, z as f32))).collect();
    let ring: Vec<(i32, i32)> = match how {
        2 => ring.into_iter().filter(|&(x, z)| (x as f32 - home.0) * (foe.0 - home.0) + (z as f32 - home.1) * (foe.1 - home.1) > 0.).collect(),
        3 => { let gap = ring.iter().copied().filter(|&(x, z)| rt.map().is_land(x as f32 * 1.1 - home.0 * 0.1, z as f32 * 1.1 - home.1 * 0.1)).max_by(|a, b| d((a.0 as f32, a.1 as f32), foe).total_cmp(&d((b.0 as f32, b.1 as f32), foe))); ring.into_iter().filter(|&(x, z)| gap.is_none_or(|g| d((x as f32, z as f32), (g.0 as f32, g.1 as f32)) > 4.5)).collect() }
        _ => ring,
    };
    for (x, z) in ring { rt.lab_build(TWO, if (x + z).rem_euclid(9) == 0 { BuildingType::Gate } else { BuildingType::Wall }, (x as f32, z as f32)); }
    rt.capture_snapshot();
}

