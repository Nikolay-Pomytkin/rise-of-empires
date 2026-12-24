// air key=value...: a match between computer opponents (player 1 gives up at the start), and every raid in it.
//   map=riverlands seed=77 level=hard n=3 minutes=60 victory=capital | log=1 a line every 5 minutes, hash=1 a hash as well, raids=1 a line for every raid
//   reach=1: every 5 minutes from 25, what each has in a rival's land that is worth bombing: all of it, in reach of one of their cities (Biplanes, Fighter-Bombers), and seen as well
use shared::*;
use sim::SimRuntime;
use std::collections::{BTreeMap, BTreeSet};
type P = (f32, f32);
fn d(a: P, b: P) -> f32 { distance(a.0, a.1, b.0, b.1) }
fn at(e: &EntitySnapshot) -> P { (e.position[0], e.position[2]) }
fn clock(t: u64) -> String { format!("{}:{:02}", t / 1200, t / 20 % 60) }
fn is(e: &EntitySnapshot, b: BuildingType) -> bool { e.entity_type == EntityType::Building(b) }
fn done(e: &EntitySnapshot) -> bool { e.construction.is_none() }

#[derive(Default, Clone)]
struct Life { ages: Vec<(u32, u64)>, airfield: Option<u64>, flew: Option<u64>, guns: BTreeSet<u64>, fields: BTreeSet<u64>, squadrons: BTreeSet<u64>, shot: u32, raids: u32, sent: u32, lost: u32, killed: u32, worth: u32, paid: u32, out: Option<u64>, hit: BTreeMap<String, (u32, u32, u32, u32)>, bombed: u32, suffered: u32 }
struct Raid { owner: u8, began: u64, target: EntityId, kind: String, worth: u32, left: BTreeSet<u64>, sent: u32, lost: u32, dropped: u32, last: u64, at: P, victim: u8, paid: u32 }

fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap(); let (map, level) = (opt("map", "riverlands"), opt("level", "hard"));
    let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-"); let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap_or_else(|| panic!("no map {map}"));
    let victory = match opt("victory", "capital").as_str() { "territory" => VictoryCondition::Territory, "wonders" => VictoryCondition::Wonders, "conquest" => VictoryCondition::Conquest, _ => VictoryCondition::Capital };
    let setup = SkirmishSetup { map: kind, victory, opening: Opening::Random, ..SkirmishSetup::against_ai(num("n", "3") as u8, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, num("seed", "77"), &setup); rt.capture_snapshot();
    // SEAT1=<level> in the environment has a computer play player 1 as well; without it player 1 gives up at once.
    let first = if std::env::var("SEAT1").is_ok() { 1 } else { rt.enqueue_commands(vec![StampedCommand { tick: 2, player_id: PlayerId(1), sequence: 0, command: GameCommand::Resign }]); 2 };
    let (log, hash, show, reach) = (num("log", "0") == 1, num("hash", "0"), num("raids", "0") == 1, num("reach", "0") == 1);
    let ages: Vec<String> = rt.tech_tree().ages.iter().map(|a| a.id.clone()).collect(); let order = |id: &str| 1 + ages.iter().position(|a| a == id).unwrap_or(0) as u32;
    let price = |rt: &SimRuntime, k: EntityType| match k { EntityType::Building(b) => rt.building_def(b).map_or(0, |d| d.cost.total()), EntityType::Unit(u) => rt.unit_def(u).map_or(0, |d| d.cost.total()), _ => 0 };
    let reaches: Vec<f32> = opt("reaches", "87,227").split(',').map(|x| x.parse().unwrap()).collect();
    // Airfields: whose each is, and how many squadrons were at home a second ago.
    let mut fields: BTreeMap<u64, (u8, u32)> = BTreeMap::new();
    let mut lives: BTreeMap<u8, Life> = BTreeMap::new(); let mut raids: Vec<Raid> = vec![]; let mut flying: BTreeMap<u64, bool> = BTreeMap::new(); let mut first_thing = None; let mut first_oil: Option<u64> = None; let mut lost_price: BTreeMap<u64, u32> = BTreeMap::new(); let mut end = None; let last = num("minutes", "60") * 1200;
    while rt.current_tick() < last {
        rt.step(); let t = rt.current_tick(); let s = rt.get_snapshot().unwrap();
        // Every tick there are aircraft: who took off to bomb what, who let go, who fell.
        let squads: BTreeMap<u64, &EntitySnapshot> = s.entities.iter().filter(|e| e.air.is_some()).map(|e| (e.id.0, e)).collect();
        if !squads.is_empty() || !flying.is_empty() {
            let gone: Vec<u64> = flying.keys().filter(|id| !squads.contains_key(id)).copied().collect();
            for id in gone { flying.remove(&id); for r in raids.iter_mut().filter(|r| r.left.contains(&id)) { r.left.remove(&id); r.lost += 1; r.paid += lost_price.get(&id).copied().unwrap_or(260); let l = lives.entry(r.owner).or_default(); l.lost += 1; l.paid += lost_price.get(&id).copied().unwrap_or(260); if r.dropped == 0 || true { lives.entry(r.victim).or_default().shot += 1; } } }
            for (id, e) in &squads { lost_price.entry(*id).or_insert_with(|| rt.lab_price(e.id)); let air = e.air.unwrap(); let me = e.owner.unwrap().0; lives.entry(me).or_default().squadrons.insert(*id); let was = flying.insert(*id, air.laden);
                if air.laden && was != Some(true) { let l = lives.entry(me).or_default(); l.flew.get_or_insert(t); l.sent += 1; l.paid += 10;
                    let target = air.target.unwrap_or(EntityId(0)); let thing = s.entities.iter().find(|e| e.id == target);
                    match raids.iter_mut().find(|r| r.owner == me && r.target == target && t < r.began + 60) { Some(r) => { r.left.insert(*id); r.sent += 1; r.paid += 10; } None => {
                        let (kind, worth, place, victim) = thing.map_or(("nothing".into(), 0, air.place.map_or((0., 0.), |p| (p[0], p[1])), 0), |e| { let inside = s.entities.iter().filter(|u| u.inside == Some(e.id)).map(|u| rt.lab_price(u.id)).sum::<u32>();
                            (format!("{:?}{}", e.entity_type, if done(e) { "" } else { " (site)" }).replace("Building(", "").replace("Unit(", "").replace(')', ""), if let EntityType::Unit(_) = e.entity_type { rt.lab_price(e.id) } else { price(&rt, e.entity_type) } + inside, at(e), e.owner.map_or(0, |o| o.0)) });
                        l.raids += 1; raids.push(Raid { owner: me, began: t, target, kind, worth, left: [*id].into(), sent: 1, lost: 0, dropped: 0, last: t, at: place, victim, paid: 10 }); } } }
                if was == Some(true) && !air.laden { for r in raids.iter_mut().filter(|r| r.left.contains(id)) { r.dropped += 1; r.last = t; } }
                if !air.phase.airborne() { for r in raids.iter_mut() { r.left.remove(id); } if !air.laden { flying.insert(*id, false); } } }
            // Raids that are over: everyone is home or lost.
            let (over, on): (Vec<Raid>, Vec<Raid>) = raids.drain(..).partition(|r| r.left.is_empty() && t > r.began + 60); raids = on;
            for r in over { let fell = r.target.0 != 0 && !s.entities.iter().any(|e| e.id == r.target); let l = lives.entry(r.owner).or_default(); let h = l.hit.entry(r.kind.clone()).or_default(); h.0 += 1; h.1 += r.sent; h.2 += r.lost; if fell && r.dropped > 0 { h.3 += 1; l.killed += 1; l.worth += r.worth; }
                let v = lives.entry(r.victim).or_default(); v.bombed += 1; if fell && r.dropped > 0 { v.suffered += r.worth; }
                if show { println!("RAID {} p{} on p{} {}: {} sent, {} dropped, {} lost, {} worth {}, at {:.0},{:.0}, paid {}", clock(r.began), r.owner, r.victim, r.kind, r.sent, r.dropped, r.lost, if fell && r.dropped > 0 { "DESTROYED" } else { "stands" }, r.worth, r.at.0, r.at.1, r.paid); } }
        }
        if t % 20 != 0 { continue }
        let mut now: BTreeMap<u64, (u8, u32)> = BTreeMap::new();
        for e in s.entities.iter().filter(|e| is(e, BuildingType::Airfield) && done(e)) { let home = s.entities.iter().filter(|u| u.air.is_some() && u.inside == Some(e.id)).count() as u32; now.insert(e.id.0, (e.owner.map_or(0, |o| o.0), home)); }
        for (id, (owner, home)) in &fields { match now.get(id) { Some((o, _)) if o != owner => println!("FELL {} airfield of p{owner} to p{o} with {home} at home", clock(t)), None => println!("FELL {} airfield of p{owner} to bombs or siege with {home} at home", clock(t)), _ => {} } }
        fields = now;
        for p in &s.players { if p.id.0 < first { continue } let l = lives.entry(p.id.0).or_default(); let age = order(&p.current_age.0); if l.ages.last().is_none_or(|x| x.0 < age) { l.ages.push((age, t)); } if p.status == PlayerStatus::Defeated { l.out.get_or_insert(t); } }
        for e in &s.entities { let Some(o) = e.owner else { continue }; if !done(e) { continue } if is(e, BuildingType::Airfield) { let l = lives.entry(o.0).or_default(); l.airfield.get_or_insert(t); l.fields.insert(e.id.0); } if is(e, BuildingType::AntiAirGun) { lives.entry(o.0).or_default().guns.insert(e.id.0); } }
        if hash > 0 && t % hash == 0 { let mut seen = s.clone(); seen.sim_digest = Default::default(); println!("HASH {t} {:016x}", seen.compute_hash()); }
        // The first airfield or gun anyone lays: until then nothing may differ from a match without them.
        if first_oil.is_none() && s.players.iter().any(|p| p.income.oil > 0 && order(&p.current_age.0) >= 6) { first_oil = Some(t); println!("OIL first pumped in the Industrial Age by {t}, {}", clock(t)); }
        if first_thing.is_none() && s.entities.iter().any(|e| is(e, BuildingType::Airfield) || is(e, BuildingType::AntiAirGun)) { first_thing = Some(t); println!("FIRST airfield or gun by {t}, {}", clock(t)); }
        if (log || reach) && t % 6000 == 0 && t >= 6000 { for p in s.players.iter().filter(|p| p.status == PlayerStatus::Playing && p.id.0 >= first) {
            let mine: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(p.id)).collect(); let count = |f: &dyn Fn(&&&EntitySnapshot) -> bool| mine.iter().filter(f).count();
            if log { println!("AT {} p{} age {} pop {}/{} citizens {} soldiers {} engines {} squadrons {} cities {} wells {} refineries {} universities {} airfields {} guns {} oil {} (+{}) gold {} knowledge {} | f {} w {} s {} | income {}", clock(t), p.id.0, order(&p.current_age.0), p.population, p.population_cap, count(&|e| e.entity_type == EntityType::Unit(UnitType::Citizen)),
                count(&|e| matches!(e.entity_type, EntityType::Unit(u) if u.is_land_military() && !matches!(u, UnitType::Catapult | UnitType::Trebuchet))), count(&|e| matches!(e.entity_type, EntityType::Unit(UnitType::Catapult | UnitType::Trebuchet))), count(&|e| e.air.is_some()),
                count(&|e| is(e, BuildingType::TownCenter) && done(e)), count(&|e| is(e, BuildingType::OilWell)), count(&|e| is(e, BuildingType::Refinery)), count(&|e| is(e, BuildingType::University)), count(&|e| is(e, BuildingType::Airfield)), count(&|e| is(e, BuildingType::AntiAirGun)),
                p.resources.oil, p.income.oil, p.resources.gold, p.resources.knowledge, p.resources.food, p.resources.wood, p.resources.stone, p.income.total());
                let ships = |f: &dyn Fn(&&&EntitySnapshot) -> bool| count(&|e| matches!(e.entity_type, EntityType::Unit(UnitType::Warship | UnitType::HeavyWarship)) && f(e)); println!("SHIPS {} p{} {} destroyers {}", clock(t), p.id.0, ships(&|_| true), ships(&|e| rt.lab_flak(e.id))); }
            if reach && t >= 25 * 1200 { let towns: Vec<P> = mine.iter().filter(|e| is(e, BuildingType::TownCenter) && done(e)).map(|e| at(e)).collect(); let mut kinds: BTreeMap<&str, [u32; 5]> = BTreeMap::new();
                for e in s.entities.iter().filter(|e| e.owner.is_some_and(|o| o != p.id && o.0 >= first)) { let k = match e.entity_type { EntityType::Building(BuildingType::OilWell) => "well", EntityType::Building(BuildingType::Refinery) => "refinery", EntityType::Building(BuildingType::University) => "university", EntityType::Building(BuildingType::TownCenter) => "town", EntityType::Building(BuildingType::Castle) => "castle", EntityType::Unit(UnitType::Catapult | UnitType::Trebuchet) => "engine", EntityType::Building(b) if b.is_wonder() && !done(e) => "wonder", _ => continue };
                    let near = towns.iter().map(|x| d(*x, at(e))).fold(f32::MAX, f32::min); let seen = rt.has_seen(p.id, at(e).0.round() as i32, at(e).1.round() as i32); let c = kinds.entry(k).or_default(); c[0] += 1; if near <= reaches[0] { c[1] += 1; if seen { c[2] += 1; } } if near <= reaches[1] { c[3] += 1; if seen { c[4] += 1; } } }
                let gap = s.entities.iter().filter(|e| is(e, BuildingType::TownCenter) && done(e) && e.owner.is_some_and(|o| o != p.id && o.0 >= first)).map(|e| towns.iter().map(|x| d(*x, at(e))).fold(f32::MAX, f32::min)).fold(f32::MAX, f32::min);
                println!("GAP {} p{} age {} cities {} nearest rival's city {:.0}", clock(t), p.id.0, order(&p.current_age.0), towns.len(), gap);
                println!("REACH {} p{} age {} {}", clock(t), p.id.0, order(&p.current_age.0), kinds.iter().map(|(k, c)| format!("{k} {} {} {} {} {}", c[0], c[1], c[2], c[3], c[4])).collect::<Vec<_>>().join(" ; ")); } } }
        if let Some(p) = s.players.iter().find(|p| p.status == PlayerStatus::Won) { end = Some((t, p.id.0)); break }
    }
    let t = rt.current_tick(); let s = rt.get_snapshot().unwrap(); if hash > 0 { let mut seen = s.clone(); seen.sim_digest = Default::default(); println!("HASH {t} {:016x}", seen.compute_hash()); }
    // How everyone stands at the end: cities, people, soldiers, and what all their units and buildings cost.
    for p in &s.players { if p.id.0 < first { continue } let mine: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(p.id) && done(e)).collect();
        let worth: u32 = mine.iter().map(|e| if let EntityType::Unit(_) = e.entity_type { rt.lab_price(e.id) } else { price(&rt, e.entity_type) }).sum();
        println!("STANDS p{} {} cities {} people {} soldiers {} worth {worth} age {}", p.id.0, if p.status == PlayerStatus::Defeated { "out" } else { "in" }, mine.iter().filter(|e| is(e, BuildingType::TownCenter)).count(), p.population, mine.iter().filter(|e| matches!(e.entity_type, EntityType::Unit(u) if u.is_land_military())).count(), order(&p.current_age.0)); }
    println!("END {map} {} {level} {} at {} {}", opt("seed", "77"), opt("n", "3"), clock(t), end.map_or("nobody".into(), |(_, p)| format!("p{p}")));
    for (p, l) in &lives { if *p < first { continue } let when = |x: Option<u64>| x.map_or("-".into(), clock); let age = |a: u32| when(l.ages.iter().find(|x| x.0 == a).map(|x| x.1));
        println!("LIFE p{p} industrial {} modern {} information {} out {} | airfield {} ({}) first raid {} | squadrons {} raids {} sent {} lost {} destroyed {} worth {} paid {} | guns {} shot {} bombed {} suffered {} | {}", age(6), age(7), age(8), when(l.out), when(l.airfield), l.fields.len(), when(l.flew), l.squadrons.len(), l.raids, l.sent, l.lost, l.killed, l.worth, l.paid, l.guns.len(), l.shot, l.bombed, l.suffered,
            l.hit.iter().map(|(k, h)| format!("{k}: {} raids {} sent {} lost {} destroyed", h.0, h.1, h.2, h.3)).collect::<Vec<_>>().join("; ")); }
}
