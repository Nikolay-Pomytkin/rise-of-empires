//! Measuring only, never shipped: what the desktop game costs, by thread and by render pass.
//! `DESK_SINGLE=main,extract,render,graph`: those schedules on one thread each. `DESK_PIPE=0`: no pipelined rendering.
//! `DESK_POOL=io,async,compute` or `DESK_CORES=n`: sizes of the task pools. `DESK_FPS=0`: frames as fast as they come.
//! `DESK_FRAMES=n`: how many frames are counted. `DESK_GPU=rounds`: time of each render pass and of each kind of thing.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;

use bevy::app::{PluginGroupBuilder, TaskPoolOptions, TaskPoolPlugin, TaskPoolThreadAssignmentPolicy};
use bevy::ecs::schedule::{Schedules, SingleThreadedExecutor};
use bevy::prelude::*;
use bevy::render::{stamps, ExtractSchedule, Render, RenderApp, RenderSystems};

pub fn word(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|text| !text.is_empty())
}

pub fn number(name: &str, usual: u32) -> u32 {
    word(name).map_or(usual, |n| n.parse().unwrap())
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Counts {
    pub instructions: u64,
    pub cycles: u64,
    /// In ns.
    pub time: u64,
    pub energy: u64,
}

impl Counts {
    fn less(self, before: Self) -> Self {
        Self {
            instructions: self.instructions.saturating_sub(before.instructions),
            cycles: self.cycles.saturating_sub(before.cycles),
            time: self.time.saturating_sub(before.time),
            energy: self.energy.saturating_sub(before.energy),
        }
    }
    fn plus(self, more: Self) -> Self {
        Self {
            instructions: self.instructions + more.instructions,
            cycles: self.cycles + more.cycles,
            time: self.time + more.time,
            energy: self.energy + more.energy,
        }
    }
}

/// What every thread has used so far, on the fast cores and on the slow ones.
#[cfg(target_os = "macos")]
pub fn threads() -> BTreeMap<u64, (String, [Counts; 2])> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Level {
        instructions: u64,
        cycles: u64,
        user: u64,
        system: u64,
        energy: u64,
    }
    #[repr(C)]
    struct Levels {
        len: u16,
        r0: u16,
        r1: u32,
        levels: [Level; 8],
    }
    #[repr(C)]
    struct Info {
        times: [u64; 2],
        ints: [i32; 8],
        name: [u8; 64],
    }
    let pid = std::process::id() as i32;
    let mut ids = [0u64; 256];
    let mut all = BTreeMap::new();
    unsafe {
        let got = libc::proc_pidinfo(pid, 28, 0, ids.as_mut_ptr().cast(), std::mem::size_of_val(&ids) as i32);
        for &id in &ids[..(got.max(0) as usize / 8)] {
            let mut levels: Levels = std::mem::zeroed();
            if libc::proc_pidinfo(pid, 34, id, (&raw mut levels).cast(), size_of::<Levels>() as i32) <= 0 {
                continue;
            }
            let mut info: Info = std::mem::zeroed();
            libc::proc_pidinfo(pid, 15, id, (&raw mut info).cast(), size_of::<Info>() as i32);
            let end = info.name.iter().position(|&c| c == 0).unwrap_or(64);
            let name = String::from_utf8_lossy(&info.name[..end]).into_owned();
            let counts = [0, 1].map(|i| {
                let l = levels.levels[i];
                Counts { instructions: l.instructions, cycles: l.cycles, time: (l.user + l.system) * 125 / 3, energy: l.energy }
            });
            all.insert(id, (name, counts));
        }
    }
    all
}
#[cfg(target_os = "linux")]
pub fn threads() -> BTreeMap<u64, (String, [Counts; 2])> {
    let mut all = BTreeMap::new();
    for task in std::fs::read_dir("/proc/self/task").into_iter().flatten().flatten() {
        let Ok(id) = task.file_name().to_string_lossy().parse::<u64>() else { continue };
        let read = |what: &str| std::fs::read_to_string(task.path().join(what)).unwrap_or_default();
        let time = read("schedstat").split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0);
        all.insert(id, (read("comm").trim().to_owned(), [Counts { time, ..Default::default() }, Counts::default()]));
    }
    all
}
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn threads() -> BTreeMap<u64, (String, [Counts; 2])> {
    BTreeMap::new()
}

