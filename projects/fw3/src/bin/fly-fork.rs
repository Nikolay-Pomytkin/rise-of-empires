// fly-fork key=value...: what single parts of how opponents fly bring. A match between computers goes on until minute `from`, and from moments of it the next `seconds` are played once for each entry of `off`,
// with that part switched off (parts.py in the project's copy says what they are; "a+b" is both, "none" leaves everything on), from exactly the same state.
//   map=riverlands seed=77 level=hard n=3 victory=capital from=36 to=56 every=5 seconds=300 off=none,remembered,helps+citybombs
//   at=minutes  a moment every `every` minutes, the parts off for everyone
//   at=assaults the moment, 10 to 20 seconds before, whenever an army closes in on a city that its owner's squadrons reach: the parts off for that player only
// FORK map seed level when parts who | hash | for each player: number raids sent lost destroyed worth paid suffered, worth at the start and the end, cities at the start and the end, soldiers' worth they lost, airfields squadrons
//   guns at the end | in assaults: the city's owner, and the second it was taken in ("-": it wasn't)
use shared::*;
use sim::SimRuntime;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
#[derive(Default, Clone)]
struct Tally { raids: u32, sent: u32, lost: u32, hit: u32, worth: u32, paid: u32, suffered: u32, before: u32, after: u32, cities: u32, cities_after: u32, fallen: u32, fields: u32, squadrons: u32, guns: u32 }
struct Raid { owner: u8, target: EntityId, victim: u8, worth: u32, began: u64, left: BTreeSet<u64>, dropped: u32 }
fn is(e: &EntitySnapshot, b: BuildingType) -> bool { e.entity_type == EntityType::Building(b) }
fn price(rt: &SimRuntime, e: &EntitySnapshot) -> u32 { match e.entity_type { EntityType::Building(b) => rt.building_def(b).map_or(0, |d| d.cost.total()), EntityType::Unit(_) => rt.lab_price(e.id), _ => 0 } }

fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string(); let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap();
    let (map, level, seed) = (opt("map", "riverlands"), opt("level", "hard"), num("seed", "77")); let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-");
    let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap_or_else(|| panic!("no map {map}"));
    if std::env::var("SEAT1").is_err() { std::env::set_var("SEAT1", &level); }
    let victory = match opt("victory", "capital").as_str() { "territory" => VictoryCondition::Territory, "wonders" => VictoryCondition::Wonders, "conquest" => VictoryCondition::Conquest, _ => VictoryCondition::Capital };
    let setup = SkirmishSetup { map: kind, victory, opening: Opening::Random, ..SkirmishSetup::against_ai(num("n", "3") as u8, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, seed, &setup); sim::lab_switch("none", &[]);
    let (from, to, every, seconds) = (num("from", "36") * 1200, num("to", "56") * 1200, num("every", "5") * 1200, num("seconds", "300")); let off: Vec<String> = opt("off", "none,raids").split(',').map(String::from).collect(); let assaults = opt("at", "minutes") == "assaults";
    let mut kept: VecDeque<sim::SavedMatch> = VecDeque::new(); let mut last: BTreeMap<(u8, u64), u64> = BTreeMap::new();
    while rt.current_tick() < to {
        rt.step(); let t = rt.current_tick(); if t % 20 != 0 { continue }
        let s = rt.get_snapshot().unwrap(); if s.players.iter().any(|p| p.status == PlayerStatus::Won) { println!("OVER at minute {}", t / 1200); break }
        let clock = format!("{}:{:02}", t / 1200, t / 20 % 60);
        if assaults {
            let begun: Vec<(u8, u64)> = sim::lab_assaults().into_iter().filter(|(p, city, now)| last.insert((*p, *city), *now).is_none_or(|was| was + 1200 < *now)).map(|(p, city, _)| (p, city)).collect();
            if t >= from { if let Some(saved) = kept.front() { for (p, city) in begun {
                let owner = s.entities.iter().find(|e| e.id.0 == city).and_then(|e| e.owner).map_or(0, |o| o.0);
                for parts in &off { println!("FORK {map} {seed} {level} {clock} {parts} {p} | {} {owner}", play(saved, parts, &[p], seconds, Some((city, p)))); }
                sim::lab_switch("none", &[]); sim::lab_assaults();
            } } }
            if t % 200 == 0 && t + 400 >= from { kept.push_back(rt.save().expect("a match")); if kept.len() > 2 { kept.pop_front(); } }
            continue;
        }
        if t < from || (t - from) % every != 0 { continue }
        let playing = |p: PlayerId| s.players.iter().any(|q| q.id == p && q.status == PlayerStatus::Playing);
        if opt("anyway", "0") == "0" && !s.entities.iter().any(|e| e.air.is_some() && e.owner.is_some_and(playing)) { continue }
        let saved = rt.save().expect("a match");
        for parts in &off { println!("FORK {map} {seed} {level} {clock} {parts} 0 | {}", play(&saved, parts, &[], seconds, None)); }
        sim::lab_switch("none", &[]);
    }
    println!("END {map} {seed} {level}");
}

