//! A match between computers, stepped tick by tick and timed: natively by `src/bin/ticks.rs`, as WebAssembly by `run.mjs`.
use shared::*;
use sim::{lab, SimRuntime};
use std::collections::BTreeMap;

/// What a match is: `map=riverlands seed=77 players=8 level=hard victory=capital minutes=60`. With `human=1` player 1 gives up at the start, as in `probe`.
#[derive(Clone)]
pub struct Words(pub Vec<String>);
impl Words {
    pub fn get(&self, key: &str, usual: &str) -> String { self.0.iter().find_map(|w| w.strip_prefix(&format!("{key}="))).unwrap_or(usual).to_string() }
    pub fn num(&self, key: &str, usual: u64) -> u64 { self.get(key, &usual.to_string()).parse().unwrap() }
}

pub struct Match { pub rt: SimRuntime, all: u64, pub won: Option<(u64, u8)> }

pub fn start(words: &Words) -> Match {
    let map = MapKind::parse(&words.get("map", "riverlands")).expect("no such map");
    let level = AiDifficulty::parse(&words.get("level", "hard")).expect("no such level");
    let victory = match words.get("victory", "capital").as_str() { "capital" => VictoryCondition::Capital, "conquest" => VictoryCondition::Conquest, "territory" => VictoryCondition::Territory, "wonders" => VictoryCondition::Wonders, v => panic!("{v}?") };
    let players = words.num("players", 8) as u8; let human = words.num("human", 0) == 1;
    let setup = SkirmishSetup { map, victory, opening: Opening::Random, ..SkirmishSetup::against_ai(players - 1, level) };
    lab::let_everyone(!human);
    let (mut rt, _) = SimRuntime::start_skirmish(20, words.num("seed", 77), &setup);
    lab::let_everyone(false);
    if human { rt.enqueue_commands(vec![StampedCommand { tick: 2, player_id: PlayerId(1), sequence: 0, command: GameCommand::Resign }]); }
    Match { rt, all: 0, won: None }
}

impl Match {
    pub fn from_save(ron: &str) -> Match { Match { rt: SimRuntime::restore(&ron::from_str(ron).unwrap()).ok().expect("not restored"), all: 0, won: None } }
    /// Fold the state after this tick into one number for all of them so far.
    pub fn note_hash(&mut self) -> u64 {
        let hash = self.rt.get_snapshot().unwrap().compute_hash();
        self.all = (self.all ^ hash).wrapping_mul(0x100000001b3).rotate_left(17); hash
    }
    pub fn all(&self) -> u64 { self.all }
    pub fn note_winner(&mut self) -> bool {
        if self.won.is_none() { let s = self.rt.get_snapshot().unwrap(); self.won = s.players.iter().find(|p| p.status == PlayerStatus::Won).map(|p| (s.tick, p.id.0)); }
        self.won.is_some()
    }
    /// Who is there: units and buildings by owner.
    pub fn census(&self) -> String {
        let s = self.rt.get_snapshot().unwrap(); let mut n: BTreeMap<u8, [u32; 4]> = BTreeMap::new();
        for e in &s.entities { let row = n.entry(e.owner.map_or(0, |o| o.0)).or_default(); match e.entity_type {
            EntityType::Unit(u) if u.is_military() => row[0] += 1, EntityType::Unit(_) => row[1] += 1, EntityType::Building(BuildingType::Wall | BuildingType::Gate) => row[3] += 1, _ => row[2] += 1 } }
        let playing = s.players.iter().filter(|p| p.status == PlayerStatus::Playing).count(); let sum = |i: usize| n.values().map(|r| r[i]).sum::<u32>();
        format!("{playing} playing, {} soldiers, {} others, {} buildings, {} walls", sum(0), sum(1), sum(2), sum(3))
    }
}

/// A tick's cost, and what it went into.
#[derive(Clone, Default)]
pub struct Tick { pub ms: f32, pub parts: Vec<f32>, pub counts: Vec<u32> }