/// (time of the graphics chip in ns, wake-ups) of the whole process.
#[cfg(target_os = "macos")]
#[allow(deprecated)]
pub fn chip() -> (u64, u64) {
    #[repr(C)]
    #[derive(Default)]
    struct Power {
        user: u64,
        system: u64,
        interrupt_wakeups: u64,
        idle_wakeups: u64,
        bins: [u64; 2],
        gpu: [u64; 4],
        energy: u64,
        ptime: u64,
        switches: u64,
    }
    unsafe extern "C" {
        fn task_info(task: u32, flavour: u32, out: *mut i32, count: *mut u32) -> i32;
    }
    let mut power = Power::default();
    let mut count = (size_of::<Power>() / 4) as u32;
    unsafe { task_info(libc::mach_task_self(), 26, (&raw mut power).cast(), &mut count) };
    (power.gpu[0], power.interrupt_wakeups + power.idle_wakeups)
}
#[cfg(not(target_os = "macos"))]
pub fn chip() -> (u64, u64) {
    (0, 0)
}

/// How long each part of a frame took on the clock, in ms.
static MAIN: Mutex<Vec<f32>> = Mutex::new(Vec::new());
static EXTRACT: Mutex<Vec<f32>> = Mutex::new(Vec::new());
static RENDER: Mutex<Vec<f32>> = Mutex::new(Vec::new());
static FRAMES: Mutex<Vec<f32>> = Mutex::new(Vec::new());
static MAIN_AT: Mutex<Option<Instant>> = Mutex::new(None);
static EXTRACT_AT: Mutex<Option<Instant>> = Mutex::new(None);
static RENDER_AT: Mutex<Option<Instant>> = Mutex::new(None);

fn begin(at: &Mutex<Option<Instant>>) {
    *at.lock().unwrap() = Some(Instant::now());
}
fn end(at: &Mutex<Option<Instant>>, into: &Mutex<Vec<f32>>) {
    if let Some(at) = at.lock().unwrap().take() {
        into.lock().unwrap().push(at.elapsed().as_secs_f32() * 1000.0);
    }
}

pub fn plugins(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
    let mut plugins = plugins;
    if word("DESK_PIPE").as_deref() == Some("0") {
        plugins = plugins.disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>();
    }
    let exactly = |n: usize| TaskPoolThreadAssignmentPolicy {
        min_threads: n,
        max_threads: n,
        percent: 0.0,
        on_thread_spawn: None,
        on_thread_destroy: None,
    };
    if let Some(pool) = word("DESK_POOL") {
        let n: Vec<usize> = pool.split(',').map(|n| n.parse().unwrap()).collect();
        plugins = plugins.set(TaskPoolPlugin {
            task_pool_options: TaskPoolOptions {
                io: exactly(n[0]),
                async_compute: exactly(n[1]),
                compute: exactly(n[2]),
                ..default()
            },
        });
    } else if let Some(cores) = word("DESK_CORES") {
        plugins = plugins.set(TaskPoolPlugin {
            task_pool_options: TaskPoolOptions::with_num_threads(cores.parse().unwrap()),
        });
    }
    plugins
}