/// The next `seconds` from `saved` with `parts` off for `who`; with a city and who wants it, when they have it.
fn play(saved: &sim::SavedMatch, parts: &str, who: &[u8], seconds: u64, wanted: Option<(u64, u8)>) -> String {
    let mut rt = SimRuntime::restore(saved).unwrap_or_else(|_| panic!("can't carry on")); sim::lab_switch(parts, who); rt.capture_snapshot(); let mut taken = None; let began = rt.current_tick();
    let mut tally: BTreeMap<u8, Tally> = BTreeMap::new(); let mut flying: BTreeMap<u64, bool> = BTreeMap::new(); let mut prices: BTreeMap<u64, u32> = BTreeMap::new(); let mut raids: Vec<Raid> = vec![];
    { let s = rt.get_snapshot().unwrap(); for p in s.players.iter().filter(|p| p.status == PlayerStatus::Playing) { tally.insert(p.id.0, Tally::default()); }
      for e in s.entities.iter().filter(|e| e.construction.is_none()) { if let Some(l) = e.owner.and_then(|o| tally.get_mut(&o.0)) { l.before += price(&rt, e); if is(e, BuildingType::TownCenter) { l.cities += 1; } } }
      for e in s.entities.iter().filter(|e| e.air.is_some_and(|a| a.phase.airborne())) { flying.insert(e.id.0, e.air.unwrap().laden); } }
    let mut soldiers: BTreeMap<u64, (u8, u32)> = BTreeMap::new();
    for _ in 0..seconds * 20 {
        rt.step(); let t = rt.current_tick(); let s = rt.get_snapshot().unwrap();
        let squads: BTreeMap<u64, &EntitySnapshot> = s.entities.iter().filter(|e| e.air.is_some()).map(|e| (e.id.0, e)).collect();
        let gone: Vec<u64> = flying.keys().filter(|id| !squads.contains_key(id)).copied().collect();
        for id in gone { flying.remove(&id); for r in raids.iter_mut().filter(|r| r.left.contains(&id)) { r.left.remove(&id); if let Some(l) = tally.get_mut(&r.owner) { l.lost += 1; l.paid += prices.get(&id).copied().unwrap_or(260); } } }
        for (id, e) in &squads { prices.entry(*id).or_insert_with(|| rt.lab_price(e.id)); let air = e.air.unwrap(); let me = e.owner.unwrap().0; let was = flying.insert(*id, air.laden); let Some(l) = tally.get_mut(&me) else { continue };
            if air.laden && was != Some(true) && air.phase.airborne() { l.sent += 1; l.paid += 10; let target = air.target.unwrap_or(EntityId(0));
                match raids.iter_mut().find(|r| r.owner == me && r.target == target && t < r.began + 60) { Some(r) => { r.left.insert(*id); } None => {
                    let thing = s.entities.iter().find(|e| e.id == target); let (worth, victim) = thing.map_or((0, 0), |e| (price(&rt, e) + s.entities.iter().filter(|u| u.inside == Some(e.id)).map(|u| rt.lab_price(u.id)).sum::<u32>(), e.owner.map_or(0, |o| o.0)));
                    l.raids += 1; raids.push(Raid { owner: me, target, victim, worth, began: t, left: [*id].into(), dropped: 0 }); } } }
            if was == Some(true) && !air.laden { for r in raids.iter_mut().filter(|r| r.left.contains(id)) { r.dropped += 1; } }
            if !air.phase.airborne() { for r in raids.iter_mut() { r.left.remove(id); } if !air.laden { flying.insert(*id, false); } } }
        let (over, on): (Vec<Raid>, Vec<Raid>) = raids.drain(..).partition(|r| r.left.is_empty() && t > r.began + 60); raids = on;
        for r in over { if r.target.0 != 0 && r.dropped > 0 && !s.entities.iter().any(|e| e.id == r.target) { if let Some(l) = tally.get_mut(&r.owner) { l.hit += 1; l.worth += r.worth; } if let Some(l) = tally.get_mut(&r.victim) { l.suffered += r.worth; } } }
        if t % 20 == 0 { let now: BTreeMap<u64, (u8, u32)> = s.entities.iter().filter(|e| matches!(e.entity_type, EntityType::Unit(u) if u.is_land_military())).filter_map(|e| Some((e.id.0, (e.owner?.0, *prices.entry(e.id.0).or_insert_with(|| rt.lab_price(e.id)))))).collect();
            for (id, (owner, worth)) in &soldiers { if !now.contains_key(id) { if let Some(l) = tally.get_mut(owner) { l.fallen += worth; } } } soldiers = now;
            if let Some((city, p)) = wanted { if taken.is_none() && s.entities.iter().any(|e| e.id.0 == city && e.owner == Some(PlayerId(p))) { taken = Some((t - began) / 20); } } }
    }
    let s = rt.get_snapshot().unwrap();
    for e in s.entities.iter().filter(|e| e.construction.is_none()) { if let Some(l) = e.owner.and_then(|o| tally.get_mut(&o.0)) { l.after += price(&rt, e); if e.air.is_some() { l.squadrons += 1; } for (kind, n) in [(BuildingType::TownCenter, &mut l.cities_after), (BuildingType::Airfield, &mut l.fields), (BuildingType::AntiAirGun, &mut l.guns)] { if is(e, kind) { *n += 1; } } } }
    let mut seen = s.clone(); seen.sim_digest = Default::default();
    let all = tally.iter().map(|(p, l)| format!("{p} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}", l.raids, l.sent, l.lost, l.hit, l.worth, l.paid, l.suffered, l.before, l.after, l.cities, l.cities_after, l.fallen, l.fields, l.squadrons, l.guns)).collect::<Vec<_>>().join(" ; ");
    format!("{:016x} | {all} | {}", seen.compute_hash(), taken.map_or("-".into(), |t: u64| t.to_string()))
}
