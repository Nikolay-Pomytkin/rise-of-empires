// saver map=riverlands seed=77 n=7 level=hard at=45: plays that long with a computer in every seat (SEAT1) and prints the match as a save, for late.rs to time
use shared::*;
use sim::SimRuntime;
fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string(); let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap();
    let (map, level) = (opt("map", "riverlands"), opt("level", "hard")); let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-"); let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap();
    let setup = SkirmishSetup { map: kind, opening: Opening::Random, ..SkirmishSetup::against_ai(num("n", "7") as u8, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, num("seed", "77"), &setup); let at = num("at", "45") * 1200;
    while rt.current_tick() < at { rt.step(); if rt.current_tick() % 1200 == 0 && rt.get_snapshot().unwrap().players.iter().any(|p| p.status == PlayerStatus::Won) { break } }
    let s = rt.get_snapshot().unwrap().clone(); let count = |f: &dyn Fn(&EntitySnapshot) -> bool| s.entities.iter().filter(|e| f(e)).count();
    let fliers = s.players.iter().filter(|p| s.entities.iter().any(|e| e.owner == Some(p.id) && e.air.is_some())).count();
    println!("// {map} {} at minute {}: {} playing, {fliers} with squadrons, {} units, {} squadrons, {} airfields, {} guns", opt("seed", "77"), rt.current_tick() / 1200, s.players.iter().filter(|p| p.status == PlayerStatus::Playing).count(), count(&|e| matches!(e.entity_type, EntityType::Unit(_))), count(&|e| e.air.is_some()), count(&|e| e.entity_type == EntityType::Building(BuildingType::Airfield)), count(&|e| e.entity_type == EntityType::Building(BuildingType::AntiAirGun)));
    println!("{}", ron::ser::to_string(&rt.save().unwrap()).unwrap());
}