/// Once every plugin is in and the render app is there.
pub fn set_up(app: &mut App) {
    let single = word("DESK_SINGLE").unwrap_or_default();
    let one = |what: &str| single.split(',').any(|w| w == what);
    if one("main") {
        let mut schedules = app.world_mut().resource_mut::<Schedules>();
        for (_, schedule) in schedules.iter_mut() {
            schedule.set_executor(SingleThreadedExecutor::new());
        }
    }
    app.add_systems(First, || begin(&MAIN_AT));
    app.add_systems(Last, || end(&MAIN_AT, &MAIN));
    let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
    render.add_systems(Render, (|| begin(&RENDER_AT)).in_set(RenderSystems::ExtractCommands));
    render.add_systems(Render, (|| end(&RENDER_AT, &RENDER)).in_set(RenderSystems::PostCleanup));
    render.add_systems(Render, count_draws.in_set(RenderSystems::Cleanup));
    let names: Vec<String> = {
        let mut schedules = render.world_mut().resource_mut::<Schedules>();
        let mut names = Vec::new();
        for (label, schedule) in schedules.iter_mut() {
            let name = format!("{label:?}");
            let which = match name.as_str() {
                "ExtractSchedule" => "extract",
                "Render" => "render",
                _ => "graph",
            };
            if one(which) {
                schedule.set_executor(SingleThreadedExecutor::new());
            }
            names.push(name);
        }
        names
    };
    let _ = ExtractSchedule;
    println!("DESK render schedules: {names:?}; on one thread: {single:?}");
    stamps::ON.store(["DESK_GPU", "DESK_STAMPS", "DESK_COUNT"].iter().any(|w| word(w).is_some()), Relaxed);
}

static DRAWS: AtomicU64 = AtomicU64::new(0);
fn count_draws(phases: Res<bevy::render::render_phase::ViewSortedRenderPhases<bevy::core_pipeline::core_2d::Transparent2d>>) {
    use bevy::render::render_phase::PhaseItem;
    let draws: usize = phases.values().map(|p| p.items.values().filter(|i| !i.batch_range().is_empty()).count()).sum();
    let items: usize = phases.values().map(|p| p.items.len()).sum();
    DRAWS.store((items as u64) << 32 | draws as u64, Relaxed);
}

/// What had been used when counting began.
pub struct Start {
    at: Instant,
    threads: BTreeMap<u64, (String, [Counts; 2])>,
    chip: (u64, u64),
}

pub fn start() -> Start {
    for part in [&MAIN, &EXTRACT, &RENDER, &FRAMES] {
        part.lock().unwrap().clear();
    }
    stamps::DONE.lock().unwrap().clear();
    Start { at: Instant::now(), threads: threads(), chip: chip() }
}

pub fn frame(took: f32) {
    FRAMES.lock().unwrap().push(took);
}

/// What the last second used: the game in a real window.
pub fn second(at: f32, seconds: f32, cpu: f64, cameras: usize) {
    static CHIP: Mutex<(u64, u64)> = Mutex::new((0, 0));
    let mut before = CHIP.lock().unwrap();
    let now = chip();
    let frames = std::mem::take(&mut *FRAMES.lock().unwrap());
    let longest = frames.iter().copied().fold(0.0, f32::max);
    println!(
        "DESK second {at:.0}: {} updates, longest {longest:.0} ms, {cameras} cameras, processor {:.1} ms, chip {:.1} ms, {} wake-ups",
        frames.len(),
        cpu * 1000.0 / f64::from(seconds),
        (now.0 - before.0) as f64 / 1e6 / f64::from(seconds),
        now.1 - before.1
    );
    *before = now;
}

fn spread(of: &Mutex<Vec<f32>>) -> String {
    let mut of = of.lock().unwrap().clone();
    if of.is_empty() {
        return "-".into();
    }
    of.sort_by(f32::total_cmp);
    let at = |share: f32| of[((of.len() - 1) as f32 * share).round() as usize];
    let mean = of.iter().sum::<f32>() / of.len() as f32;
    format!("mean {mean:.2} p50 {:.2} p95 {:.2} p99 {:.2} max {:.2}", at(0.5), at(0.95), at(0.99), at(1.0))
}

