// raider key=value...: what a player with one full airfield does to a computer opponent (player 2), who has grown in peace until then. NOWAR=1 SEER=1 in the environment.
//   map=islands seed=1011 level=hard age=6 (it begins 2 minutes after the opponent gets there) tier=1 (2: Fighter-Bombers) squadrons=3 minutes=15 guards=3 (guns of the raider's own at the airfield)
//   reach=90 (as in the data: Biplanes 90, 150 before 24 December; Fighter-Bombers 230) away=0 (tiles from the opponent's capital; 0: 85% of the squadrons' reach) policy=wary (weighs the guns) | bold (always what is worth most) | none (no airfield: the control)
use shared::*;
use sim::SimRuntime;
use std::collections::{BTreeMap, BTreeSet};
type P = (f32, f32);
fn d(a: P, b: P) -> f32 { distance(a.0, a.1, b.0, b.1) }
fn at(e: &EntitySnapshot) -> P { (e.position[0], e.position[2]) }
fn clock(t: u64) -> String { format!("{}:{:02}", t / 1200, t / 20 % 60) }
fn is(e: &EntitySnapshot, b: BuildingType) -> bool { e.entity_type == EntityType::Building(b) }
fn done(e: &EntitySnapshot) -> bool { e.construction.is_none() }
const ME: PlayerId = PlayerId(1); const THEM: PlayerId = PlayerId(2);

fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap(); let (map, level, policy) = (opt("map", "islands"), opt("level", "hard"), opt("policy", "wary"));
    let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-"); let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap();
    let setup = SkirmishSetup { map: kind, opening: Opening::Random, goals: false, ..SkirmishSetup::against_ai(1, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, num("seed", "1011"), &setup); rt.capture_snapshot();
    let ages: Vec<AgeId> = rt.tech_tree().ages.iter().map(|a| AgeId::new(&a.id)).collect(); let order = |id: &AgeId| 1 + ages.iter().position(|a| a == id).unwrap_or(0) as u64;
    let (from, tier, most, wave) = (num("age", "6"), num("tier", "1") as u8, num("squadrons", "3") as usize, num("squadrons", "3") as u32); let mut begin = None;
    while begin.is_none_or(|b| rt.current_tick() < b) { rt.step(); if rt.current_tick() > 80 * 1200 { println!("NEVER got to age {from}"); return } if begin.is_none() { let s = rt.get_snapshot().unwrap(); if s.players.iter().any(|p| p.id == THEM && order(&p.current_age) >= from) { begin = Some(rt.current_tick() + 2400); } } }
    let begin = begin.unwrap(); let s = rt.get_snapshot().unwrap().clone(); let them = s.players.iter().find(|p| p.id == THEM).unwrap();
    let town = s.entities.iter().find(|e| Some(e.id) == them.capital).map(at).unwrap(); let start = s.entities.iter().find(|e| e.owner == Some(ME) && is(e, BuildingType::TownCenter)).map(at).unwrap();
    let def = |rt: &SimRuntime, b| rt.building_def(b).cloned(); let reach = opt("reach", if tier == 1 { "90" } else { "230" }).parse::<f32>().unwrap(); let away = match num("away", "0") { 0 => reach * 0.85, n => n as f32 };
    let techs: &[&str] = if tier > 1 { &["squadron_2"] } else { &[] };
    // The airfield: on free land about that far from the opponent's capital and clear of everyone, as near the player's own town as that allows.
    let cities: Vec<P> = s.entities.iter().filter(|e| is(e, BuildingType::TownCenter)).map(at).collect(); let mut spots: Vec<(f32, P)> = vec![];
    for i in 0..720 { let turn = i as f32 * std::f32::consts::PI / 360.; for r in [away, away - 6., away - 12., away - 18.] { let p = ((town.0 + r * turn.cos()).round(), (town.1 + r * turn.sin()).round());
        if (-4..=4).all(|dx| (-4..=4).all(|dz| { let (x, z) = (p.0 + dx as f32, p.1 + dz as f32); x.abs() < 250. && z.abs() < 250. && rt.map().is_land(x, z) && rt.territory().owner_at(x, z).is_none_or(|o| o == ME) })) && cities.iter().all(|c| d(*c, p) > 45. || d(*c, start) < 1.)
            && s.entities.iter().all(|e| d(at(e), p) > 7.) && rt.nodes().iter().all(|n| d((n.position[0], n.position[1]), p) > 6.) { spots.push((d(p, start), p)); } } }
    spots.sort_by(|a, b| a.0.total_cmp(&b.0)); let Some(&(_, place)) = spots.first() else { println!("NOWHERE to put the airfield"); return };
    let flying = policy != "none"; let mut base = EntityId(0); let mut wing: BTreeSet<u64> = BTreeSet::new(); let mut guards: Vec<EntityId> = vec![];
    rt.lab_grant(ME, &ages[(order(&them.current_age) - 1) as usize], techs, 50_000);
    if flying { base = rt.lab_building(BuildingType::Airfield, ME, place); for i in 0..num("guards", "3") { let turn = i as f32 * 2.1; guards.push(rt.lab_building(BuildingType::AntiAirGun, ME, ((place.0 + 5.5 * turn.cos()).round(), (place.1 + 5.5 * turn.sin()).round()))); } rt.capture_snapshot();
        for _ in 0..most { wing.insert(rt.lab_squadron(ME, tier, base, place).0); } }
    let price = |rt: &SimRuntime, e: &EntitySnapshot| match e.entity_type { EntityType::Building(b) => rt.building_def(b).map_or(0, |d| d.cost.total()), EntityType::Unit(_) => rt.lab_price(e.id), _ => 0 };
    let squadron = if tier == 1 { 260 } else { 345 }; let (bombs, blow) = if tier == 1 { (3, 100) } else { (3, 160) };
    let mut sequence = 1000; let mut replace: Vec<u64> = vec![]; let (mut raids, mut sent, mut lost, mut worth, mut paid, mut killed) = (0, 0, 0u32, 0u32, 0u32, 0); let mut on: Option<(EntityId, String, u32, u64, usize)> = None; let mut near_it = 0; let mut fields_lost = 0; let mut rebuild: Option<u64> = None;
    let mut windows: Vec<(u32, u32, u32)> = vec![]; let mut hit: BTreeMap<String, (u32, u32)> = BTreeMap::new(); let mut most_guns = 0; let last = begin + num("minutes", "15") * 1200; let mut theirs_lost = 0; let mut their_wing: BTreeSet<u64> = BTreeSet::new(); let mut guns_seen: BTreeSet<u64> = BTreeSet::new(); let mut first_gun = None; let mut air_raids_on_me = 0; let mut laden: BTreeSet<u64> = BTreeSet::new();
    let stand = |rt: &SimRuntime, s: &WorldSnapshot| { let p = s.players.iter().find(|p| p.id == THEM).unwrap(); let mine: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(THEM) && done(e)).collect();
        format!("age {} people {} income {} oil +{} soldiers {} squadrons {} guns {} wells {} worth {}", order(&p.current_age), p.population, p.income.total(), p.income.oil, mine.iter().filter(|e| matches!(e.entity_type, EntityType::Unit(u) if u.is_land_military())).count(), mine.iter().filter(|e| e.air.is_some()).count(), mine.iter().filter(|e| is(e, BuildingType::AntiAirGun)).count(), mine.iter().filter(|e| is(e, BuildingType::OilWell)).count(), mine.iter().map(|e| price(rt, e)).sum::<u32>()) };
    println!("BEGIN {} airfield at {:.0},{:.0}, {:.0} from their capital; {}", clock(begin), place.0, place.1, d(place, town), stand(&rt, &s));
    while rt.current_tick() < last {
        rt.step(); let t = rt.current_tick(); let s = rt.get_snapshot().unwrap().clone(); if t % 6000 == begin % 6000 { println!("AT {} raids {raids} worth {worth} lost {lost} | {}", clock(t), stand(&rt, &s)); }
        let index = ((t - begin) / 6000) as usize; if windows.len() <= index { windows.push((0, 0, 0)); }
        for e in s.entities.iter().filter(|e| e.owner == Some(THEM)) { if is(e, BuildingType::AntiAirGun) && done(e) { guns_seen.insert(e.id.0); first_gun.get_or_insert(t); } if let Some(air) = e.air { their_wing.insert(e.id.0); if air.laden { if laden.insert(e.id.0) { air_raids_on_me += 1; } } else { laden.remove(&e.id.0); } } }
        their_wing.retain(|id| { let there = s.entities.iter().any(|e| e.id.0 == *id); if !there { theirs_lost += 1; } there }); most_guns = most_guns.max(s.entities.iter().filter(|e| e.owner == Some(THEM) && is(e, BuildingType::AntiAirGun) && done(e)).count());
        if !flying { continue }
        let gone: Vec<u64> = wing.iter().filter(|id| !s.entities.iter().any(|e| e.id.0 == **id)).copied().collect(); for id in gone { wing.remove(&id); lost += 1; paid += squadron; windows[index].1 += 1; replace.push(t + 400); }
        let field = s.entities.iter().find(|e| e.id == base && e.owner == Some(ME)); if field.is_none() && rebuild.is_none() { fields_lost += 1; paid += 600; rebuild = Some(t + 1800); println!("FIELD lost at {}", clock(t)); }
        if let Some(when) = rebuild { if t >= when { base = rt.lab_building(BuildingType::Airfield, ME, place); rebuild = None; replace = replace.iter().map(|r| (*r).max(t + 400)).collect(); rt.capture_snapshot(); } continue }
        replace.sort_unstable(); if replace.first().is_some_and(|r| *r <= t) { replace.remove(0); for r in &mut replace { *r += 240; } wing.insert(rt.lab_squadron(ME, tier, base, place).0); continue }
        // Over: everyone who went is home or lost.
        let mine: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| wing.contains(&e.id.0)).collect(); let aloft = mine.iter().any(|e| e.airborne());
        if let Some((target, kind, value, began, had)) = on.clone() { if t > began + 60 && !aloft { let fell = !s.entities.iter().any(|e| e.id == target); if fell { killed += 1; worth += value; windows[index].0 += value; let h = hit.entry(kind.clone()).or_default(); h.0 += 1; } hit.entry(kind.clone()).or_default().1 += 1; println!("RAID {} {kind}: {} sent, {} lost, {} worth {value}, {near_it} guns by it", clock(began), had, had.saturating_sub(mine.len()), if fell { "DESTROYED" } else { "stands" }); on = None; } else { continue } }
        let ready = mine.iter().filter(|e| !e.airborne() && e.air.is_some_and(|a| a.ticks_left == 0)).count(); if ready < most || t % 10 != 0 { continue }
        let guns: Vec<P> = s.entities.iter().filter(|e| e.owner == Some(THEM) && is(e, BuildingType::AntiAirGun) && done(e)).map(at).collect(); let up: Vec<P> = s.entities.iter().filter(|e| e.owner == Some(THEM) && e.air.is_some() && !e.airborne()).map(at).collect();
        // Ships with guns for it (Destroyers) count as guns do.
        let ships: Vec<P> = s.entities.iter().filter(|e| e.owner == Some(THEM) && matches!(e.entity_type, EntityType::Unit(UnitType::Warship)) && rt.lab_flak(e.id)).map(at).collect();
        let mut best: Option<(f32, &EntitySnapshot, String, u32, u32)> = None;
        for e in s.entities.iter().filter(|e| e.owner == Some(THEM) && done(e) && d(at(e), place) <= reach - 1.) { let EntityType::Building(b) = e.entity_type else { continue }; if b == BuildingType::TownCenter || b.is_wall() || b.is_wonder() { continue } let Some(def) = def(&rt, b) else { continue };
            let load = (blow - def.armor as i32).max(1) as u32 * bombs; let need = e.health.map_or(1, |h| h.0).div_ceil(load); if need > wave { continue }
            let inside: u32 = if def.garrison.is_some() { 0 } else { s.entities.iter().filter(|u| u.inside == Some(e.id)).map(|u| price(&rt, u)).sum() }; let value = def.cost.total() + inside;
            let near = guns.iter().filter(|g| d(**g, at(e)) <= 11.).count() + ships.iter().filter(|g| d(**g, at(e)) <= 8.).count(); let fighters = up.iter().filter(|g| d(**g, at(e)) <= 40.).count();
            let loss = [0., 0.4, 2.4, 3., 3., 3.][near.min(5)] + 0.7 * fighters as f32; let score = if policy == "bold" { value as f32 } else { value as f32 - loss.min(most as f32) * squadron as f32 };
            if best.as_ref().is_none_or(|b| score > b.0) { best = Some((score, e, format!("{b:?}"), value, need)); } }
        let Some((score, e, kind, value, need)) = best else { continue }; if score <= 0. { continue }
        let send = if policy == "bold" { wave } else { need.max(wave) }; let (x, z) = at(e); rt.enqueue_commands(vec![StampedCommand { tick: t + 1, player_id: ME, sequence, command: GameCommand::Raid { bases: vec![base], target_x: x, target_z: z, squadrons: Some(send) } }]); sequence += 1;
        raids += 1; sent += send; paid += 10 * send; windows[index].2 += 1; near_it = guns.iter().filter(|g| d(**g, at(e)) <= 11.).count(); on = Some((e.id, kind, value, t, mine.len()));
    }
    let s = rt.get_snapshot().unwrap().clone();
    println!("TOTAL {map} {} {level} tier {tier} {policy}: {raids} raids, {sent} sent, {lost} lost, {killed} destroyed worth {worth} for {paid}; airfields lost {fields_lost}; guns {} (most at once {most_guns}, first {}), their squadrons lost {theirs_lost}, sent at the raider {air_raids_on_me} | by 5 minutes: {} | {}", opt("seed", "1011"), guns_seen.len(), first_gun.map_or("-".into(), |t| format!("{} after", clock(t.saturating_sub(begin)))), windows.iter().map(|w| format!("{} worth {} lost {}", w.2, w.0, w.1)).collect::<Vec<_>>().join(", "), hit.iter().map(|(k, h)| format!("{k} {}/{}", h.0, h.1)).collect::<Vec<_>>().join(" "));
    println!("STAND {}", stand(&rt, &s));
    // What each of its guns stands by, and what is worth bombs and has none.
    let dear = |e: &EntitySnapshot| e.owner == Some(THEM) && matches!(e.entity_type, EntityType::Building(b) if b != BuildingType::AntiAirGun && rt.building_def(b).is_some_and(|d| d.cost.total() >= 250));
    let guns: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(THEM) && is(e, BuildingType::AntiAirGun)).collect(); let name = |e: &EntitySnapshot| match e.entity_type { EntityType::Building(b) => format!("{b:?}{}", if done(e) { "" } else { "*" }), _ => String::new() };
    for g in &guns { println!("GUN at {:.0},{:.0}{}: {}", at(g).0, at(g).1, if done(g) { "" } else { " going up" }, s.entities.iter().filter(|e| dear(e) && d(at(e), at(g)) <= 7.5).map(name).collect::<Vec<_>>().join(" ")); }
    println!("BARE {}", s.entities.iter().filter(|e| dear(e) && !guns.iter().any(|g| d(at(e), at(g)) <= 7.5)).map(|e| format!("{}@{:.0},{:.0}", name(e), at(e).0, at(e).1)).collect::<Vec<_>>().join(" "));
}
