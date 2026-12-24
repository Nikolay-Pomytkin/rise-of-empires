// fight list=<file> [part=0/1] [reps=4]: staged fights that nobody steers, a line of JSON each. A line of the file is a fight:
//   <name> a=Infantry*16+Archer*8 b=Cavalry*12 tier=1 atier=2 btier=1 aplus=<tech>/<tech> bplus=... rulers=lab:plain,lab:infarmour1
//   at=land (no one's open land) | sea | home (on b's land, by a town of b's, where a suffers attrition) | shore (a afloat, b ashore)
//   build=Castle or TownCenter+Temple or Gate*4...   what b has standing there    inside=Archer*10   b's soldiers in the castle
//   aim=army (attack-move, the usual) | build (a goes straight for the building) | breach (for its middle piece, then on)    stay=yes (b holds its ground)
//   steer=yes (a shoots, steps back when anyone comes near, and shoots again, as a player would with fast shooters)    limit=240 (seconds)
// Armies stand in rows of eight, what is named first in front; each fight is fought reps times from slightly different places, and each time
// both ways round. left: the share of its hit points each side has at the end; fell: whether the building fell; took: seconds.
use shared::*;
use sim::SimRuntime;
use std::collections::BTreeMap;
type P = (f32, f32);
fn units(text: &str) -> Vec<UnitType> {
    let mut out = vec![];
    for part in text.split('+').filter(|p| !p.is_empty()) { let (name, n) = part.split_once('*').unwrap_or((part, "1")); let kind = UnitType::ALL.into_iter().find(|u| format!("{u:?}") == name).unwrap_or_else(|| panic!("no unit {name}")); out.extend(std::iter::repeat_n(kind, n.parse().unwrap())); }
    out
}
struct Rough(u64);
impl Rough { fn next(&mut self) -> f32 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((self.0 >> 40) as f32 / (1u64 << 24) as f32) - 0.5 } }
/// A stretch of ground 2 x along tiles long and 2 x wide across, all of one kind, clear of nodes and borders: its middle, and which way it runs.
fn ground(rt: &SimRuntime, along: i32, across: i32, wanted: &dyn Fn(i32, f32, f32) -> bool, skip: usize) -> Option<(P, P)> {
    let nodes: std::collections::BTreeSet<(i32, i32)> = rt.nodes().iter().map(|n| (n.position[0].round() as i32, n.position[2].round() as i32)).collect(); let mut found = 0;
    let mut spots: Vec<(i32, i32)> = (-230..=230).step_by(5).flat_map(|x| (-230..=230).step_by(5).map(move |z| (x, z))).collect(); spots.sort_by_key(|(x, z)| (x * x + z * z, *x, *z));
    for (cx, cz) in spots { {
        for (ux, uz) in [(1i32, 0i32), (0, 1), (-1, 0), (0, -1)] {
            let fits = (-along..=along).all(|t| (-across..=across).all(|s| { let (x, z) = (cx + ux * t - uz * s, cz + uz * t + ux * s); x.abs() < 250 && z.abs() < 250 && wanted(t, x as f32, z as f32) && rt.territory().owner_at(x as f32, z as f32).is_none() && !nodes.contains(&(x, z)) }));
            if fits { if found == skip { return Some(((cx as f32, cz as f32), (ux as f32, uz as f32))); } found += 1; }
        } } }
    None
}
fn send(rt: &mut SimRuntime, player: u8, command: GameCommand) { let t = rt.current_tick(); rt.enqueue_commands(vec![StampedCommand::new(t + 1, PlayerId(player), t * 10 + u64::from(player), command)]); }
fn health(rt: &mut SimRuntime, of: &[EntityId]) -> f32 { rt.capture_snapshot(); let s = rt.get_snapshot().unwrap(); s.entities.iter().filter(|e| of.contains(&e.id)).filter_map(|e| e.health).map(|h| h.0 as f32).sum() }
fn main() {
    let args: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| args.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let (part, parts) = { let p = opt("part", "0/1"); let (a, b) = p.split_once('/').unwrap(); (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap()) }; let reps = opt("reps", "4").parse::<u64>().unwrap();
    let list = std::fs::read_to_string(opt("list", "")).unwrap(); let lines: Vec<&str> = list.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect();
    for (_, line) in lines.iter().enumerate().filter(|(i, _)| i % parts == part) {
        let words: BTreeMap<&str, &str> = line.split_whitespace().skip(1).map(|w| w.split_once('=').unwrap()).collect(); let name = line.split_whitespace().next().unwrap(); let word = |k: &str, v: &'static str| -> String { words.get(k).map_or(v, |x| *x).to_string() };
        std::env::set_var("RULERS", word("rulers", "lab:plain,lab:plain")); let (place, build) = (word("at", "land"), word("build", "")); let limit = word("limit", "240").parse::<u64>().unwrap(); let sides = [units(&word("a", "")), units(&word("b", ""))]; let inside = units(&word("inside", ""));
        let (mut left, mut fell, mut took, mut spread) = ([0f32; 2], 0f32, 0f32, vec![]);
        for rep in 0..reps { for turned in [false, true] {
            let sea = place == "sea" || place == "shore"; let setup = SkirmishSetup { map: if sea { MapKind::Islands } else { MapKind::Open }, extra_humans: 1, victory: VictoryCondition::Conquest, opening: Opening::Inland, goals: false, ..SkirmishSetup::default() };
            let (mut rt, _) = SimRuntime::start_match(20, 4242 + rep, &setup); rt.capture_snapshot(); let mut rough = Rough(977 * rep + 31 + u64::from(turned));
            // Side a is player 1 or, turned, player 2: blows land together, but orders and ids go by player.
            let who = if turned { [2u8, 1] } else { [1, 2] };
            if turned && word("rulers", "") != "" { let r = word("rulers", ""); let (x, y) = r.split_once(',').unwrap(); std::env::set_var("RULERS", format!("{y},{x}")); let (again, _) = SimRuntime::start_match(20, 4242 + rep, &setup); rt = again; rt.capture_snapshot(); std::env::set_var("RULERS", r); }
            for (side, plus) in [(0, "aplus"), (1, "bplus")] {
                let tier = words.get(["atier", "btier"][side]).or(words.get("tier")).map_or(1, |t| t.parse::<u8>().unwrap());
                let upgrades: Vec<String> = rt.lab_data().tech_tree.techs.iter().filter(|t| t.effects.iter().any(|e| matches!(e, Effect::UnitUpgrade { tier: to, .. } if *to <= tier))).map(|t| t.id.clone()).collect();
                for id in upgrades.iter().map(String::as_str).chain(word(plus, "").split('/').filter(|w| !w.is_empty())) { rt.lab_research(PlayerId(who[side]), id); }
            }
            let map = rt.map().clone(); let wanted: Box<dyn Fn(i32, f32, f32) -> bool> = match place.as_str() { "sea" => Box::new(move |_, x, z| !map.is_land(x, z)), "shore" => Box::new(move |t, x, z| if t < -1 { !map.is_land(x, z) } else { t < 2 || map.is_land(x, z) }), _ => Box::new(move |_, x, z| map.is_land(x, z)) };
            let (long, wide) = if sea { (15, 7) } else if build.is_empty() { (15, 8) } else { (20, 9) }; let ((cx, cz), (ux, uz)) = ground(&rt, long, wide, &wanted, 0).or_else(|| ground(&rt, 14, 6, &wanted, 0)).or_else(|| ground(&rt, 13, 4, &wanted, 0)).unwrap_or_else(|| panic!("{name}: nowhere to fight"));
            // Along the run from -8 to 8 (from -17 where something stands), a at the low end.
            let gap: f32 = words.get("gap").map_or(if build.is_empty() { 16. } else { 24. }, |g| g.parse().unwrap()); let spot = |t: f32, s: f32| (cx + ux * t - uz * s, cz + uz * t + ux * s);
            let ends = [if place == "shore" { -11. } else { -gap / 2. }, if place == "shore" { 5. } else { gap / 2. }]; let mut standing: Vec<EntityId> = vec![];
            for (i, piece) in build.split('+').filter(|b| !b.is_empty()).enumerate() { let (kind, n) = piece.split_once('*').unwrap_or((piece, "1")); let kind = BuildingType::ALL.into_iter().find(|b| format!("{b:?}") == kind).unwrap();
                let n: i32 = n.parse().unwrap(); for k in 0..n { let at = if i == 0 { spot(ends[1] - if place == "shore" { 1. } else { 4. }, (k - n / 2) as f32) } else { spot(ends[1] + 4., 5. * (i as f32 - 1.5)) }; standing.push(rt.lab_building(kind, PlayerId(who[1]), at)); } }
            if place == "home" && !build.contains("TownCenter") { rt.lab_building(BuildingType::TownCenter, PlayerId(who[1]), spot(ends[1] + 6., 0.)); }
            let mut armies: [Vec<EntityId>; 2] = [vec![], vec![]];
            for side in 0..2 { let toward = if side == 0 { 1. } else { -1. }; let room = if sides[side].iter().any(|u| matches!(u, UnitType::Warship | UnitType::HeavyWarship)) { 1.6 } else { 0.8 };
                for (i, unit) in sides[side].iter().enumerate() { let (row, file) = ((i / 8) as f32 * room, ((i % 8) as f32 - 3.5) * room); let at = spot(ends[side] - toward * (row + rough.next() * 0.4), file + rough.next() * 0.4); armies[side].push(rt.lab_unit(*unit, PlayerId(who[side]), at)); } }
            let holds: Vec<EntityId> = inside.iter().map(|u| { let at = spot(ends[1], 0.); let id = rt.lab_unit(*u, PlayerId(who[1]), at); rt.lab_inside(id, standing[0]); id }).collect(); armies[1].extend(&holds);
            for _ in 0..2 { rt.step(); } let whole = [health(&mut rt, &armies[0]), health(&mut rt, &armies[1])];
            let breach = word("aim", "army") == "breach"; let target = if breach { standing.get(standing.len() / 2).copied() } else { standing.first().copied() }; let (goal, back) = (spot(ends[1], 0.), spot(ends[0], 0.));
            if word("aim", "army") == "build" || breach { send(&mut rt, who[0], GameCommand::Attack { entities: armies[0].clone(), target: target.unwrap() }); } else { send(&mut rt, who[0], GameCommand::AttackMove { entities: armies[0].clone(), target_x: goal.0, target_z: goal.1 }); }
            let free: Vec<EntityId> = armies[1].iter().copied().filter(|id| !holds.contains(id)).collect();
            if !free.is_empty() { if word("stay", "no") == "yes" { send(&mut rt, who[1], GameCommand::SetStance { entities: free, stance: Stance::HoldGround }); } else { send(&mut rt, who[1], GameCommand::AttackMove { entities: free, target_x: back.0, target_z: back.1 }); } }
            let began = rt.current_tick(); let mut now = whole; let mut down = false; let steer = word("steer", "no") == "yes"; let (mut fleeing, mut through) = (0u64, false);
            while rt.current_tick() - began < limit * 20 { for _ in 0..10 { rt.step(); } now = [health(&mut rt, &armies[0]), health(&mut rt, &armies[1])];
                let s = rt.get_snapshot().unwrap(); down = target.is_some_and(|id| s.entities.iter().find(|e| e.id == id).is_none_or(|e| e.owner != Some(PlayerId(who[1]))));
                let at = |ids: &[EntityId]| -> Vec<P> { s.entities.iter().filter(|e| ids.contains(&e.id)).map(|e| (e.position[0], e.position[2])).collect() }; let (mine, theirs) = (at(&armies[0]), at(&armies[1]));
                if breach && down && !through { through = true; send(&mut rt, who[0], GameCommand::AttackMove { entities: armies[0].clone(), target_x: goal.0, target_z: goal.1 }); }
                if steer && !mine.is_empty() && !theirs.is_empty() {
                    let near = mine.iter().flat_map(|m| theirs.iter().map(move |t| (m.0 - t.0).hypot(m.1 - t.1))).fold(f32::MAX, f32::min); let mid = |p: &[P]| { let n = p.len() as f32; (p.iter().map(|q| q.0).sum::<f32>() / n, p.iter().map(|q| q.1).sum::<f32>() / n) };
                    let (m, e, t) = (mid(&mine), mid(&theirs), rt.current_tick());
                    if near < 2.5 && t >= fleeing { let (dx, dz) = (m.0 - e.0, m.1 - e.1); let d = dx.hypot(dz).max(0.1); let (x, z) = (dx / d, dz / d); let (x, z) = (x * 0.9 - z * 0.44, z * 0.9 + x * 0.44); // away from them, bending a little, so as to go round rather than off the map
                        send(&mut rt, who[0], GameCommand::Move { entities: armies[0].clone(), target_x: m.0 + x * 7., target_z: m.1 + z * 7., facing: None }); fleeing = t + 30; }
                    else if fleeing > 0 && t >= fleeing { fleeing = 0; send(&mut rt, who[0], GameCommand::AttackMove { entities: armies[0].clone(), target_x: e.0, target_z: e.1 }); }
                }
                if now[0] == 0. || (target.is_none() && now[1] == 0.) || (down && (now[1] == 0. || word("aim", "army") == "build")) { break } }
            let share = [now[0] / whole[0].max(1.), now[1] / whole[1].max(1.)]; for i in 0..2 { left[i] += share[i]; } fell += f32::from(u8::from(down)); took += (rt.current_tick() - began) as f32 / 20.; spread.push(share[0] - share[1]);
        } }
        let n = (reps * 2) as f32; let mean = spread.iter().sum::<f32>() / n; let sd = (spread.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / (n - 1.).max(1.)).sqrt();
        println!("{{\"fight\":\"{name}\",\"left\":[{:.3},{:.3}],\"margin\":{mean:.3},\"err\":{:.3},\"fell\":{:.2},\"took\":{:.0},\"n\":{n}}}", left[0] / n, left[1] / n, sd / n.sqrt(), fell / n, took / n);
    }
    println!("END fights part {part} of {parts}");
}