/// Everything used since, a frame.
pub fn report(start: &Start, frames: u32) {
    let seconds = start.at.elapsed().as_secs_f64();
    let now = threads();
    let chip_now = chip();
    let per = f64::from(frames);
    let ms = |ns: u64| ns as f64 / 1e6 / per;
    let mut groups: BTreeMap<String, (usize, [Counts; 2])> = BTreeMap::new();
    let mut all = [Counts::default(); 2];
    let main = *now.keys().next().unwrap_or(&0);
    for (id, (name, counts)) in &now {
        let before = start.threads.get(id).map_or([Counts::default(); 2], |(_, c)| *c);
        let used = [counts[0].less(before[0]), counts[1].less(before[1])];
        let name = if *id == main { "main".to_owned() } else { name.split(" (").next().unwrap().trim().to_owned() };
        let name = if name.is_empty() { "unnamed".to_owned() } else { name };
        let group = groups.entry(name).or_default();
        group.0 += 1;
        for i in 0..2 {
            group.1[i] = group.1[i].plus(used[i]);
            all[i] = all[i].plus(used[i]);
        }
    }
    let line = |c: &[Counts; 2]| {
        format!(
            "{:.3} ms (fast cores {:.3}, slow {:.3}), {:.2} M instructions, {:.2} M cycles, {:.2} mJ",
            ms(c[0].time + c[1].time), ms(c[0].time), ms(c[1].time),
            (c[0].instructions + c[1].instructions) as f64 / 1e6 / per,
            (c[0].cycles + c[1].cycles) as f64 / 1e6 / per,
            (c[0].energy + c[1].energy) as f64 / 1e6 / per
        )
    };
    println!(
        "DESK cpu all: {}; {:.1} frames a second; chip {:.3} ms a frame; {:.1} wake-ups a frame",
        line(&all), per / seconds, (chip_now.0 - start.chip.0) as f64 / 1e6 / per, (chip_now.1 - start.chip.1) as f64 / per
    );
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(_, (_, c))| std::cmp::Reverse(c[0].time + c[1].time));
    for (name, (count, c)) in groups {
        if ms(c[0].time + c[1].time) >= 0.005 {
            println!("DESK cpu {name} x{count}: {}", line(&c));
        }
    }
    println!("DESK clock frame: {}", spread(&FRAMES));
    println!("DESK clock main: {}", spread(&MAIN));
    println!("DESK clock render: {}", spread(&RENDER));
    let draws = DRAWS.load(Relaxed);
    println!("DESK drawn: {} things in {} draws", draws >> 32, draws & 0xffff_ffff);
    let kinds = stamps::COUNTS.lock().unwrap().clone();
    if !kinds.is_empty() {
        println!("DESK kinds: {}", kinds.iter().map(|(k, n, d)| format!("{k} {n} in {d}")).collect::<Vec<_>>().join(", "));
    }
    passes("", |_| String::new());
}

/// Medians of the time each pass took, by the mode the frames were drawn in.
pub fn passes(title: &str, mode_name: impl Fn(u32) -> String) {
    let done = std::mem::take(&mut *stamps::DONE.lock().unwrap());
    if done.is_empty() {
        return;
    }
    let mut by: BTreeMap<u32, (Vec<f64>, Vec<(String, Vec<f64>)>)> = BTreeMap::new();
    for (mode, mut frame) in done {
        if mode == u32::MAX {
            continue;
        }
        frame.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)));
        let into = by.entry(mode).or_default();
        let mut last = 0.0f64;
        let mut whole = 0.0;
        for (i, (label, from, to)) in frame.iter().enumerate() {
            // The chip works on one pass's pixels at a time.
            let took = (to - from.max(last)).max(0.0) / 1e6;
            last = last.max(*to);
            whole += took;
            let label = format!("{} {label}", i + 1);
            match into.1.iter_mut().find(|(l, _)| *l == label) {
                Some((_, times)) => times.push(took),
                None => into.1.push((label, vec![took])),
            }
        }
        into.0.push(whole);
    }
    let middle = |of: &mut Vec<f64>| {
        of.sort_by(f64::total_cmp);
        (of[of.len() / 2], of[of.len() / 10], of[of.len() * 9 / 10])
    };
    for (mode, (mut whole, parts)) in by {
        let (m, l, h) = middle(&mut whole);
        println!("DESK gpu {title}{}: {m:.3} ms ({l:.3} to {h:.3}, {} frames)", mode_name(mode), whole.len());
        for (label, mut times) in parts {
            let n = times.len();
            let (m, l, h) = middle(&mut times);
            if n * 4 > whole.len() {
                println!("DESK gpu {title}{}   {label}: {m:.3} ms ({l:.3} to {h:.3})", mode_name(mode));
            }
        }
    }
}

