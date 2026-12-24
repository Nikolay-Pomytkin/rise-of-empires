// fork key=value...: the same moment under two rules. A match goes on until minute `from`, is saved there and every `every` minutes after, and from
// each of those moments the next `seconds` are played once for every raid and every rule, from exactly the same state. So what differs in the end is
// the raid and the rule, not the match.
//   map=riverlands seed=77 level=hard from=10 to=34 every=4 seconds=150 raids=hunt3,run4,lead2,stand3,foot6,foot12,mix20,none rules=old,new
// A computer runs player 1's town (SEAT1=hard) and leaves its soldiers at home (HANDS=1); the raiders are put into the world just outside player 2's
// land, of the kinds' tiers player 2 has, and a few lines below command them:
//   hunt<n>   horsemen who go for citizens and fight to the death      run<n>  the same, but they get away when enough soldiers come, and come again
//   lead<n>   horsemen who show themselves and lead whoever follows out to eight guards      stand<n>  foot who stand on the land, far from the city
//   dodge<n>  horsemen who stay on the land and keep out of everybody's way, for as long as it takes: whether they keep the army at home
//   foot<n>   infantry and archers who go for the capital              mix<n>  infantry, archers, horsemen and an engine or two, for the capital
//   none      nobody
// A rule is a name from RULES in patch_fork.py. One line for each: FORK map seed level minute raid rule | what it cost whom. fork.py sums them up.
use shared::*;
use sim::SimRuntime;
use std::collections::BTreeMap;
type P = (f32, f32);
const ONE: PlayerId = PlayerId(1);
const TWO: PlayerId = PlayerId(2);
fn d(a: P, b: P) -> f32 { distance(a.0, a.1, b.0, b.1) }
fn toward(a: P, b: P, by: f32) -> P { let far = d(a, b).max(0.01); (a.0 + (b.0 - a.0) * by / far, a.1 + (b.1 - a.1) * by / far) }
fn at(e: &EntitySnapshot) -> P { (e.position[0], e.position[2]) }
fn unit(e: &EntitySnapshot) -> Option<UnitType> { match e.entity_type { EntityType::Unit(u) => Some(u), _ => None } }
fn soldier(e: &EntitySnapshot) -> bool { unit(e).is_some_and(|u| u.is_land_military()) }
fn town(e: &EntitySnapshot, who: PlayerId) -> bool { e.owner == Some(who) && e.entity_type == EntityType::Building(BuildingType::TownCenter) && e.construction.is_none() }
fn mid(all: &[P]) -> P { let n = all.len().max(1) as f32; (all.iter().map(|p| p.0).sum::<f32>() / n, all.iter().map(|p| p.1).sum::<f32>() / n) }
fn dice(seed: &mut u64) -> f32 { *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (*seed >> 40) as f32 / 16777216. }

struct Raid { name: String, plan: String, men: Vec<UnitType> }
impl Raid {
    fn new(name: &str) -> Self {
        let plan: String = name.chars().take_while(|c| c.is_alphabetic()).collect(); let n: usize = name[plan.len()..].parse().unwrap_or(0);
        let foot = |n: usize| -> Vec<UnitType> { (0..n).map(|i| if i % 2 == 0 { UnitType::Infantry } else { UnitType::Archer }).collect() };
        let men = match plan.as_str() {
            "hunt" | "run" | "lead" | "dodge" => vec![UnitType::Cavalry; n],
            "mix" => { let mut men: Vec<UnitType> = (0..n).map(|i| [UnitType::Infantry, UnitType::Archer, UnitType::Infantry, UnitType::Cavalry][i % 4]).collect(); men.extend(vec![UnitType::Catapult; n / 10]); men }
            _ => foot(n),
        };
        Raid { name: name.into(), plan, men }
    }
}

/// Everyone there: whose, what, what it costs, and what share of its health it has.
type Roll = BTreeMap<EntityId, (PlayerId, EntityType, f32, f32)>;
fn roll(rt: &SimRuntime, s: &WorldSnapshot, prices: &mut BTreeMap<EntityId, f32>) -> Roll {
    s.entities.iter().filter_map(|e| {
        let (owner, (hp, max)) = (e.owner?, e.health?);
        if e.construction.is_some() { return None }
        let price = match e.entity_type { EntityType::Building(b) => rt.building_def(b).map_or(0., |def| def.cost.total() as f32), EntityType::Unit(_) => *prices.entry(e.id).or_insert_with(|| rt.lab_price(e.id) as f32), _ => return None };
        Some((e.id, (owner, e.entity_type, price, hp as f32 / max.max(1) as f32)))
    }).collect()
}

