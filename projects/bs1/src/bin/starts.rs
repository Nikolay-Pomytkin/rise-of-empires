// starts key=value...: what every start of a map has within reach, a START line each; with minutes= also a match of equal computers on it.
//   starts map=riverlands players=2,3,4,6,8 from=1 to=50 opening=waterside,inland fair=1          only looks at the maps
//   SEAT1=hard RULERS=... STYLES=... starts map=riverlands players=4 seed=77 level=hard minutes=60   and plays: AT every ten minutes, OUT, END
// Distances are in tiles. "mine" is what lies nearer to this start than to any other, on foot (fish: as the crow flies).
use shared::*;
use sim::SimRuntime;
use std::{cmp::Reverse, collections::{BTreeMap, BinaryHeap}};
type P = (f32, f32);
type Ground<'a> = &'a dyn Fn(i32, i32) -> bool;
const FAR: u32 = u32::MAX;
/// How far every tile is from the nearest of `from` over ground that is `ok`, in tenths of a tile.
fn field(half: i32, ok: Ground, from: &[(i32, i32)]) -> Vec<u32> {
    let side = 2 * half + 1; let at = |x: i32, z: i32| ((z + half) * side + x + half) as usize;
    let mut far = vec![FAR; (side * side) as usize]; let mut heap = BinaryHeap::new();
    for &(x, z) in from { if ok(x, z) { far[at(x, z)] = 0; heap.push(Reverse((0u32, x, z))); } }
    while let Some(Reverse((d, x, z))) = heap.pop() {
        if d > far[at(x, z)] { continue }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (a, b) = (x + dx, z + dz); if a.abs() > half || b.abs() > half || !ok(a, b) { continue }
            let slant = dx != 0 && dz != 0; if slant && !(ok(x + dx, z) && ok(x, z + dz)) { continue }
            let n = d + if slant { 14 } else { 10 }; if n < far[at(a, b)] { far[at(a, b)] = n; heap.push(Reverse((n, a, b))); }
        }
    }
    far
}
fn list(v: &mut Vec<f32>) -> (String, String) { v.sort_by(f32::total_cmp); let s = |i: usize| v.get(i).map_or("-".into(), |d| format!("{d:.0}")); (s(0), s(1)) }
fn look(rt: &SimRuntime, head: &str) {
    let map = rt.map(); let half = map.half(); let side = 2 * half + 1; let at = |x: i32, z: i32| ((z + half) * side + x + half) as usize;
    let starts: Vec<P> = map.starts().to_vec(); let n = starts.len(); let tile = |p: P| ((p.0 + 0.5).floor() as i32, (p.1 + 0.5).floor() as i32);
    let dry = |x: i32, z: i32| map.terrain(x, z) == Terrain::Land; let wet = |x: i32, z: i32| map.on_map(x as f32, z as f32) && map.terrain(x, z) == Terrain::Water;
    let walk: Vec<Vec<u32>> = starts.iter().map(|&s| field(half, &dry, &[tile(s)])).collect();
    // The water a ship from a dockyard within the first borders would be on.
    let shore: Vec<Vec<(i32, i32)>> = starts.iter().map(|&s| { let (x, z) = tile(s); let mut v = vec![]; for dz in -24..=24 { for dx in -24..=24 { if dx * dx + dz * dz <= 576 && wet(x + dx, z + dz) { v.push((x + dx, z + dz)); } } } v }).collect();
    let sail: Vec<Vec<u32>> = shore.iter().map(|s| field(half, &wet, s)).collect();
    let nearest = |x: i32, z: i32| (0..n).filter(|&i| walk[i][at(x, z)] != FAR).min_by_key(|&i| (walk[i][at(x, z)], i));
    // Every tile's nearest start on foot.
    let whose: Vec<Option<usize>> = (0..side * side).map(|i| { let (x, z) = (i % side - half, i / side - half); if dry(x, z) { nearest(x, z) } else { None } }).collect();
    let mut covered = vec![false; (side * side) as usize];
    let mut things: Vec<(usize, P, f32)> = vec![];   // kind, where, how much
    for node in rt.nodes() { let p = (node.position[0], node.position[2]); let kind = match node.resource { ResourceType::Wood => 0, ResourceType::Food => 1, ResourceType::Stone => 2, ResourceType::Oil => 3, _ => continue };
        things.push((kind, p, 1.)); for (x, z) in footprint_tiles(node.resource.footprint(), p.0, p.1) { if x.abs() <= half && z.abs() <= half { covered[at(x, z)] = true; } } }
    let worth = |r: Rare| match r { Rare::Horses => (1, 14., 0.), Rare::Salt => (1, 18., 0.), Rare::Copper => (1, 14., 0.), Rare::Marble => (1, 18., 0.), Rare::Papyrus => (1, 8., 0.), Rare::Furs => (1, 12., 12.), Rare::Wine => (2, 16., 16.), Rare::Spices => (2, 20., 20.), Rare::Cotton => (2, 18., 0.), Rare::Iron => (2, 16., 0.),
        Rare::Silk => (3, 26., 26.), Rare::Gems => (3, 30., 30.), Rare::Sulphur => (4, 18., 0.), Rare::Coal => (5, 20., 0.), Rare::Rubber => (5, 20., 0.), Rare::Uranium => (6, 16., 0.) };
    for r in rt.rares() { let p = (r.position[0], r.position[2]); let (age, _, gold) = worth(r.rare); things.push((4, p, 1.)); if gold > 0. { things.push((5, p, gold)); } if age <= 2 { things.push((6, p, 1.)); }
        for (x, z) in footprint_tiles(SITE_SIZE, p.0, p.1) { if x.abs() <= half && z.abs() <= half { covered[at(x, z)] = true; } } }
    let open = |x: i32, z: i32, size: i32| { let r = size / 2; (-r..=r).all(|dz| (-r..=r).all(|dx| dry(x + dx, z + dz) && !covered[at((x + dx).clamp(-half, half), (z + dz).clamp(-half, half))])) };
    let apart = |a: P, b: P| distance(a.0, a.1, b.0, b.1);
    let mut sought = vec![0; n];
    for i in 0..n { if let Some(j) = (0..n).filter(|&j| j != i).min_by(|&a, &b| apart(starts[i], starts[a]).total_cmp(&apart(starts[i], starts[b]))) { sought[j] += 1; } }
    for (i, &s) in starts.iter().enumerate() {
        let (cx, cz) = tile(s); let rivals: Vec<usize> = (0..n).filter(|&j| j != i).collect(); let mut out = format!("START {head} p={} x={cx} z={cz}", i + 1);
        let mut air: Vec<f32> = rivals.iter().map(|&j| apart(s, starts[j])).collect(); let sum: f32 = air.iter().sum(); let (a1, a2) = list(&mut air);
        let to = |f: &Vec<u32>, t: (i32, i32)| (f[at(t.0, t.1)] != FAR).then(|| f[at(t.0, t.1)] as f32 / 10.);
        let mut foot: Vec<f32> = rivals.iter().filter_map(|&j| to(&walk[i], tile(starts[j]))).collect(); let on_my_land = foot.len(); let (w1, w2) = list(&mut foot);
        let mut ship: Vec<f32> = rivals.iter().filter_map(|&j| shore[j].iter().filter_map(|&t| to(&sail[i], t)).min_by(f32::total_cmp)).collect(); let by_sea = ship.len(); let (s1, s2) = list(&mut ship);
        // The widest angle without a rival in it: over 180 is on the rim of them all, a corner over 270.
        let mut way: Vec<f32> = rivals.iter().map(|&j| (starts[j].1 - s.1).atan2(starts[j].0 - s.0).to_degrees()).collect(); way.sort_by(f32::total_cmp);
        let gap = (0..way.len()).map(|k| if k + 1 < way.len() { way[k + 1] - way[k] } else { way[0] + 360. - way[k] }).fold(0f32, f32::max);
        out += &format!(" edge={} centre={:.0} gap={gap:.0} sought={} air1={a1} air2={a2} airsum={sum:.0} walk1={w1} walk2={w2} onland={on_my_land} sea1={s1} sea2={s2} bysea={by_sea}", half - cx.abs().max(cz.abs()), apart(s, (0., 0.)), sought[i]);
        let (mut land, mut mass, mut mine) = ([0u32; 3], 0u32, 0u32);
        for z in -half..=half { for x in -half..=half { let k = at(x, z); if walk[i][k] == FAR { continue } mass += 1; if whose[k] == Some(i) { mine += 1; } let d = apart(s, (x as f32, z as f32)); for (r, l) in [20., 40., 60.].into_iter().zip(&mut land) { if d <= r { *l += 1; } } } }
        let free = (-13..=13).flat_map(|dz| (-13..=13).map(move |dx| (dx, dz))).filter(|&(dx, dz)| dx * dx + dz * dz <= 169 && dry(cx + dx, cz + dz) && !covered[at(cx + dx, cz + dz)]).count();
        // Cities stand on land inside their founder's borders, 18 tiles apart as the computers set them. Each next one goes to the spot nearest the capital.
        let inside = |c: (i32, i32), x: i32, z: i32| { let (dx, dz) = ((x - c.0).abs() + 2, (z - c.1).abs() + 2); dx * dx + dz * dz <= 484 };
        let mut cities = vec![(cx, cz)]; let mut room = vec![];
        for _ in 0..7 {
            let mut spots: Vec<(i32, i32, i32)> = vec![];
            for dz in (-66..=66).step_by(3) { for dx in (-66..=66).step_by(3) { let (x, z) = (cx + dx, cz + dz); if x.abs() > half - 3 || z.abs() > half - 3 || whose[at(x, z)] != Some(i) || !open(x, z, 5) { continue }
                if cities.iter().any(|&c| inside(c, x, z)) && cities.iter().all(|&(a, b)| (a - x) * (a - x) + (b - z) * (b - z) >= 324) && starts.iter().enumerate().all(|(j, &o)| j == i || apart(o, (x as f32, z as f32)) >= 30.) { spots.push((dx * dx + dz * dz, x, z)); } } }
            room.push(spots.len()); spots.sort(); match spots.first() { Some(&(_, x, z)) => cities.push((x, z)), None => break }
        }
        out += &format!(" land20={} land40={} land60={} mass={mass} mine={mine} free={free} site2={} site3={} cities={}", land[0], land[1], land[2], room.first().unwrap_or(&0), room.get(1).unwrap_or(&0), cities.len());
        for (kind, name) in ["wood", "fish", "stone", "oil", "rare", "gold", "early"].into_iter().enumerate() {
            let (mut near, mut own, mut my) = ([0f32; 3], 0f32, 0f32);
            for &(_, p, much) in things.iter().filter(|t| t.0 == kind) {
                let d = apart(s, p); let t = tile(p); for (r, l) in [20., 40., 60.].into_iter().zip(&mut near) { if d <= r { *l += much; } }
                if kind == 1 { if starts.iter().enumerate().all(|(j, &o)| j == i || apart(o, p) > d || (apart(o, p) == d && j > i)) { my += much; } if to(&sail[i], t).is_some() { own += much; } }
                else { if walk[i][at(t.0, t.1)] != FAR { own += much; } if whose[at(t.0, t.1)] == Some(i) { my += much; } }
            }
            out += &format!(" {name}20={} {name}40={} {name}60={} {name}own={own} {name}mine={my}", near[0], near[1], near[2]);
        }
        let mut by: Vec<String> = rt.rares().iter().filter(|r| apart(s, (r.position[0], r.position[2])) <= 22.).map(|r| format!("{:?}", r.rare)).collect(); by.sort();
        println!("{out} near={}", if by.is_empty() { "-".into() } else { by.join(",") });
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap(); let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-");
    let kinds: Vec<MapKind> = opt("map", "riverlands").split(',').map(|m| MapKind::CHOICES.into_iter().chain([MapKind::Open]).find(|k| label(*k) == m).unwrap_or_else(|| panic!("no map {m}"))).collect();
    let players: Vec<u8> = opt("players", "4").split(',').map(|p| p.parse().unwrap()).collect(); let level = opt("level", "hard"); let minutes = num("minutes", "0"); let fair = num("fair", "1") == 1;
    let seeds: Vec<u64> = if opt("seed", "").is_empty() { (num("from", "1")..=num("to", "50")).collect() } else { opt("seed", "").split(',').map(|s| s.parse().unwrap()).collect() }; let mut maps = 0;
    for opening in opt("opening", "waterside").split(',') { for &map in &kinds { for &p in &players { for &seed in &seeds {
        let setup = SkirmishSetup { map, opening: Opening::parse(opening).unwrap(), fair_starts: fair, ..SkirmishSetup::against_ai(p - 1, AiDifficulty::parse(&level).unwrap()) };
        let (mut rt, _) = SimRuntime::start_skirmish(20, seed, &setup); maps += 1;
        look(&rt, &format!("map={} players={p} seed={seed} opening={opening} is={}", label(map), rt.map().opening().label()));
        if minutes > 0 { play(&mut rt, minutes, &format!("{} {seed} {level} {p}", label(map))); }
    } } } }
    if minutes == 0 { println!("END {maps} maps"); }
}
fn play(rt: &mut SimRuntime, minutes: u64, head: &str) {
    rt.capture_snapshot(); let ages: Vec<String> = rt.tech_tree().ages.iter().map(|a| a.id.clone()).collect(); let order = |id: &str| 1 + ages.iter().position(|a| a == id).unwrap_or(0);
    let mut out: BTreeMap<u8, u64> = BTreeMap::new(); let mut won = None; let last = minutes * 1200;
    loop {
        let t = rt.current_tick(); let over = won.is_some() || t >= last;
        if t % 20 == 0 || over {
            let s = rt.get_snapshot().unwrap().clone();
            for p in s.players.iter().filter(|p| p.status == PlayerStatus::Defeated) { if !out.contains_key(&p.id.0) { out.insert(p.id.0, t); println!("OUT p={} at={:.1}", p.id.0, t as f32 / 1200.); } }
            if won.is_none() { won = s.players.iter().find(|p| p.status == PlayerStatus::Won).map(|p| p.id.0); }
            if (t > 0 && t % 6000 == 0) || over || won.is_some() { for p in &s.players {
                let mine: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(p.id) && e.construction.is_none()).collect();
                let price = |e: &EntitySnapshot| match e.entity_type { EntityType::Building(b) => rt.building_def(b).map_or(0, |d| d.cost.total()), EntityType::Unit(_) => rt.lab_price(e.id), _ => 0 };
                println!("AT t={:.1} p={} in={} worth={} cities={} people={} soldiers={} age={} income={} land={} fish={}{}", t as f32 / 1200., p.id.0, u8::from(p.status != PlayerStatus::Defeated), mine.iter().map(|e| price(e)).sum::<u32>(),
                    mine.iter().filter(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter)).count(), p.population, mine.iter().filter(|e| matches!(e.entity_type, EntityType::Unit(u) if u.is_land_military())).count(), order(&p.current_age.0), p.income.total(), p.land_share,
                    mine.iter().filter(|e| e.entity_type == EntityType::Unit(UnitType::FishingBoat)).count(), if over || won.is_some() { " end" } else { "" });
            } }
        }
        if won.is_some() || t >= last { println!("END {head} at {:.1} {}", t as f32 / 1200., won.map_or("nobody".into(), |p| format!("p{p}"))); return }
        rt.step();
    }
}