/// Draws the same frame in turns with everything, with each kind in a pass of its own, and without each kind.
#[derive(Default)]
pub struct Turns {
    frame: u32,
    modes: Vec<(String, u64, bool)>,
}

fn pixels_of_picture() -> f64 {
    let size = word("DESK_SIZE").unwrap_or("1600x900".into());
    let (w, h) = size.split_once('x').unwrap();
    let scale: f64 = if word("DESK_SCALE").as_deref() == Some("2") { 2.0 } else { 1.0 };
    w.parse::<f64>().unwrap() * h.parse::<f64>().unwrap() * scale * scale
}

const EACH: u32 = 40;
const SETTLE: u32 = 6;

impl Turns {
    /// Returns whether it is done.
    pub fn next(&mut self, rounds: u32) -> bool {
        if word("DESK_COUNT").is_some() {
            // How often a pixel is painted over: the pixels each kind's shader runs for, over those of the picture.
            self.frame += 1;
            stamps::SPLIT.store(self.frame > 10, Relaxed);
            stamps::COUNTING.store(self.frame > 10, Relaxed);
            if self.frame < 40 {
                return false;
            }
            let painted = stamps::PAINTED.lock().unwrap().clone();
            let mut by: BTreeMap<String, u64> = BTreeMap::new();
            for (kind, pixels) in painted {
                *by.entry(kind).or_default() += pixels;
            }
            for (kind, pixels) in by {
                println!("DESK painted {kind}: {:.3} times each pixel", pixels as f64 / pixels_of_picture());
            }
            stamps::SPLIT.store(false, Relaxed);
            stamps::COUNTING.store(false, Relaxed);
            return true;
        }
        if self.modes.is_empty() {
            if self.frame < 30 {
                self.frame += 1;
                return false;
            }
            self.modes.push(("everything".into(), 0, false));
            self.modes.push(("kind by kind".into(), 0, true));
            let kinds = stamps::KINDS.lock().unwrap().clone();
            for (i, kind) in kinds.iter().enumerate() {
                self.modes.push((format!("without {kind}"), 1 << i, false));
            }
            let ground = kinds.iter().enumerate().filter(|(_, k)| ["water", "land-sand", "land-grass", "road"].contains(&k.as_str())).fold(0, |a, (i, _)| a | 1 << i);
            self.modes.push(("without ground".into(), ground, false));
            let fog = kinds.iter().position(|k| k == "fog").map_or(0, |i| 1 << i);
            self.modes.push(("without anything but ground and fog".into(), !(ground | fog), false));
            self.modes.push(("empty map".into(), u64::MAX, false));
            self.frame = 0;
        }
        let turn = self.frame / EACH;
        let at = self.frame % EACH;
        let mode = turn as usize % self.modes.len();
        if turn as usize >= self.modes.len() * rounds as usize {
            stamps::MODE.store(u32::MAX, Relaxed);
            stamps::SKIP.store(0, Relaxed);
            stamps::SPLIT.store(false, Relaxed);
            let modes = self.modes.clone();
            passes("", |mode| modes[mode as usize].0.clone());
            return true;
        }
        if at == 0 {
            stamps::MODE.store(u32::MAX, Relaxed);
        } else if at == 2 {
            stamps::SKIP.store(self.modes[mode].1, Relaxed);
            stamps::SPLIT.store(self.modes[mode].2, Relaxed);
        } else if at == SETTLE {
            stamps::MODE.store(mode as u32, Relaxed);
        }
        self.frame += 1;
        false
    }
}
