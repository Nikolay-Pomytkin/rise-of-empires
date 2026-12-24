// arena key=value...: a match between computer opponents (player 1 gives up at the start unless SEAT1 is set), and how it went.
//   map=riverlands seed=77 level=hard n=3 minutes=60 victory=capital log=1 (a line for each player every 5 minutes)
use shared::*;
use sim::SimRuntime;
use std::collections::{BTreeMap, BTreeSet};
type P = (f32, f32);
fn d(a: P, b: P) -> f32 { distance(a.0, a.1, b.0, b.1) }
fn at(e: &EntitySnapshot) -> P { (e.position[0], e.position[2]) }
fn clock(t: u64) -> String { format!("{}:{:02}", t / 1200, t / 20 % 60) }
fn is(e: &EntitySnapshot, b: BuildingType) -> bool { e.entity_type == EntityType::Building(b) }
fn done(e: &EntitySnapshot) -> bool { e.construction.is_none() }
fn unit(e: &EntitySnapshot) -> Option<UnitType> { match e.entity_type { EntityType::Unit(u) => Some(u), _ => None } }
#[derive(Default)]
struct Life { found: BTreeMap<u8, u64>, scouts: BTreeSet<u64>, scouts_lost: u32, scout: Option<u64>, march: Option<u64>, out: Option<u64>, taken: u32, dock: Option<u64>, ages: Vec<(u32, u64)>, had: BTreeSet<u64>, riding: BTreeMap<u64, P>, built: BTreeMap<String, u64>, trained: BTreeMap<String, BTreeSet<u64>> }
fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap(); let (map, level) = (opt("map", "riverlands"), opt("level", "hard"));
    let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-"); let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap_or_else(|| panic!("no map {map}"));
    let victory = match opt("victory", "capital").as_str() { "territory" => VictoryCondition::Territory, "wonders" => VictoryCondition::Wonders, "conquest" => VictoryCondition::Conquest, _ => VictoryCondition::Capital };
    let setup = SkirmishSetup { map: kind, victory, opening: if opt("opening", "random") == "waterside" { Opening::Waterside } else { Opening::Random }, ..SkirmishSetup::against_ai(num("n", "3") as u8, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, num("seed", "77"), &setup); rt.capture_snapshot();
    // IDLE=1: player 1 is there and does nothing. SEAT1=<level>: a computer plays it. Neither: it gives up at once.
    let idle = std::env::var("IDLE").is_ok();
    let first = if std::env::var("SEAT1").is_ok() || idle { 1 } else { rt.enqueue_commands(vec![StampedCommand { tick: 2, player_id: PlayerId(1), sequence: 0, command: GameCommand::Resign }]); 2 };
    let log = num("log", "0") == 1; let ages: Vec<String> = rt.tech_tree().ages.iter().map(|a| a.id.clone()).collect(); let order = |id: &str| 1 + ages.iter().position(|a| a == id).unwrap_or(0) as u32;
    let mut lives: BTreeMap<u8, Life> = BTreeMap::new(); let mut end = None; let last = num("minutes", "60") * 1200;
    let price = |rt: &SimRuntime, e: &EntitySnapshot| match e.entity_type { EntityType::Building(b) => rt.building_def(b).map_or(0, |d| d.cost.total()), EntityType::Unit(_) => rt.lab_price(e.id), _ => 0 };
    let mut slow: Vec<f32> = vec![];
    while rt.current_tick() < last {
        let began = std::time::Instant::now(); rt.step(); slow.push(began.elapsed().as_secs_f32() * 1000.); let t = rt.current_tick(); if t % 20 != 0 { continue }
        let s = rt.get_snapshot().unwrap().clone();
        let towns: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| is(e, BuildingType::TownCenter) && done(e)).collect();
        for p in s.players.iter().filter(|p| p.id.0 >= first) {
            let l = lives.entry(p.id.0).or_default(); let age = order(&p.current_age.0); if l.ages.last().is_none_or(|x| x.0 < age) { l.ages.push((age, t)); }
            if p.status == PlayerStatus::Defeated { l.out.get_or_insert(t); continue }
            let mine: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(p.id)).collect();
            let scouts: BTreeSet<u64> = mine.iter().filter(|e| unit(e) == Some(UnitType::Scout)).map(|e| e.id.0).collect();
            for (id, was) in l.riding.iter().filter(|(id, _)| !scouts.contains(id)) {
                let nearest = |f: &dyn Fn(&EntitySnapshot) -> bool| s.entities.iter().filter(|e| e.owner.is_some_and(|o| o != p.id && o.0 >= first) && f(e)).map(|e| d(at(e), *was)).fold(999f32, f32::min);
                let about = s.entities.iter().filter(|e| e.owner.is_some_and(|o| o != p.id && o.0 >= first) && unit(e).is_some_and(|u| u.is_military()) && d(at(e), *was) < 12.).count();
                println!("LOST p{} s{id} {} at {:.0},{:.0} town {:.0} castle {:.0} soldiers {about} archer {:.0} rider {:.0} mounted-archer {:.0} warship {:.0} footman {:.0}", p.id.0, clock(t), was.0, was.1, nearest(&|e| is(e, BuildingType::TownCenter)), nearest(&|e| is(e, BuildingType::Castle)), nearest(&|e| unit(e) == Some(UnitType::Archer)), nearest(&|e| unit(e) == Some(UnitType::Cavalry)), nearest(&|e| unit(e) == Some(UnitType::MountedArcher)), nearest(&|e| unit(e).is_some_and(|u| matches!(u, UnitType::Warship | UnitType::HeavyWarship))), nearest(&|e| unit(e) == Some(UnitType::Infantry)));
            }
            l.riding = mine.iter().filter(|e| unit(e) == Some(UnitType::Scout)).map(|e| (e.id.0, at(e))).collect();
            if !scouts.is_empty() { l.scout.get_or_insert(t); } l.scouts.extend(&scouts); l.scouts_lost = (l.scouts.len() - scouts.len()) as u32;
            if mine.iter().any(|e| is(e, BuildingType::Dockyard) && done(e)) { l.dock.get_or_insert(t); }
            for e in mine.iter().filter(|e| done(e)) { match e.entity_type { EntityType::Building(b) => { l.built.entry(format!("{b:?}")).or_insert(t); } EntityType::Unit(u) => { l.trained.entry(format!("{u:?}")).or_default().insert(e.id.0); } _ => {} } }
            if t % 100 == 0 { for r in towns.iter().filter(|r| r.owner.is_some_and(|o| o != p.id && o.0 >= first)) { let o = r.owner.unwrap().0; if l.found.contains_key(&o) { continue }
                let (x, z) = at(r); if (-22..=22).step_by(4).any(|dz| (-22..=22).step_by(4).any(|dx| dx * dx + dz * dz <= 440 && rt.has_seen(p.id, x as i32 + dx, z as i32 + dz))) { l.found.insert(o, t); } } }
            if l.march.is_none() { let there = mine.iter().filter(|e| unit(e).is_some_and(|u| u.is_land_military())).filter(|e| towns.iter().any(|r| r.owner.is_some_and(|o| o != p.id && o.0 >= first) && d(at(e), at(r)) < 30.)).count(); if there >= 2 { l.march = Some(t); } }
            for c in towns.iter().filter(|c| c.owner == Some(p.id)) { l.had.insert(c.id.0); }
        }
        if log && t % 6000 == 0 { for p in s.players.iter().filter(|p| p.status == PlayerStatus::Playing && p.id.0 >= first) { let c = |f: &dyn Fn(UnitType) -> bool| s.entities.iter().filter(|e| e.owner == Some(p.id) && unit(e).is_some_and(f)).count();
            println!("AT {} p{} age {} pop {}/{} citizens {} inf {} arc {} cav {} mar {} eng {} ships {} scouts {} cities {} | f {} w {} s {} g {} | income {}", clock(t), p.id.0, order(&p.current_age.0), p.population, p.population_cap, c(&|u| u == UnitType::Citizen), c(&|u| u == UnitType::Infantry), c(&|u| u == UnitType::Archer), c(&|u| u == UnitType::Cavalry), c(&|u| u == UnitType::MountedArcher), c(&|u| matches!(u, UnitType::Catapult | UnitType::Trebuchet)), c(&|u| matches!(u, UnitType::Warship | UnitType::HeavyWarship)), c(&|u| u == UnitType::Scout),
                towns.iter().filter(|e| e.owner == Some(p.id)).count(), p.resources.food, p.resources.wood, p.resources.stone, p.resources.gold, p.income.total()); } }
        if let Some(p) = s.players.iter().find(|p| p.status == PlayerStatus::Won) { end = Some((t, p.id.0)); break }
    }
    let t = rt.current_tick(); let s = rt.get_snapshot().unwrap().clone(); let when = |x: Option<u64>| x.map_or("-".into(), clock);
    for p in &s.players { if p.id.0 < first { continue } let mine: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(p.id) && done(e)).collect(); let worth: u32 = mine.iter().map(|e| price(&rt, e)).sum();
        println!("STANDS p{} {} cities {} people {} soldiers {} worth {worth} age {} ruler {}", p.id.0, if p.status == PlayerStatus::Defeated { "out" } else { "in" }, mine.iter().filter(|e| is(e, BuildingType::TownCenter)).count(), p.population, mine.iter().filter(|e| unit(e).is_some_and(|u| u.is_land_military())).count(), order(&p.current_age.0), p.ruler.as_ref().map_or("-".into(), |r| r.leader.0.clone())); }
    println!("END {map} {} {level} {} at {} {}", opt("seed", "77"), opt("n", "3"), clock(t), end.map_or("nobody".into(), |(_, p)| format!("p{p}")));
    for (p, l) in &lives { let mut found: Vec<u64> = l.found.values().copied().collect(); found.sort_unstable();
        println!("LIFE p{p} scout {} hired {} lost {} | found first {} all {} of {} | dock {} | marched {} | out {} | ages {}", when(l.scout), l.scouts.len(), l.scouts_lost, when(found.first().copied()), when(found.last().copied()), found.len(), when(l.dock), when(l.march), when(l.out), l.ages.iter().map(|(a, t)| format!("{a}@{}", clock(*t))).collect::<Vec<_>>().join(" ")); }
    for (p, l) in &lives { let mut built: Vec<_> = l.built.iter().map(|(b, t)| (*t, b)).collect(); built.sort(); println!("BUILT p{p} {}", built.iter().map(|(t, b)| format!("{b}@{}", clock(*t))).collect::<Vec<_>>().join(" "));
        println!("TRAINED p{p} {}", l.trained.iter().map(|(u, ids)| format!("{u}:{}", ids.len())).collect::<Vec<_>>().join(" ")); }
    let total: f32 = slow.iter().sum(); slow.sort_by(f32::total_cmp); let q = |f: f64| slow[((slow.len() - 1) as f64 * f) as usize];
    let w = sim::systems::lab_times(); let each = |i: usize| w[i] as f64 / (w[i + 3].max(1)) as f64;
    println!("AI looks {} at {:.0} us, looks with a view {} at {:.0} us, decisions {} at {:.0} us; a tick {:.1} us looking, {:.1} deciding", w[3], each(0), w[4], each(1), w[5], each(2), (w[0] + (w[1] as f64 * (1. - each(0) / each(1).max(0.001))) as u64) as f64 / t as f64, w[2] as f64 / t as f64);
    println!("COST average {:.3} ms, 99% {:.2}, 99.9% {:.2}, slowest {:.2}, all {:.1} s", total / slow.len() as f32, q(0.99), q(0.999), q(1.0), total / 1000.);
}
