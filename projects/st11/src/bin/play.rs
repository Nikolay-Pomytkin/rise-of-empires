// play key=value...: a match between computer opponents, and how it went, as one line of JSON (read.py reads them).
//   map=riverlands seed=77 level=hard n=1 (opponents of player 1) minutes=60 victory=capital every=5 (minutes between two looks)
// From the environment, besides what the simulation's switches read: SEAT1=<level> (a computer plays player 1),
//   GIFT=1:600:tech=granary_1/food=500,2:600:age=classical_age/Infantry=5   what a player is given, and at which second
use shared::*;
use sim::SimRuntime;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
#[derive(Default)]
struct Life {
    units: BTreeMap<u64, UnitType>, trained: BTreeMap<String, u32>, lost: BTreeMap<String, u32>, lost_worth: u64, first: BTreeMap<String, u64>,
    techs: Vec<(String, u64)>, ages: Vec<(u32, u64)>, out: Option<u64>, march: Option<u64>, gathered: [f64; 6], looks: Vec<String>, spent_research: u64, rares: BTreeSet<String>,
    known: BTreeSet<u64>, built: BTreeMap<String, u32>, raid: Option<Raid>, raids: Vec<String>,
}
/// An attack on somebody's town: from when five soldiers stand within 25 tiles of it until fewer than two have for half a minute.
struct Raid { from: u64, last: u64, peak: usize, mine: u64, theirs: u64 }
fn six(b: &ResourceBundle) -> String { format!("{:?}", ResourceType::ALL.map(|r| b.get(r))) }
fn minute(t: u64) -> String { format!("{:.2}", t as f64 / 1200.) }
fn map(of: &BTreeMap<String, u32>) -> String { format!("{{{}}}", of.iter().map(|(k, n)| format!("\"{k}\":{n}")).collect::<Vec<_>>().join(",")) }
/// Dry spots round a town center, a little way out: where soldiers given to a player stand.
fn spots_near(map: &GameMap, x: f32, z: f32) -> Vec<(f32, f32)> {
    let mut out = vec![]; for r in 5..12i32 { for dx in -r..=r { for dz in -r..=r { if dx.abs().max(dz.abs()) == r { let at = (x + dx as f32, z + dz as f32); if map.is_land(at.0, at.1) { out.push(at); } } } } } out
}
fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap(); let (map_name, level) = (opt("map", "riverlands"), opt("level", "hard"));
    let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-"); let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map_name).unwrap_or_else(|| panic!("no map {map_name}"));
    let victory = VictoryCondition::parse(&opt("victory", "capital")).unwrap(); let seed = num("seed", "77"); let every = num("every", "5") * 1200;
    let setup = SkirmishSetup { map: kind, victory, opening: Opening::Random, goals: opt("goals", "yes") == "yes", ..SkirmishSetup::against_ai(num("n", "1") as u8, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, seed, &setup); rt.capture_snapshot();
    let first = if std::env::var("SEAT1").is_ok() { 1 } else { rt.enqueue_commands(vec![StampedCommand { tick: 2, player_id: PlayerId(1), sequence: 0, command: GameCommand::Resign }]); 2u8 };
    let ages: Vec<String> = rt.tech_tree().ages.iter().map(|a| a.id.clone()).collect(); let order = |id: &str| 1 + ages.iter().position(|a| a == id).unwrap_or(0) as u32;
    let gifts: Vec<(u8, u64, String)> = std::env::var("GIFT").unwrap_or_default().split(',').filter(|g| !g.is_empty()).map(|g| { let mut p = g.splitn(3, ':'); (p.next().unwrap().parse().unwrap(), p.next().unwrap().parse::<u64>().unwrap() * 20, p.next().unwrap().to_owned()) }).collect();
    let mut lives: BTreeMap<u8, Life> = BTreeMap::new(); let mut end = None; let last = num("minutes", "60") * 1200; let mut taken: Vec<String> = vec![]; let mut holders: BTreeMap<u64, u8> = BTreeMap::new();
    let capitals: BTreeMap<u64, u8> = rt.get_snapshot().unwrap().players.iter().filter_map(|p| Some((p.capital?.0, p.id.0))).collect();
    let starts: BTreeMap<u8, [f32; 3]> = rt.get_snapshot().unwrap().entities.iter().filter(|e| capitals.contains_key(&e.id.0)).map(|e| (e.owner.unwrap().0, e.position)).collect();
    let began = std::time::Instant::now(); let mut sequence = 1_000_000;
    while rt.current_tick() < last {
        let now = rt.current_tick(); let due: Vec<(u8, String)> = gifts.iter().filter(|g| g.1 == now).map(|g| (g.0, g.2.clone())).collect();
        for (player, what) in &due { for item in what.split('/') { let (key, value) = item.split_once('=').unwrap();
            if let Some(kind) = UnitType::ALL.into_iter().find(|u| format!("{u:?}") == key) { let at = starts[player]; let mut spots = spots_near(rt.map(), at[0], at[2]).into_iter(); for _ in 0..value.parse::<u32>().unwrap() { rt.lab_unit(kind, PlayerId(*player), spots.next().unwrap()); } continue }
            match key { "tech" | "age" => rt.lab_research(PlayerId(*player), value),
                _ => { let mut r = ResourceBundle::ZERO; let n = value.parse().unwrap(); match key { "food" => r.food = n, "wood" => r.wood = n, "stone" => r.stone = n, "gold" => r.gold = n, "knowledge" => r.knowledge = n, "oil" => r.oil = n, _ => panic!("GIFT {key}") }
                    sequence += 1; rt.enqueue_commands(vec![StampedCommand { tick: now + 1, player_id: PlayerId(*player), sequence, command: GameCommand::GrantResources { resources: r } }]); } } } }
        rt.step(); let t = rt.current_tick(); if t % 20 != 0 { continue }
        rt.capture_snapshot(); let s = rt.get_snapshot().unwrap(); let look = t % every == 0;
        let towns: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter) && e.construction.is_none()).collect();
        for c in &towns { let owner = c.owner.unwrap().0; if let Some(was) = holders.insert(c.id.0, owner) { if was != owner { taken.push(format!("[{},{was},{owner},{}]", minute(t), u8::from(capitals.contains_key(&c.id.0)))); } } }
        for p in s.players.iter().filter(|p| p.id.0 >= first) {
            let l = lives.entry(p.id.0).or_default(); let age = order(&p.current_age.0); if l.ages.last().is_none_or(|x| x.0 < age) { l.ages.push((age, t)); if let Some(a) = rt.tech_tree().get_age(&p.current_age.0) { l.spent_research += u64::from(a.cost.total()); } }
            if p.status == PlayerStatus::Defeated { if l.out.is_none() { l.out = Some(t); } continue }
            for id in p.researched_techs.iter().skip(l.techs.len()) { l.techs.push((id.clone(), t)); l.spent_research += u64::from(rt.tech_tree().get_tech(id).map_or(0, |d| d.cost.total())); }
            for (i, r) in ResourceType::ALL.into_iter().enumerate() { l.gathered[i] += f64::from(p.income.get(r)) / 60.; }
            for r in &p.rares { l.rares.insert(format!("{r:?}")); }
            let mut alive: BTreeMap<u64, UnitType> = BTreeMap::new(); let mut built: BTreeMap<BuildingType, u32> = BTreeMap::new(); let (mut army, mut others, mut buildings) = (0u64, 0u64, 0u64); let mut wonders = 0; let mut hands = [0u32; 6];
            for e in s.entities.iter().filter(|e| e.owner == Some(p.id)) { match e.entity_type {
                EntityType::Unit(u) => { alive.insert(e.id.0, u); if look { let price = u64::from(rt.lab_unit_price(p.id, u).total()); if u.is_military() { army += price } else { others += price } } }
                EntityType::Building(b) if e.construction.is_none() => { *built.entry(b).or_default() += 1; if l.known.insert(e.id.0) { *l.built.entry(format!("{b:?}")).or_default() += 1; } l.first.entry(format!("{b:?}")).or_insert(t); if b.is_wonder() { wonders += 1; } if let Some(w) = &e.workplace { hands[ResourceType::ALL.iter().position(|r| *r == w.resource).unwrap()] += w.workers; } if look { buildings += u64::from(rt.building_def(b).map_or(0, |d| d.cost.total())); } }
                _ => {} } }
            for (id, u) in &alive { if !l.units.contains_key(id) { *l.trained.entry(format!("{u:?}")).or_default() += 1; } }
            for (id, u) in &l.units { if !alive.contains_key(id) { *l.lost.entry(format!("{u:?}")).or_default() += 1; l.lost_worth += u64::from(rt.lab_unit_price(p.id, *u).total()); } }
            l.units = alive;
            if l.march.is_none() { let mine: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(p.id) && matches!(e.entity_type, EntityType::Unit(u) if u.is_land_military())).collect();
                let near = towns.iter().any(|c| c.owner.is_some_and(|o| o != p.id && o.0 >= first) && mine.iter().filter(|e| distance(e.position[0], e.position[2], c.position[0], c.position[2]) < 30.).count() >= 2); if near { l.march = Some(t); } }
            if look { let n = |u: UnitType| l.units.values().filter(|x| **x == u).count(); use UnitType::*; let stock = p.resources;
                l.looks.push(format!("[{},{age},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{army},{others},{buildings},{},{},{},{:.0},{},{},{wonders},{},{},{},{hands:?}]", t / 1200, p.population, p.population_cap, n(Citizen), n(Scholar), n(Infantry), n(Archer), n(Cavalry), n(MountedArcher), n(Catapult), n(Trebuchet), n(Warship), n(HeavyWarship), n(FishingBoat), n(Caravan), n(Merchant),
                    built.get(&BuildingType::TownCenter).copied().unwrap_or(0), p.land_share, p.settled_share, l.spent_research, stock.total(), p.income.total(), l.gathered.iter().sum::<f64>(), l.lost_worth, p.looted.total(), p.trade_roads.len(), six(&p.income), six(&stock))); }
        }
        let lost: BTreeMap<u8, u64> = lives.iter().map(|(id, l)| (*id, l.lost_worth)).collect(); let over = |r: &Raid, mine: u64, theirs: u64| format!("[{},{},{},{},{}]", minute(r.from), (r.last - r.from) / 20, r.peak, mine - r.mine, theirs - r.theirs);
        for (id, l) in lives.iter_mut() {
            let theirs: u64 = lost.iter().filter(|(o, _)| **o != *id).map(|(_, w)| w).sum(); let mine = l.lost_worth;
            let near = if l.out.is_some() { 0 } else { s.entities.iter().filter(|e| e.owner == Some(PlayerId(*id)) && matches!(e.entity_type, EntityType::Unit(u) if u.is_land_military()) && towns.iter().any(|c| c.owner.is_some_and(|o| o.0 != *id && o.0 >= first) && distance(e.position[0], e.position[2], c.position[0], c.position[2]) < 25.)).count() };
            match &mut l.raid { None if near >= 5 => l.raid = Some(Raid { from: t, last: t, peak: near, mine, theirs }), Some(r) if near >= 2 => { r.last = t; r.peak = r.peak.max(near); } Some(r) if t - r.last > 600 => { let line = over(r, mine, theirs); l.raids.push(line); l.raid = None; } _ => {} }
        }
        if let Some(p) = s.players.iter().find(|p| p.status == PlayerStatus::Won) { end = Some((t, p.id.0)); for (id, l) in lives.iter_mut() { if let Some(r) = l.raid.take() { let theirs: u64 = lost.iter().filter(|(o, _)| **o != *id).map(|(_, w)| w).sum(); let line = over(&r, l.lost_worth, theirs); l.raids.push(line); } } break }
    }
    let t = rt.current_tick(); let s = rt.get_snapshot().unwrap(); let mut out = String::new(); let when = |x: Option<u64>| x.map_or("null".into(), minute);
    write!(out, "{{\"map\":\"{map_name}\",\"seed\":{seed},\"level\":\"{level}\",\"n\":{},\"victory\":\"{}\",\"end\":{},\"winner\":{},\"taken\":[{}],\"seconds\":{:.1},\"players\":[", s.players.len(), victory.label(), minute(t), end.map_or(0, |e| e.1), taken.join(","), began.elapsed().as_secs_f32()).unwrap();
    for (i, (id, l)) in lives.iter().enumerate() { let p = s.players.iter().find(|p| p.id.0 == *id).unwrap(); let at = starts.get(id).copied().unwrap_or_default();
        write!(out, "{}{{\"id\":{id},\"ruler\":\"{}\",\"style\":\"{}\",\"start\":[{:.0},{:.0}],\"out\":{},\"march\":{},\"goals\":{},\"rares\":[{}],\"ages\":[{}],\"trained\":{},\"lost\":{},\"built\":{},\"raids\":[{}],\"gathered\":[{}],\"first\":{{{}}},\"techs\":[{}],\"looks\":[{}]}}", if i > 0 { "," } else { "" },
            p.ruler.as_ref().map_or("-".into(), |r| r.leader.0.clone()), rt.lab_style(PlayerId(*id)), at[0], at[2], when(l.out), when(l.march), p.goals.len(), l.rares.iter().map(|r| format!("\"{r}\"")).collect::<Vec<_>>().join(","),
            l.ages.iter().map(|(a, t)| format!("[{a},{}]", minute(*t))).collect::<Vec<_>>().join(","), map(&l.trained), map(&l.lost), map(&l.built), l.raids.join(","), l.gathered.iter().map(|g| format!("{g:.0}")).collect::<Vec<_>>().join(","),
            l.first.iter().map(|(b, t)| format!("\"{b}\":{}", minute(*t))).collect::<Vec<_>>().join(","), l.techs.iter().map(|(id, t)| format!("[\"{id}\",{}]", minute(*t))).collect::<Vec<_>>().join(","), l.looks.join(",")).unwrap(); }
    println!("{out}]}}"); println!("END {map_name} {seed} {level} at {} {}", minute(t), end.map_or("nobody".into(), |(_, p)| format!("p{p}")));
}
