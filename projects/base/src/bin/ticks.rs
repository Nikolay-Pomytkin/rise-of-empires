//! ticks map=riverlands seed=77 players=8 level=hard victory=capital minutes=60 [runs=2] [laps=1] [slow=40] [every=0] [hash=0|1] [human=0|1]
//!     what every tick of a match costs in processor time: over the match, by ten minutes, by part, and the slowest. The fastest of `runs` runs counts for each tick.
//!     hash=1 folds the state hash after every tick into one number, printed every five minutes: two versions that print the same played the same match.
//! ticks save=<file> at=<tick> <the words of a match>      play until then and keep the match
//! ticks load=<file> again=200 [ticks=1]                   the ticks after that moment, over and over (for a profiler), and what they cost
use ticks::*;

/// Processor time this thread has used, in milliseconds: on a busy computer the clock on the wall counts everyone else's work too.
fn cpu() -> f64 {
    #[repr(C)] struct T { s: i64, n: i64 }
    extern "C" { fn clock_gettime(id: i32, t: *mut T) -> i32; }
    #[cfg(target_os = "macos")] const THREAD: i32 = 16; #[cfg(not(target_os = "macos"))] const THREAD: i32 = 3;
    let mut t = T { s: 0, n: 0 }; unsafe { clock_gettime(THREAD, &mut t); }
    t.s as f64 * 1e3 + t.n as f64 / 1e6
}

fn main() {
    let words = Words(std::env::args().skip(1).collect());
    let (minutes, runs, laps, hash) = (words.num("minutes", 60), words.num("runs", 1), words.num("laps", 1) == 1, words.num("hash", 0) == 1);
    let title = format!("{} {} {}x{} {}", words.get("map", "riverlands"), words.get("seed", "77"), words.get("players", "8"), words.get("level", "hard"), words.get("victory", "capital"));
    if let Some(file) = Some(words.get("save", "")).filter(|f| !f.is_empty()) {
        let mut m = start(&words); while m.rt.current_tick() < words.num("at", 0) { m.rt.step(); }
        std::fs::write(&file, ron::ser::to_string(&m.rt.save().unwrap()).unwrap()).unwrap(); println!("{title} at tick {}: {}", m.rt.current_tick(), m.census()); return;
    }
    if let Some(file) = Some(words.get("load", "")).filter(|f| !f.is_empty()) {
        let saved = std::fs::read_to_string(&file).unwrap(); let saved: sim::SavedMatch = ron::from_str(&saved).unwrap(); let n = words.num("ticks", 1); let mut costs = Costs::default();
        sim::lab::time_laps(laps);
        for _ in 0..words.num("again", 200) { let mut rt = sim::SimRuntime::restore(&saved).ok().unwrap(); sim::lab::take(); for _ in 0..n { let from = cpu(); rt.step(); costs.note(rt.current_tick(), cpu() - from, laps); } }
        print!("{}", costs.report(&file, words.num("slow", 10) as usize)); return;
    }
    let mut costs = Costs::default();
    for run in 0..runs {
        let mut m = start(&words); sim::lab::time_laps(laps); sim::lab::take();
        while m.rt.current_tick() < minutes * 1200 {
            let from = cpu(); m.rt.step(); let took = cpu() - from; let tick = m.rt.current_tick();
            costs.note(tick, took, laps);
            if hash { m.note_hash(); }
            let over = m.note_winner();
            if run == 0 && (tick % 6000 == 0 || over) { println!("HASH {title} | minute {:>3} | {:016x} | {}", tick / 1200, m.all(), m.census()); }
            if over { break }
        }
        if run == 0 { println!("END {title} | {}", m.won.map_or("nobody".into(), |(t, p)| format!("p{p} at {}:{:02}", t / 1200, t / 20 % 60))); }
    }
    print!("{}", costs.report(&title, words.num("slow", 40) as usize));
    if words.num("every", 0) == 1 { println!("EVERY {title} | {}", costs.every()); }
}
