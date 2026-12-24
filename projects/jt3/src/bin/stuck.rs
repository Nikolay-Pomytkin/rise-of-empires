// stuck key=value...: soldiers and citizens of the computers' who want to go somewhere and don't move, in whole matches between computers.
//   stuck map=riverlands seed=77 level=hard others=1 minutes=30 still=60
// A line for each time somebody has been under way for `still` seconds and is no more than two tiles from where it was all that time (nobody inside, nobody at
// blows), another when it gets away, and one that sums it up: how many unit-minutes of soldiers each player lost to it, of how many.
use shared::*;
use sim::SimRuntime;
use std::collections::BTreeMap;
type P = (f32, f32);
fn at(e: &EntitySnapshot) -> P { (e.position[0], e.position[2]) }
fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string(); let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap();
    let (map, level, seed, still) = (opt("map", "riverlands"), opt("level", "hard"), num("seed", "77"), num("still", "60")); let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-");
    let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap_or_else(|| panic!("no map {map}")); if std::env::var("SEAT1").is_err() { std::env::set_var("SEAT1", &level); }
    let setup = SkirmishSetup { map: kind, ..SkirmishSetup::against_ai(num("others", "1") as u8, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, seed, &setup); rt.capture_snapshot();
    // Where somebody was when it last got anywhere, since when, and whether it has been told of.
    let mut held: BTreeMap<EntityId, (P, u64, bool)> = BTreeMap::new(); let mut tried: BTreeMap<EntityId, (u64, P)> = BTreeMap::new(); let (mut lost, mut all) = (BTreeMap::<u8, u64>::new(), BTreeMap::<u8, u64>::new()); let mut told = 0;
    let all_kinds = opt("kinds", "land") == "all";   // ships, boats, caravans, merchants and scouts, too
    while rt.current_tick() < num("minutes", "30") * 1200 {
        for _ in 0..20 { rt.step(); }
        let now = rt.current_tick() / 20; for (id, to) in rt.lab_under_way() { tried.insert(id, (now, to)); } let s = rt.get_snapshot().unwrap();
        for e in &s.entities {
            let EntityType::Unit(kind) = e.entity_type else { continue }; let Some(owner) = e.owner else { continue }; let soldier = kind.is_land_military(); if !all_kinds && !soldier && kind != UnitType::Citizen { continue }
            if soldier { *all.entry(owner.0).or_default() += 1; }
            let p = at(e); let was = held.entry(e.id).or_insert((p, now, false));
            let stands = e.inside.is_none() && !e.combat.is_some_and(|c| c.in_range) && tried.get(&e.id).is_some_and(|t| t.0 + 5 >= now) && distance(p.0, p.1, was.0 .0, was.0 .1) <= 2.;
            if !stands { if was.2 { println!("FREE p{} {}:{:02} {kind:?} {} after {} s", owner.0, now / 60, now % 60, e.id.0, now - was.1); } *was = (p, now, false); continue }
            if now - was.1 >= still { if soldier { *lost.entry(owner.0).or_default() += 1; } if !was.2 { was.2 = true; told += 1;
                let mut near: Vec<(f32, String)> = s.entities.iter().filter(|b| matches!(b.entity_type, EntityType::Building(_))).map(|b| { let q = at(b); (distance(p.0, p.1, q.0, q.1), format!("{:?} {:.0},{:.0}", b.entity_type, q.0 - p.0, q.1 - p.1)) }).filter(|x| x.0 < 7.).collect(); near.sort_by(|a, b| a.0.total_cmp(&b.0));
                let nodes: Vec<String> = rt.nodes().iter().filter(|n| distance(p.0, p.1, n.position[0], n.position[2]) < 4.).map(|n| format!("{:?} {:.0},{:.0}", n.resource, n.position[0] - p.0, n.position[2] - p.1)).collect();
                println!("STUCK p{} {}:{:02} {kind:?} {} at {:.1},{:.1} wants to {:?} | {} | {}", owner.0, now / 60, now % 60, e.id.0, p.0, p.1, tried.get(&e.id).map(|t| t.1), near.iter().map(|x| x.1.replace("Building(", "").replace(')', "")).collect::<Vec<_>>().join("; "), nodes.join("; "));
            } }
        }
        held.retain(|id, _| s.entities.iter().any(|e| e.id == *id));
        if s.players.iter().filter(|p| p.status == PlayerStatus::Playing).count() < 2 { break }
    }
    println!("SUM {map} {seed} {level} minute {} told {told} | {}", rt.current_tick() / 1200, all.iter().map(|(p, n)| format!("p{p} {} of {} soldier-seconds", lost.get(p).copied().unwrap_or(0), n)).collect::<Vec<_>>().join(", "));
}
