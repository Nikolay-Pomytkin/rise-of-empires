// towns-apart key=value...: where everyone's cities stand as a match goes on, to see whom aircraft of a given reach would get to (#218).
//   SEAT1=hard towns-apart map=riverlands seed=77 level=hard n=3 minutes=50 every=5
// A line for each living player every so many minutes: TOWNS <clock> p<id> age <n> capital <x>,<z> cities <x>,<z> ...
use shared::*;
use sim::SimRuntime;
fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap(); let (map, level) = (opt("map", "riverlands"), opt("level", "hard"));
    let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-"); let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap_or_else(|| panic!("no map {map}"));
    let setup = SkirmishSetup { map: kind, ..SkirmishSetup::against_ai(num("n", "3") as u8, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, num("seed", "77"), &setup); rt.capture_snapshot();
    let ages: Vec<String> = rt.tech_tree().ages.iter().map(|a| a.id.clone()).collect(); let order = |id: &str| 1 + ages.iter().position(|a| a == id).unwrap_or(0);
    let every = num("every", "5") * 1200;
    while rt.current_tick() < num("minutes", "50") * 1200 {
        rt.step(); let t = rt.current_tick(); let s = rt.get_snapshot().unwrap();
        if t % every == 0 { for p in s.players.iter().filter(|p| p.status == PlayerStatus::Playing) {
            let towns: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(p.id) && e.entity_type == EntityType::Building(BuildingType::TownCenter) && e.construction.is_none()).collect();
            let at = |e: &EntitySnapshot| format!("{:.0},{:.0}", e.position[0], e.position[2]);
            let capital = p.capital.and_then(|id| towns.iter().find(|e| e.id == id)).map_or("-".into(), |e| at(e));
            println!("TOWNS {} p{} age {} capital {capital} cities {}", t / 1200, p.id.0, order(&p.current_age.0), towns.iter().map(|e| at(e)).collect::<Vec<_>>().join(" ")); } }
        if s.players.iter().any(|p| p.status == PlayerStatus::Won) { println!("OVER {}", t / 1200); break }
    }
    println!("END {map} {} players {}", opt("seed", "77"), num("n", "3") + 1);
}
