// ends key=value...: how matches between computers end, or don't: every wave of everybody's, what it met and what came of it, and how things stand every five minutes.
//   map=riverlands seed=77 level=hard n=1 (opponents of player 1) minutes=60 victory=capital waves=1 (0: only HAS and END)
// Needs a project laid WITH="spar ends". Player 1 is played by a computer if SEAT1 is set (as for arena.rs), else it gives up.
//   HAS <minute> p<i> age pop cap own (soldiers) home (within 30 of a city of its own) out (in its expedition) engines ships citizens cities worth (of its soldiers, the wounded for less) stock income hall (its capital's health) wonders
//   WAVE p<i> of p<j> from <second> to <second> city <id> capital <0|1> far <tiles> | sent n engines e own o theirs t there d | came <most within 20 tiles> met <most defenders within 26 while they were> low <least health of its town center, %>
//        | took <0|1> lost a (its soldiers meanwhile) killed b (theirs) left c (its soldiers after) theirs d | out <0|1: whether j was put out>
//   END <map> <seed> <level> <n> at <m:s> <p|nobody>
use shared::*;
use sim::SimRuntime;
use std::collections::BTreeMap;
type P = (f32, f32);
fn d(a: P, b: P) -> f32 { distance(a.0, a.1, b.0, b.1) }
fn at(e: &EntitySnapshot) -> P { (e.position[0], e.position[2]) }
fn unit(e: &EntitySnapshot) -> Option<UnitType> { match e.entity_type { EntityType::Unit(u) => Some(u), _ => None } }
fn soldier(e: &EntitySnapshot) -> bool { unit(e).is_some_and(|u| u.is_land_military()) }
fn engine(e: &EntitySnapshot) -> bool { matches!(unit(e), Some(UnitType::Catapult | UnitType::Trebuchet)) }
fn town(e: &EntitySnapshot) -> bool { e.entity_type == EntityType::Building(BuildingType::TownCenter) && e.construction.is_none() }
struct Wave { of: u8, from: u64, city: u64, capital: bool, far: f32, sent: u32, engines: usize, own: usize, theirs: usize, there: usize, came: usize, met: usize, low: f32, fell: [usize; 2] }
fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string(); let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap();
    let (map, level, seed, n) = (opt("map", "riverlands"), opt("level", "hard"), num("seed", "77"), num("n", "1") as u8); let label = |m: MapKind| m.label().to_lowercase().replace([' ', '–'], "-");
    let kind = MapKind::CHOICES.into_iter().find(|m| label(*m) == map).unwrap_or_else(|| panic!("no map {map}"));
    let victory = match opt("victory", "capital").as_str() { "territory" => VictoryCondition::Territory, "wonders" => VictoryCondition::Wonders, "conquest" => VictoryCondition::Conquest, _ => VictoryCondition::Capital };
    std::env::set_var("FIX", std::env::var("FIX").unwrap_or("-".into()));
    let setup = SkirmishSetup { map: kind, victory, opening: Opening::Random, ..SkirmishSetup::against_ai(n, AiDifficulty::parse(&level).unwrap()) };
    let (mut rt, _) = SimRuntime::start_skirmish(20, seed, &setup); rt.capture_snapshot();
    if std::env::var("SEAT1").is_err() { rt.enqueue_commands(vec![StampedCommand { tick: 2, player_id: PlayerId(1), sequence: 0, command: GameCommand::Resign }]); }
    let ages: Vec<String> = rt.tech_tree().ages.iter().map(|a| a.id.clone()).collect(); let order = |id: &str| 1 + ages.iter().position(|a| a == id).unwrap_or(0);
    let (tell, last) = (num("waves", "1") > 0, num("minutes", "60") * 1200); let mut waves: BTreeMap<u8, Wave> = BTreeMap::new(); let mut alive: BTreeMap<u64, u8> = BTreeMap::new(); let mut fallen: BTreeMap<u8, usize> = BTreeMap::new(); let mut end = None;
    while rt.current_tick() < last && end.is_none() {
        for _ in 0..20 { rt.step(); } let t = rt.current_tick(); rt.capture_snapshot(); let s = rt.get_snapshot().unwrap();
        let army: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| soldier(e) && e.owner.is_some_and(|o| !o.is_neutral())).collect(); let towns: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| town(e)).collect();
        let now: BTreeMap<u64, u8> = army.iter().map(|e| (e.id.0, e.owner.unwrap().0)).collect(); for (id, owner) in &alive { if !now.contains_key(id) { *fallen.entry(*owner).or_default() += 1; } } alive = now;
        let of = |p: u8| army.iter().filter(|e| e.owner == Some(PlayerId(p))).count();
        for p in s.players.iter() { let me = p.id.0; let is = rt.lab_sortie(p.id);
            if let Some(w) = waves.get_mut(&me) { if let Some(c) = s.entities.iter().find(|e| e.id.0 == w.city) {
                let came = army.iter().filter(|e| e.owner == Some(p.id) && d(at(e), at(c)) <= 20.).count(); w.came = w.came.max(came);
                if came >= 2 { w.met = w.met.max(army.iter().filter(|e| e.owner == Some(PlayerId(w.of)) && d(at(e), at(c)) <= 26.).count()); }
                if let Some((now, most)) = c.health { w.low = w.low.min(100. * now as f32 / most.max(1) as f32); } }
                if is.map(|i| i.0) != Some(w.city) || p.status != PlayerStatus::Playing { let w = waves.remove(&me).unwrap(); let took = s.entities.iter().any(|e| e.id.0 == w.city && e.owner == Some(p.id)); let gone = s.players.iter().any(|q| q.id.0 == w.of && q.status == PlayerStatus::Defeated);
                    if tell { println!("WAVE p{me} of p{} from {} to {} city {} capital {} far {:.0} | sent {} engines {} own {} theirs {} there {} | came {} met {} low {:.0} | took {} lost {} killed {} left {} theirs {} | out {}", w.of, w.from, t / 20, w.city, u8::from(w.capital), w.far, w.sent, w.engines, w.own, w.theirs, w.there, w.came, w.met, w.low, u8::from(took), fallen.get(&me).unwrap_or(&0) - w.fell[0], fallen.get(&w.of).unwrap_or(&0) - w.fell[1], of(me), of(w.of), u8::from(gone)); } } }
            if let (Some((city, sent)), false) = (is, waves.contains_key(&me)) { if let Some(c) = s.entities.iter().find(|e| e.id.0 == city) { let foe = c.owner.map_or(0, |o| o.0); if foe != me {
                let far = towns.iter().filter(|e| e.owner == Some(p.id)).map(|e| d(at(e), at(c))).fold(999., f32::min); let engines = s.entities.iter().filter(|e| e.owner == Some(p.id) && engine(e)).count();
                waves.insert(me, Wave { of: foe, from: t / 20, city, capital: s.players.iter().any(|q| q.id.0 == foe && q.capital.is_some_and(|c| c.0 == city)), far, sent, engines, own: of(me), theirs: of(foe), there: army.iter().filter(|e| e.owner == c.owner && d(at(e), at(c)) <= 26.).count(), came: 0, met: 0, low: 100., fell: [*fallen.get(&me).unwrap_or(&0), *fallen.get(&foe).unwrap_or(&0)] }); } } } }
        if t % 6000 == 0 { for p in s.players.iter().filter(|p| p.status == PlayerStatus::Playing) { let own: Vec<&EntitySnapshot> = s.entities.iter().filter(|e| e.owner == Some(p.id) && e.construction.is_none()).collect(); let c = |f: &dyn Fn(&EntitySnapshot) -> bool| own.iter().filter(|e| f(e)).count();
            let home = own.iter().filter(|e| soldier(e) && towns.iter().any(|t| t.owner == Some(p.id) && d(at(t), at(e)) <= 30.)).count(); let part = |e: &EntitySnapshot| e.health.map_or(0., |(now, most)| now as f32 / most.max(1) as f32); let worth: f32 = own.iter().filter(|e| soldier(e)).map(|e| rt.lab_price(e.id) as f32 * part(e)).sum();
            println!("HAS {} p{} age {} pop {} cap {} own {} home {home} out {} engines {} ships {} citizens {} cities {} worth {worth:.0} stock {} income {} hall {:.0} wonders {} barracks {}", t / 1200, p.id.0, order(&p.current_age.0), p.population, p.population_cap, c(&|e| soldier(e)), rt.lab_sortie(p.id).map_or(0, |s| s.1), c(&|e| engine(e)), c(&|e| matches!(unit(e), Some(UnitType::Warship | UnitType::HeavyWarship))), c(&|e| unit(e) == Some(UnitType::Citizen)), c(&|e| town(e)), p.resources.total(), p.income.total(),
                100. * p.capital.and_then(|id| s.entities.iter().find(|e| e.id == id)).map_or(0., |e| part(e)), c(&|e| matches!(e.entity_type, EntityType::Building(b) if b.is_wonder())), c(&|e| matches!(e.entity_type, EntityType::Building(BuildingType::Barracks | BuildingType::Stable)))); } }
        if let Some(p) = s.players.iter().find(|p| p.status == PlayerStatus::Won) { end = Some(p.id.0); }
    }
    let t = rt.current_tick(); let s = rt.get_snapshot().unwrap(); let out = s.players.iter().filter(|p| p.status == PlayerStatus::Defeated).count();
    println!("END {map} {seed} {level} {n} at {}:{:02} {} | {out} of {} out", t / 1200, t / 20 % 60, end.map_or("nobody".into(), |p| format!("p{p}")), s.players.len());
}