/// Every tick of a match, the fastest of several runs of each (it does the same every time, so whatever a slower one took longer came from outside).
#[derive(Default)]
pub struct Costs { pub names: Vec<&'static str>, pub counted: Vec<&'static str>, pub ticks: Vec<Tick>, pub first: u64 }
impl Costs {
    /// `ms`: the whole tick; the parts come from the stopwatch.
    pub fn note(&mut self, tick: u64, ms: f64, laps: bool) {
        if self.ticks.is_empty() { self.first = tick; }
        let at = (tick - self.first) as usize; if self.ticks.len() <= at { self.ticks.resize(at + 1, Tick { ms: f32::MAX, ..Tick::default() }); }
        let row = &mut self.ticks[at]; row.ms = row.ms.min(ms as f32);
        if !laps { return }
        let (spent, counts) = lab::take();
        for (name, took) in spent {
            let i = self.names.iter().position(|n| *n == name).unwrap_or_else(|| { self.names.push(name); self.names.len() - 1 });
            if row.parts.len() <= i { row.parts.resize(i + 1, f32::MAX); }
            row.parts[i] = row.parts[i].min(took as f32);
        }
        for (name, n) in counts {
            let i = self.counted.iter().position(|c| *c == name).unwrap_or_else(|| { self.counted.push(name); self.counted.len() - 1 });
            if row.counts.len() <= i { row.counts.resize(i + 1, 0); }
            row.counts[i] = n as u32;
        }
    }
    pub fn report(&self, title: &str, slowest: usize) -> String {
        let mut out = String::new(); let clock = |t: u64| format!("{}:{:02}", t / 1200, t / 20 % 60);
        let all: Vec<f32> = self.ticks.iter().map(|t| t.ms).collect();
        let line = |ms: &[f32]| { let mut s = ms.to_vec(); s.sort_by(f32::total_cmp); let q = |f: f64| s[((s.len() - 1) as f64 * f) as usize];
            format!("mean {:.4} half {:.3} p95 {:.3} p99 {:.3} p999 {:.3} worst {:.3} ticks {}", ms.iter().map(|x| f64::from(*x)).sum::<f64>() / ms.len() as f64, q(0.5), q(0.95), q(0.99), q(0.999), q(1.0), ms.len()) };
        out += &format!("WHOLE {title} | {}\n", line(&all));
        for (i, part) in all.chunks(12_000).enumerate() { out += &format!("FROM {title} | minute {} | {}\n", (self.first + i as u64 * 12_000) / 1200, line(part)); }
        let n = self.ticks.len() as f64; let whole: f64 = all.iter().map(|x| f64::from(*x)).sum();
        let mut order: Vec<usize> = (0..self.ticks.len()).collect(); order.sort_by(|a, b| all[*b].total_cmp(&all[*a]));
        if !self.names.is_empty() {
            // A share of the average tick, of the slowest hundredth and of the slowest thousandth.
            let share = |of: &[usize], i: usize| of.iter().map(|t| f64::from(self.ticks[*t].parts.get(i).copied().unwrap_or(0.0))).sum::<f64>() / of.len().max(1) as f64;
            let (hundredth, thousandth) = (&order[..order.len().div_ceil(100)], &order[..order.len().div_ceil(1000)]);
            let mut rows: Vec<(f64, usize)> = (0..self.names.len()).map(|i| (share(&order, i), i)).collect(); rows.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (mean, i) in rows { out += &format!("PART {title} | {} | mean {:.4} | slowest 1% {:.4} | slowest 0.1% {:.4}\n", self.names[i], mean, share(hundredth, i), share(thousandth, i)); }
        }
        out += &format!("SUM {title} | {:.1} s for {n} ticks\n", whole / 1000.0);
        for t in order.iter().take(slowest) {
            let row = &self.ticks[*t]; let mut parts: Vec<(f32, &str)> = row.parts.iter().copied().zip(self.names.iter().copied()).collect(); parts.sort_by(|a, b| b.0.total_cmp(&a.0));
            let tick = self.first + *t as u64;
            out += &format!("SLOW {title} | {tick} {} | {:.3} | {} | {}\n", clock(tick), row.ms, parts.iter().take(7).filter(|p| p.0 > 0.02).map(|(ms, name)| format!("{name} {ms:.2}")).collect::<Vec<_>>().join(", "),
                row.counts.iter().zip(&self.counted).filter(|(n, _)| **n > 0).map(|(n, name)| format!("{name} {n}")).collect::<Vec<_>>().join(", "));
        }
        out
    }
    /// Every tick's cost in hundredths of a millisecond, to look at the whole match again.
    pub fn every(&self) -> String { self.ticks.iter().map(|t| format!("{:.0}", t.ms * 100.0)).collect::<Vec<_>>().join(" ") }
}

