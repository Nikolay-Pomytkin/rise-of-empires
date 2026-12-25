// standstill key=value...: a match between computer opponents only (up to eight: n= is how many besides player 1), told so that standstill.py finds whoever stands still, and why.
//   map=riverlands seed=77 level=hard n=3 minutes=60 victory=capital every=5   (LEVELS=hard,easy,... SEAT1=... STYLES=2:Merchant,... OLD=... UNDO=... as for arena)
// AT: what each player has every five minutes, with what its stores hold. HAS: its buildings. DID: what it ordered since the last such line. WHY: what each step of one decision came to then
// (from patch_standstill.py). WAVE: every wave that sets out.
use shared::*;
use sim::SimRuntime;
use std::collections::BTreeMap;
fn clock(t: u64) -> String { format!("{}:{:02}", t / 1200, t / 20 % 60) }
fn unit(e: &EntitySnapshot) -> Option<UnitType> { match e.entity_type { EntityType::Unit(u) => Some(u), _ => None } }
fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap(); let (map, level) = (opt("map", "riverlands"), opt("level", "hard"));
    let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-"); let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap_or_else(|| panic!("no map {map}"));
    let victory = match opt("victory", "capital").as_str() { "territory" => VictoryCondition::Territory, "wonders" => VictoryCondition::Wonders, "conquest" => VictoryCondition::Conquest, _ => VictoryCondition::Capital };
    let n = num("n", "3") as u8; if std::env::var("SEAT1").is_err() { std::env::set_var("SEAT1", &level); }
    let setup = SkirmishSetup { map: kind, victory, ..SkirmishSetup::against_ai(n, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, num("seed", "77"), &setup); rt.capture_snapshot();
    let ages: Vec<String> = rt.tech_tree().ages.iter().map(|a| a.id.clone()).collect(); let order = |id: &str| 1 + ages.iter().position(|a| a == id).unwrap_or(0) as u32;
    let (last, every) = (num("minutes", "60") * 1200, num("every", "5") * 1200); let mut end = None; let mut out: BTreeMap<u8, u64> = BTreeMap::new(); let mut aged: BTreeMap<u8, Vec<(u32, u64)>> = BTreeMap::new();
    for (p, l) in rt.ai_players() { println!("LEVEL p{} {}", p.0, format!("{l:?}").to_lowercase()); }
    while rt.current_tick() < last {
        rt.step(); let t = rt.current_tick(); if t % 20 != 0 { continue }
        let s = rt.get_snapshot().unwrap();
        for p in &s.players { let age = order(&p.current_age.0); let had = aged.entry(p.id.0).or_default(); if had.last().is_none_or(|x| x.0 < age) { had.push((age, t)); } if p.status == PlayerStatus::Defeated { out.entry(p.id.0).or_insert(t); } }
        if t % every == 0 { for p in s.players.iter().filter(|p| p.status == PlayerStatus::Playing) {
            let mine: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(p.id)).collect(); let c = |f: &dyn Fn(UnitType) -> bool| mine.iter().filter(|e| unit(e).is_some_and(f)).count();
            let mut has: BTreeMap<String, (u32, u32)> = BTreeMap::new(); for e in &mine { if let EntityType::Building(b) = e.entity_type { let x = has.entry(format!("{b:?}")).or_default(); if e.construction.is_none() { x.0 += 1 } else { x.1 += 1 } } }
            let (r, m, i) = (&p.resources, &p.storage, &p.income); let buildings: u32 = has.iter().filter(|(b, _)| !b.contains("Wall") && !b.contains("Gate")).map(|(_, x)| x.0).sum();
            println!("AT {} p{} age {} pop {}/{} citizens {} soldiers {} engines {} scholars {} boats {} caravans {} merchants {} ships {} scouts {} cities {} buildings {} techs {} | f {} w {} s {} g {} k {} o {} | store f {} w {} s {} g {} k {} o {} | income {} {} {} {} {} {}", clock(t), p.id.0, order(&p.current_age.0), p.population, p.population_cap,
                c(&|u| u == UnitType::Citizen), c(&|u| u.is_land_military()), c(&|u| matches!(u, UnitType::Catapult | UnitType::Trebuchet)), c(&|u| u == UnitType::Scholar), c(&|u| u == UnitType::FishingBoat), c(&|u| u == UnitType::Caravan), c(&|u| u == UnitType::Merchant), c(&|u| matches!(u, UnitType::Warship | UnitType::HeavyWarship)), c(&|u| u == UnitType::Scout),
                has.get("TownCenter").map_or(0, |x| x.0), buildings, p.researched_techs.len(), r.food, r.wood, r.stone, r.gold, r.knowledge, r.oil, m.food, m.wood, m.stone, m.gold, m.knowledge, m.oil, i.food, i.wood, i.stone, i.gold, i.knowledge, i.oil);
            println!("HAS {} p{} {}", clock(t), p.id.0, has.iter().map(|(b, x)| if x.1 > 0 { format!("{b}:{}+{}", x.0, x.1) } else { format!("{b}:{}", x.0) }).collect::<Vec<_>>().join(" "));
        } }
        if let Some(p) = s.players.iter().find(|p| p.status == PlayerStatus::Won) { end = Some((t, p.id.0)); break }
    }
    let t = rt.current_tick(); let s = rt.get_snapshot().unwrap().clone();
    let price = |rt: &SimRuntime, e: &EntitySnapshot| match e.entity_type { EntityType::Building(b) => rt.building_def(b).map_or(0, |d| d.cost.total()), EntityType::Unit(_) => rt.lab_price(e.id), _ => 0 };
    for p in &s.players { let mine: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(p.id) && e.construction.is_none()).collect(); let worth: u32 = mine.iter().map(|e| price(&rt, e)).sum();
        println!("STANDS p{} {} cities {} people {} soldiers {} worth {worth} age {} ruler {}", p.id.0, if p.status == PlayerStatus::Defeated { "out" } else { "in" }, mine.iter().filter(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter)).count(), p.population, mine.iter().filter(|e| unit(e).is_some_and(|u| u.is_land_military())).count(), order(&p.current_age.0), p.ruler.as_ref().map_or("-".into(), |r| r.leader.0.clone())); }
    println!("END {map} {} {level} {n} at {} {}", opt("seed", "77"), clock(t), end.map_or("nobody".into(), |(_, p)| format!("p{p}")));
    for p in &s.players { println!("LIFE p{} scout - hired 0 lost 0 | found first - all - of 0 | dock - | marched - | out {} | ages {}", p.id.0, out.get(&p.id.0).map_or("-".into(), |t| clock(*t)), aged[&p.id.0].iter().map(|(a, t)| format!("{a}@{}", clock(*t))).collect::<Vec<_>>().join(" ")); }
}
