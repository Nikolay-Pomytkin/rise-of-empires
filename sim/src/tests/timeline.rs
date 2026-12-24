//! Throwaway: when three Hard opponents fight, and when they come for a player who does nothing.
use super::economy::{snapshot, step};
use super::with_usual_rivals;
use crate::*;
use shared::*;

fn watch(seed: u64, map: MapKind, minutes: u32, talk: bool) -> String {
    let setup = SkirmishSetup { map, ..SkirmishSetup::against_ai(3, AiDifficulty::Hard) };
    let (mut runtime, _) = SimRuntime::start_match(20, seed, &with_usual_rivals(setup));
    let (mut any, mut on_me, mut hurt, mut out, mut ended) = (None, None, None, None, None);
    let mut lines = String::new();
    for s in 0..minutes * 30 {
        step(&mut runtime, 40);
        runtime.capture_snapshot();
        let snap = snapshot(&runtime);
        let at = (s + 1) * 2;
        let of = |id: EntityId| snap.entities.iter().find(|e| e.id == id).and_then(|e| e.owner);
        let fights: Vec<(Option<PlayerId>, Option<PlayerId>)> = snap
            .entities
            .iter()
            .filter_map(|e| Some((e.owner, of(e.combat.as_ref()?.target))))
            .collect();
        let me = Some(PlayerId(1));
        if any.is_none() && !fights.is_empty() { any = Some(at); }
        if on_me.is_none() && fights.iter().any(|f| f.1 == me) { on_me = Some(at); }
        let home = snap.players[0].capital;
        let whole = home.and_then(|h| snap.entities.iter().find(|e| e.id == h)).and_then(|e| e.health).is_some_and(|(h, m)| h == m);
        if hurt.is_none() && !whole { hurt = Some(at); }
        if out.is_none() && snap.players[0].status != PlayerStatus::Playing { out = Some(at); }
        let playing = snap.players.iter().filter(|p| p.status == PlayerStatus::Playing).count();
        if ended.is_none() && playing <= 1 { ended = Some(at); }
        if talk && at % 60 == 0 {
            let soldiers = |p: u8| {
                let home = snap.players[p as usize - 1].capital.and_then(|h| snap.entities.iter().find(|e| e.id == h)).map(|e| e.position);
                let all: Vec<f32> = snap.entities.iter().filter(|e| e.owner == Some(PlayerId(p)) && matches!(e.entity_type, EntityType::Unit(u) if u.is_land_military()))
                    .map(|e| home.map_or(0., |h| ((e.position[0] - h[0]).powi(2) + (e.position[2] - h[2]).powi(2)).sqrt())).collect();
                format!("{}({} away)", all.len(), all.iter().filter(|d| **d > 35.).count())
            };
            let who: std::collections::BTreeSet<String> = fights.iter().map(|f| format!("{}>{}", f.0.map_or(0, |p| p.0), f.1.map_or(0, |p| p.0))).collect();
            lines += &format!("  {:2} min: {} {} {} | {:?}\n", at / 60, soldiers(2), soldiers(3), soldiers(4), who);
        }
        if ended.is_some() { break; }
    }
    let t = |x: Option<u32>| x.map_or("  -  ".into(), |x: u32| format!("{:2}:{:02}", x / 60, x % 60));
    format!("TIMES {map:?} {seed}: anyone fights {} | at my things {} | my capital hurt {} | I am out {} | over {}\n{lines}", t(any), t(on_me), t(hurt), t(out), t(ended))
}

#[test]
fn timeline_talk() {
    let mut all = String::new();
    for seed in [7u64] { all += &watch(seed, MapKind::Open, 25, true); }
    panic!("\n{all}");
}

#[test]
fn timeline_0() {
    let mut all = String::new();
    for seed in [7, 18, 29, 40u64] { all += &watch(seed, MapKind::Open, 45, false); }
    panic!("\n{all}");
}
#[test]
fn timeline_1() {
    let mut all = String::new();
    for seed in [107, 118, 129, 140u64] { all += &watch(seed, MapKind::Open, 45, false); }
    panic!("\n{all}");
}
#[test]
fn timeline_2() {
    let mut all = String::new();
    for seed in [207, 218, 229, 240u64] { all += &watch(seed, MapKind::Open, 45, false); }
    panic!("\n{all}");
}
#[test]
fn timeline_3() {
    let mut all = String::new();
    for seed in [307, 318, 329, 340u64] { all += &watch(seed, MapKind::Open, 45, false); }
    panic!("\n{all}");
}
#[test]
fn timeline_4() {
    let mut all = String::new();
    for seed in [407, 418, 429, 440u64] { all += &watch(seed, MapKind::Open, 45, false); }
    panic!("\n{all}");
}
#[test]
fn timeline_5() {
    let mut all = String::new();
    for seed in [507, 518, 529, 540u64] { all += &watch(seed, MapKind::Open, 45, false); }
    panic!("\n{all}");
}