/// What each side lost: soldiers, their worth (wounds too), citizens, their worth, houses' worth, cities.
#[derive(Default, Clone, Copy)]
struct Cost { soldiers: u32, arms: f32, citizens: u32, hands: f32, houses: f32, cities: u32 }

fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string(); let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap();
    let (map, level, seed) = (opt("map", "riverlands"), opt("level", "hard"), num("seed", "77")); let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-");
    let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap_or_else(|| panic!("no map {map}"));
    if std::env::var("SEAT1").is_err() { std::env::set_var("SEAT1", "hard"); }
    std::env::set_var("HANDS", "1");
    let raids: Vec<Raid> = opt("raids", "hunt3,run4,lead2,stand3,foot6,foot12,mix20,none").split(',').map(Raid::new).collect(); let rules: Vec<String> = opt("rules", "old,new").split(',').map(String::from).collect();
    let (from, to, every, seconds) = (num("from", "10") * 1200, num("to", "34") * 1200, num("every", "4") * 1200, num("seconds", "150"));
    let setup = SkirmishSetup { map: kind, ..SkirmishSetup::against_ai(1, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, seed, &setup); let mut shaken = seed ^ 0x5eed;
    while rt.current_tick() < to {
        rt.step(); let t = rt.current_tick(); if t % 20 != 0 { continue }
        if rt.get_snapshot().unwrap().players.iter().any(|p| p.status != PlayerStatus::Playing) { println!("OVER {map} {seed} {level} at minute {}", t / 1200); break }
        if t < from || (t - from) % every != 0 { continue }
        let saved = rt.save().expect("a match"); let turn = dice(&mut shaken);
        for raid in &raids { for rule in &rules { println!("FORK {map} {seed} {level} {} {} {rule} | {}", t / 1200, raid.name, play(&saved, raid, rule, seconds, turn)); } }
        sim::systems::lab_rule("new");
    }
    println!("END {map} {seed} {level}");
}

