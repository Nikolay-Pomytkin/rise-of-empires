//! ticks map=riverlands seed=77 players=8 level=hard victory=capital minutes=60 [runs=2] [laps=1] [slow=40] [every=0] [hash=0|1] [human=0|1]
//!     what every tick of a match costs in processor time: over the match, by ten minutes, by part, and the slowest. The fastest of `runs` runs counts for each tick.
//!     hash=1 folds the state hash after every tick into one number, printed every five minutes: two versions that print the same played the same match.
//! ticks save=<folder> at=<tick>,<tick>... <the words of a match>      play, and keep the match a little before each of these ticks (`<folder>/<tick>.ron`)
//! ticks load=<folder or file> again=200 [warm=3]                      each of those ticks over and over, in `the_tick` (for a profiler: see profile.sh), and what it costs
use ticks::*;

/// Processor time this thread has used, in milliseconds: on a busy computer the clock on the wall counts everyone else's work too.
fn cpu() -> f64 {
    #[repr(C)] struct T { s: i64, n: i64 }
    extern "C" { fn clock_gettime(id: i32, t: *mut T) -> i32; }
    #[cfg(target_os = "macos")] const THREAD: i32 = 16; #[cfg(not(target_os = "macos"))] const THREAD: i32 = 3;
    let mut t = T { s: 0, n: 0 }; unsafe { clock_gettime(THREAD, &mut t); }
    t.s as f64 * 1e3 + t.n as f64 / 1e6
}

/// The one tick a profiler is to look at: whatever has this in its stack.
#[inline(never)]
fn the_tick(rt: &mut sim::SimRuntime) { std::hint::black_box(rt.step()); std::hint::black_box(()); }

fn main() {
    let words = Words(std::env::args().skip(1).collect());
    let (minutes, runs, laps, hash) = (words.num("minutes", 60), words.num("runs", 1), words.num("laps", 1) == 1, words.num("hash", 0) == 1);
    let title = format!("{} {} {}x{} {}", words.get("map", "riverlands"), words.get("seed", "77"), words.get("players", "8"), words.get("level", "hard"), words.get("victory", "capital"));
    let warm = words.num("warm", 3); // what a save leaves out (roads, obstacles, borders) is worked out again in the first tick after it
    if let Some(folder) = Some(words.get("save", "")).filter(|f| !f.is_empty()) {
        let mut at: Vec<u64> = words.get("at", "").split(',').map(|t| t.parse().unwrap()).collect(); at.sort_unstable();
        std::fs::create_dir_all(&folder).unwrap(); let mut m = start(&words);
        for tick in at {
            while m.rt.current_tick() + warm < tick { m.rt.step(); }
            std::fs::write(format!("{folder}/{tick}.ron"), ron::ser::to_string(&m.rt.save().unwrap()).unwrap()).unwrap(); println!("{title} before tick {tick}: {}", m.census());
        }
        return;
    }
    if let Some(from) = Some(words.get("load", "")).filter(|f| !f.is_empty()) {
        let mut files: Vec<std::path::PathBuf> = if from.ends_with(".ron") { vec![from.clone().into()] } else { std::fs::read_dir(&from).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "ron")).collect() }; files.sort();
        sim::lab::time_laps(laps); let mut costs = Costs::default(); costs.first = 0;
        for (i, file) in files.iter().enumerate() {
            let saved: sim::SavedMatch = ron::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
            sim::lab::let_everyone(saved.opponents.len() == saved.players.len()); // a computer on every seat, as it was saved
            for _ in 0..words.num("again", 200) {
                let mut rt = sim::SimRuntime::restore(&saved).ok().unwrap(); for _ in 1..warm { rt.step(); } sim::lab::take();
                let from = cpu(); the_tick(&mut rt); costs.note(i as u64 + 1, cpu() - from, laps);
            }
            println!("FILE {} {}", i + 1, file.display());
        }
        print!("{}", costs.report(&from, words.num("slow", 100) as usize)); return;
    }
    let mut costs = Costs::default();
    for run in 0..runs {
        let mut m = start(&words); sim::lab::time_laps(laps); sim::lab::take();
        while m.rt.current_tick() < minutes * 1200 {
            let from = cpu(); m.rt.step(); let took = cpu() - from; let tick = m.rt.current_tick();
            costs.note(tick, took, laps);
            if hash && run == 0 { m.note_hash(); } // only once: it takes the snapshot into the caches, or out of them
            let over = m.note_winner();
            if run == 0 && (tick % 6000 == 0 || over) { println!("HASH {title} | minute {:>3} | {:016x} | {}", tick / 1200, m.all(), m.census()); }
            if over { break }
        }
        if run == 0 { println!("END {title} | {}", m.won.map_or("nobody".into(), |(t, p)| format!("p{p} at {}:{:02}", t / 1200, t / 20 % 60))); }
    }
    print!("{}", costs.report(&title, words.num("slow", 40) as usize));
    if words.num("every", 0) == 1 { println!("EVERY {title} | {}", costs.every()); }
}
