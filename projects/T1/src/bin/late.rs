// late <save, or islands-38 | north-south-38 | north-south-44> seconds=120 all=0: carries a save of saver.rs on and says what a tick costs there in processor time: all of it, and the opponents' turns in it
//   all=1: everyone still playing who has no airfield is given one with three squadrons first (and the Modern Age, if they weren't in the Industrial yet)
use shared::*;
use sim::SimRuntime;
fn main() {
    let a: Vec<String> = std::env::args().collect(); let seconds = a.iter().find_map(|x| x.strip_prefix("seconds=")).unwrap_or("120").parse::<u64>().unwrap();
    let text = match a[1].as_str() { "islands-38" => include_str!("../saves/save-islands-80-38.txt").to_owned(), "north-south-38" => include_str!("../saves/save-north-south-78-38.txt").to_owned(), "north-south-44" => include_str!("../saves/save-north-south-78-44.txt").to_owned(), path => std::fs::read_to_string(path).unwrap() }; let saved: sim::SavedMatch = ron::from_str(&text).unwrap(); let mut rt = SimRuntime::restore(&saved).unwrap(); let cpu = sim::systems::lab_cpu;
    if a.iter().any(|x| x == "all=1") {
        rt.step(); let s = rt.get_snapshot().unwrap().clone(); let ages: Vec<String> = rt.tech_tree().ages.iter().map(|a| a.id.clone()).collect();
        for p in s.players.iter().filter(|p| p.status == PlayerStatus::Playing) {
            if s.entities.iter().any(|e| e.owner == Some(p.id) && e.entity_type == EntityType::Building(BuildingType::Airfield)) { continue }
            let Some(town) = s.entities.iter().find(|e| e.owner == Some(p.id) && e.entity_type == EntityType::Building(BuildingType::TownCenter)) else { continue };
            if ages.iter().position(|a| *a == p.current_age.0).unwrap() < 5 { rt.lab_grant(p.id, &AgeId::new("modern_age"), &["squadron_2"], 3000); }
            let place = (town.position[0] + 8., town.position[2] + 8.); let tier = 1 + u8::from(p.researched_techs.iter().any(|t| t == "squadron_2")); let base = rt.lab_building(BuildingType::Airfield, p.id, place); rt.capture_snapshot();
            for _ in 0..3 { rt.lab_squadron(p.id, tier, base, place); }
        }
    }
    // What a match keeps between ticks to be quick has to come together first.
    for _ in 0..200 { rt.step(); }
    let (mut whole, mut turns, mut flights) = (vec![], vec![], 0);
    for _ in 0..seconds * 20 { let (c, t) = (cpu(), sim::systems::lab_ai_nanos()); rt.step(); whole.push(cpu() - c); turns.push(sim::systems::lab_ai_nanos() - t); flights += rt.get_snapshot().unwrap().entities.iter().filter(|e| e.airborne()).count(); }
    let ms = |n: u64| n as f64 / 1e6; let n = whole.len(); let mean = |v: &[u64]| ms(v.iter().sum::<u64>()) / v.len().max(1) as f64;
    let decided: Vec<u64> = turns.iter().copied().filter(|t| *t > 100_000).collect(); let (w, t, d) = (mean(&whole), mean(&turns), mean(&decided)); whole.sort_unstable(); turns.sort_unstable(); let at = |v: &[u64], p: f64| ms(v[((n - 1) as f64 * p) as usize]);
    let end = rt.get_snapshot().unwrap(); let playing = end.players.iter().filter(|p| p.status == PlayerStatus::Playing).count(); let fly = end.players.iter().filter(|p| end.entities.iter().any(|e| e.owner == Some(p.id) && e.air.is_some())).count();
    println!("{playing} playing, {fly} fly | tick {w:.3} ms, 99% {:.2}, worst {:.2} | opponents' turns {t:.3} a tick, {d:.2} when anyone decides, 99% {:.2}, worst {:.2} | {:.1} squadrons in the air | {}", at(&whole, 0.99), at(&whole, 1.), at(&turns, 0.99), at(&turns, 1.), flights as f64 / n as f64, text.lines().next().unwrap_or(""));
}
