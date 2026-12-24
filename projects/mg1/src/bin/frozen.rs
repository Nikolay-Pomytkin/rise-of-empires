// frozen key=value...: soldiers of the computers' who are after somebody, can't strike and don't move either, in whole matches between computers.
//   frozen map=riverlands seed=77 level=hard others=1 minutes=30 still=5 tell=20
// Counts every second that a soldier has had a target out of reach for `still` seconds and is no more than a tile from where it was all that time, by what it is
// after; a line for each such wait of `tell` seconds, and one that sums it up.
use shared::*;
use sim::SimRuntime;
use std::collections::BTreeMap;
type P = (f32, f32);
fn at(e: &EntitySnapshot) -> P { (e.position[0], e.position[2]) }
fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string(); let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap();
    let (map, level, seed, still, tell) = (opt("map", "riverlands"), opt("level", "hard"), num("seed", "77"), num("still", "5"), num("tell", "20")); let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-");
    let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap_or_else(|| panic!("no map {map}")); if std::env::var("SEAT1").is_err() { std::env::set_var("SEAT1", &level); }
    let setup = SkirmishSetup { map: kind, ..SkirmishSetup::against_ai(num("others", "1") as u8, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, seed, &setup); rt.capture_snapshot();
    let mut held: BTreeMap<EntityId, (P, u64, EntityId, bool)> = BTreeMap::new(); let mut by: BTreeMap<String, (u64, u64)> = BTreeMap::new(); let (mut lost, mut all, mut told) = (0u64, 0u64, 0u64);
    while rt.current_tick() < num("minutes", "30") * 1200 {
        for _ in 0..20 { rt.step(); }
        let now = rt.current_tick() / 20; let s = rt.get_snapshot().unwrap(); let who: BTreeMap<EntityId, &EntitySnapshot> = s.entities.iter().map(|e| (e.id, e)).collect();
        for e in &s.entities {
            let EntityType::Unit(kind) = e.entity_type else { continue }; let Some(owner) = e.owner else { continue }; if !kind.is_land_military() || e.inside.is_some() { continue }
            all += 1; let p = at(e); let c = e.combat.filter(|c| !c.in_range); let Some(c) = c else { held.remove(&e.id); continue };
            let was = held.entry(e.id).or_insert((p, now, c.target, false)); if distance(p.0, p.1, was.0 .0, was.0 .1) > 1. { *was = (p, now, c.target, false); continue }
            if now - was.1 < still { continue }
            lost += 1; let Some(t) = who.get(&c.target) else { continue }; let q = at(t); let name = format!("{:?}", t.entity_type).replace("Unit(", "").replace("Building(", "").replace(')', "");
            let n = by.entry(name.clone()).or_default(); n.0 += 1; if now - was.1 == still { n.1 += 1; }
            if now - was.1 >= tell && !was.3 { was.3 = true; told += 1; println!("FROZEN p{} {}:{:02} {kind:?} {} at {:.2},{:.2} after {name} {} at {:.2},{:.2}, {:.2} off", owner.0, now / 60, now % 60, e.id.0, p.0, p.1, c.target.0, q.0, q.1, distance(p.0, p.1, q.0, q.1)); }
        }
        held.retain(|id, _| who.contains_key(id));
        if s.players.iter().filter(|p| p.status == PlayerStatus::Playing).count() < 2 { break }
    }
    println!("SUM {map} {seed} {level} minute {} | {lost} of {all} soldier-seconds, {told} of {tell} s or more | {}", rt.current_tick() / 1200, by.iter().map(|(k, n)| format!("{k} {} in {}", n.0, n.1)).collect::<Vec<_>>().join(", "));
}