/// For Node: words in, a step at a time, text out.
#[cfg(target_arch = "wasm32")]
mod node {
    use super::*;
    use std::cell::RefCell;
    thread_local! { static IN: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) }; static OUT: RefCell<String> = const { RefCell::new(String::new()) };
        static MATCH: RefCell<Option<Match>> = const { RefCell::new(None) }; static COSTS: RefCell<Costs> = RefCell::new(Costs::default()); static WORDS: RefCell<Words> = const { RefCell::new(Words(Vec::new())) }; }
    #[no_mangle] pub extern "C" fn room(bytes: usize) -> *mut u8 { IN.with_borrow_mut(|b| { b.clear(); b.resize(bytes, 0); b.as_mut_ptr() }) }
    fn given() -> String { IN.with_borrow(|b| String::from_utf8(b.clone()).unwrap()) }
    fn say(text: String) -> usize { OUT.with_borrow_mut(|o| { *o = text; o.len() }) }
    #[no_mangle] pub extern "C" fn said() -> *const u8 { OUT.with_borrow(|o| o.as_ptr()) }
    #[no_mangle] pub extern "C" fn begin() {
        std::panic::set_hook(Box::new(|info| { let text = info.to_string(); #[link(wasm_import_module = "env")] extern "C" { fn lab_panic(at: *const u8, len: usize); } unsafe { lab_panic(text.as_ptr(), text.len()) } }));
        let words = Words(given().split_whitespace().map(str::to_string).collect()); lab::time_laps(words.num("laps", 1) == 1);
        MATCH.with_borrow_mut(|m| *m = Some(start(&words))); WORDS.with_borrow_mut(|w| *w = words); lab::take();
    }
    #[no_mangle] pub extern "C" fn begin_saved() { MATCH.with_borrow_mut(|m| *m = Some(Match::from_save(&given()))); }
    #[no_mangle] pub extern "C" fn step() { MATCH.with_borrow_mut(|m| m.as_mut().unwrap().rt.step()) }
    /// After a step that took `ms`: 1 when the match is over.
    #[no_mangle] pub extern "C" fn note(ms: f64, hash: u32) -> u32 { MATCH.with_borrow_mut(|m| { let m = m.as_mut().unwrap(); let tick = m.rt.current_tick();
        COSTS.with_borrow_mut(|c| c.note(tick, ms, WORDS.with_borrow(|w| w.num("laps", 1) == 1))); if hash == 1 { m.note_hash(); } u32::from(m.note_winner()) }) }
    #[no_mangle] pub extern "C" fn all() -> usize { MATCH.with_borrow(|m| { let m = m.as_ref().unwrap(); say(format!("{:016x} | {}", m.all(), m.census())) }) }
    #[no_mangle] pub extern "C" fn over() -> usize { MATCH.with_borrow(|m| say(m.as_ref().unwrap().won.map_or("nobody".into(), |(t, p)| format!("p{p} at {}:{:02}", t / 1200, t / 20 % 60)))) }
    #[no_mangle] pub extern "C" fn report(slowest: usize) -> usize { COSTS.with_borrow(|c| say(c.report(&given(), slowest))) }
    #[no_mangle] pub extern "C" fn every() -> usize { COSTS.with_borrow(|c| say(c.every())) }
}
