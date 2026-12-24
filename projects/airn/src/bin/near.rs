// near key=value...: matches of eight as the captures of aircraft play them (#218), to find one where player 2 and a near neighbour both stand for long.
//   near from=9001391 to=9001490 within=90 minutes=16
// A line for each seed whose neighbour is that near and still there at minute 8: NEAR <seed> <tiles> p<id> then for minutes 8, 10...: buildings/people of player 2, of the neighbour.
use shared::*;
use sim::SimRuntime;
fn main() {
    let a: Vec<String> = std::env::args().collect(); let opt = |k: &str, v: &str| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).unwrap_or(v).to_string();
    let num = |k: &str, v: &str| opt(k, v).parse::<u64>().unwrap(); let within = num("within", "90") as f32; let me = PlayerId(2); let (mut near, mut seen) = (0, 0);
    let town = |s: &WorldSnapshot, p: PlayerId| s.entities.iter().find(|e| e.owner == Some(p) && e.entity_type == EntityType::Building(BuildingType::TownCenter)).map(|e| (e.position[0], e.position[2]));
    let apart = |a: (f32, f32), b: (f32, f32)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    for seed in num("from", "1")..=num("to", "1") {
        seen += 1;
        let setup = SkirmishSetup { map: MapKind::EastWest, opening: Opening::Waterside, requirements: false, goals: false, fair_starts: false,
            rulers: vec![Some(Ruler { empire: EmpireId::new("romans"), leader: LeaderId::new("julius_caesar") })], ..SkirmishSetup::against_ai(7, AiDifficulty::Hard) };
        let (mut rt, _) = SimRuntime::start_skirmish(20, seed, &setup); rt.capture_snapshot();
        let nearest = |s: &WorldSnapshot| { let here = town(s, me)?; (3..=8).map(PlayerId).filter_map(|p| Some((p, apart(here, town(s, p)?)))).min_by(|a, b| a.1.total_cmp(&b.1)) };
        let Some((rival, away)) = nearest(rt.get_snapshot().unwrap()) else { continue }; if away > within { continue } near += 1;
        let mut line = format!("NEAR {seed} {away:.0} p{}", rival.0); let mut stands = true;
        for minute in [8u64, 10, 12, 14, 16] {
            if minute > num("minutes", "16") { break }
            while rt.current_tick() < minute * 1200 { rt.step(); } rt.capture_snapshot(); let s = rt.get_snapshot().unwrap();
            if town(s, me).is_none() || town(s, rival).is_none() { line += &format!(" | {minute}: gone"); stands = minute > 8; break }
            let many = |p: PlayerId| { let own = || s.entities.iter().filter(move |e| e.owner == Some(p)); (own().filter(|e| matches!(e.entity_type, EntityType::Building(k) if !k.is_wall())).count(), own().filter(|e| matches!(e.entity_type, EntityType::Unit(_))).count()) };
            let ((b, u), (rb, ru)) = (many(me), many(rival)); line += &format!(" | {minute}: {b}/{u} {rb}/{ru}");
        }
        if stands { println!("{line}"); }
    }
    println!("END {seen} seeds, {near} near");
}