/// The next `seconds` from `saved` with `raid` under `rule`; `turn` (0 to 1) says from which side they come.
fn play(saved: &sim::SavedMatch, raid: &Raid, rule: &str, seconds: u64, turn: f32) -> String {
    let mut rt = SimRuntime::restore(saved).unwrap_or_else(|_| panic!("can't carry on")); rt.lab_play_by(TWO, rule); rt.capture_snapshot();
    let s = rt.get_snapshot().unwrap().clone(); let mut prices = BTreeMap::new(); let mut sequence = 1_000_000u64;
    let capital = |who| s.entities.iter().filter(|e| town(e, who)).min_by_key(|e| e.id).map(at); let (Some(home), Some(mine)) = (capital(TWO), capital(ONE)) else { return "nobody there".into() };
    // The way in: from ours, turned by up to a sixth of a circle either way, where there is dry land on the same ground as the city.
    let regions = rt.map().land_regions(); let same = |p: P| rt.map().on_map(p.0, p.1) && rt.map().is_land(p.0, p.1) && regions.at(p.0, p.1) == regions.at(home.0, home.1);
    let first = (mine.1 - home.1).atan2(mine.0 - home.0) + (turn - 0.5) * 2.1; let ray = |angle: f32, r: f32| (home.0 + angle.cos() * r, home.1 + angle.sin() * r);
    let border = |angle: f32| (14..70).map(|r| r as f32).find(|r| { let p = ray(angle, *r); rt.territory().owner_at(p.0, p.1) != Some(TWO) }).unwrap_or(70.);
    let fits = |angle: f32| { let b = border(angle); (1..=9).all(|i| same(ray(angle, 12. + (b + 5. - 12.) * i as f32 / 9.))) && (raid.plan != "lead" || same(ray(angle, b + 28.))) };
    let Some(angle) = (0..24).map(|i| first + (i + 1) as f32 / 2. * if i % 2 == 0 { 0.13 } else { -0.13 }).find(|angle| fits(*angle)) else { return "no way in".into() };
    let edge = border(angle); let (start, away) = (ray(angle, edge + 5.), ray(angle, edge + 28.));
    let spread = |p: P, i: usize| (p.0 + (i % 5) as f32 - 2., p.1 + (i / 5) as f32); let dry = |rt: &SimRuntime, p: P, or: P| if rt.map().is_land(p.0, p.1) { p } else { or };
    let mut men = vec![]; for (i, kind) in raid.men.iter().enumerate() { let p = dry(&rt, spread(start, i), start); men.push(rt.lab_put(ONE, TWO, *kind, p)); }
    let mut guards = vec![]; if raid.plan == "lead" { for i in 0..8 { let p = dry(&rt, spread(away, i), away); guards.push(rt.lab_put(ONE, TWO, if i % 2 == 0 { UnitType::Infantry } else { UnitType::Archer }, p)); } }
    rt.capture_snapshot(); let mut before = roll(&rt, rt.get_snapshot().unwrap(), &mut prices); let began = before.clone(); let (mut they, mut we, mut rest) = (Cost::default(), Cost::default(), Cost::default());
    let had = s.entities.iter().filter(|e| e.owner == Some(TWO) && soldier(e)).count(); let (mut there, mut tied, mut abroad, mut out) = (0u64, 0usize, 0usize, false); let mut errand: Option<P> = None;
    for half in 0..seconds * 2 {
        let s = rt.get_snapshot().unwrap().clone(); let of = |ids: &[EntityId]| -> Vec<&EntitySnapshot> { s.entities.iter().filter(|e| ids.contains(&e.id)).collect() };
        let (raiders, theirs): (Vec<&EntitySnapshot>, Vec<&EntitySnapshot>) = (of(&men), s.entities.iter().filter(|e| e.owner == Some(TWO) && e.inside.is_none()).collect()); let centre = mid(&raiders.iter().map(|e| at(e)).collect::<Vec<_>>());
        let foes: Vec<&&EntitySnapshot> = theirs.iter().filter(|e| soldier(e)).collect(); let near = |p: P, r: f32| foes.iter().filter(|e| d(at(e), p) < r).count();
        // A person's hand: an order a second for all of them.
        if half % 2 == 0 && !raiders.is_empty() {
            let mut tell = |rt: &mut SimRuntime, command: GameCommand| { sequence += 1; let tick = rt.current_tick() + 1; rt.enqueue_commands(vec![StampedCommand { tick, player_id: ONE, sequence, command }]); };
            let ids: Vec<EntityId> = raiders.iter().map(|e| e.id).collect(); let to = |p: P| GameCommand::AttackMove { entities: ids.clone(), target_x: p.0, target_z: p.1 }; let walk = |p: P| GameCommand::Move { entities: ids.clone(), target_x: p.0, target_z: p.1, facing: None };
            let prey = theirs.iter().filter(|e| unit(e) == Some(UnitType::Citizen) && rt.territory().owner_at(at(e).0, at(e).1) == Some(TWO)).min_by(|a, b| d(at(a), centre).total_cmp(&d(at(b), centre)).then(a.id.cmp(&b.id))).map(|e| (e.id, at(e)));
            let busy = raiders.iter().filter(|e| e.combat.is_some_and(|c| c.in_range)).count() * 2 >= raiders.len();
            match raid.plan.as_str() {
                "hunt" => if !busy { tell(&mut rt, to(prey.map_or(home, |(_, p)| p))); },
                "run" => {
                    let pressed = near(centre, 8.) * 2 >= raiders.len();
                    if pressed { errand = Some(away); } else if d(centre, away) < 12. || near(centre, 16.) == 0 { errand = None; }
                    if let Some(p) = errand { if half % 4 == 0 { tell(&mut rt, walk(p)); } } else if let Some((id, _)) = prey.filter(|_| !busy) { tell(&mut rt, GameCommand::Attack { entities: ids.clone(), target: id }); }
                }
                "lead" => {
                    if near(centre, 9.) > 0 { errand = Some(away); } else if d(centre, away) < 6. && near(centre, 20.) == 0 { errand = None; }
                    match errand { Some(p) if near(centre, 14.) > 0 || d(centre, home) > edge + 4. => tell(&mut rt, walk(p)), Some(_) => tell(&mut rt, GameCommand::Stop { entities: ids.clone() }), None => tell(&mut rt, walk(ray(angle, 10.))) }
                }
                "dodge" => {
                    let goes = {
                        let ways = (0..16).map(|i| { let turn = i as f32 * 0.3927; (centre.0 + turn.cos() * 11., centre.1 + turn.sin() * 11.) }); let regions = rt.map().land_regions();
                        let open = |p: &P| rt.map().on_map(p.0, p.1) && regions.at(p.0, p.1) == regions.at(home.0, home.1) && rt.territory().owner_at(p.0, p.1) == Some(TWO); let gap = |p: P| foes.iter().map(|e| d(at(e), p)).fold(30f32, f32::min);
                        if d(centre, start) < 7. { Some(ray(angle, edge - 5.)) } else if gap(centre) < 11. { ways.filter(open).max_by(|a, b| gap(*a).total_cmp(&gap(*b))) } else { None }
                    };
                    if let Some(p) = goes { tell(&mut rt, walk(p)); }
                }
                "stand" => if half == 0 { tell(&mut rt, to(ray(angle, edge - 5.))); },
                _ => if half % 20 == 0 && !busy { let city = theirs.iter().filter(|e| town(e, TWO)).min_by(|a, b| d(at(a), centre).total_cmp(&d(at(b), centre))).map(|e| e.id); if let Some(target) = city { tell(&mut rt, to(home)); let foot: Vec<EntityId> = raiders.iter().filter(|e| near(at(e), 9.) == 0 && d(at(e), home) < 12.).map(|e| e.id).collect(); if !foot.is_empty() { tell(&mut rt, GameCommand::Attack { entities: foot, target }); } } },
            }
        }
        if half % 2 == 0 {
            if raiders.iter().any(|e| rt.territory().owner_at(at(e).0, at(e).1) == Some(TWO)) { there += 1; }
            tied += foes.iter().filter(|e| raiders.iter().any(|r| d(at(e), at(r)) < 14.)).count(); let far = foes.iter().filter(|e| s.entities.iter().filter(|t| town(t, TWO)).all(|t| d(at(e), at(t)) > 44.)).count(); abroad += far; out |= far >= 3;
        }
        for _ in 0..10 { rt.step(); }
        let now = roll(&rt, rt.get_snapshot().unwrap(), &mut prices);
        for (id, (owner, what, price, _)) in &before {
            let gone = match now.get(id) { None => true, Some((new, ..)) => new != owner }; if !gone { continue }
            let cost = if *owner == TWO { &mut they } else if men.contains(id) || guards.contains(id) { &mut we } else { &mut rest };
            match what { EntityType::Unit(u) if u.is_land_military() => { cost.soldiers += 1; cost.arms += price; } EntityType::Unit(UnitType::Citizen) => { cost.citizens += 1; cost.hands += price; } EntityType::Building(b) => { cost.houses += price; cost.cities += u32::from(*b == BuildingType::TownCenter); } _ => {} }
        }
        before = now;
    }
    // Wounds count for the share of the price that the health lost is, of soldiers who are still there; for those who were hurt before, only what is new.
    for (id, (owner, what, price, health)) in &before { if let EntityType::Unit(u) = what { if u.is_land_military() { let was = began.get(id).map_or(1., |b| b.3); let cost = if *owner == TWO { &mut they } else if men.contains(id) || guards.contains(id) { &mut we } else { &mut rest }; cost.arms += (was - health).max(0.) * price; } } }
    let sum = |c: Cost| format!("{} {:.0} {} {:.0} {:.0} {}", c.soldiers, c.arms, c.citizens, c.hands, c.houses, c.cities);
    let brought: f32 = men.iter().chain(&guards).filter_map(|id| began.get(id)).map(|r| r.2).sum();
    format!("had {had} they {} we {} rest {} brought {brought:.0} there {there} tied {tied} abroad {abroad} out {}", sum(they), sum(we), sum(rest), u8::from(out))
}
