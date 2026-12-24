//! For measuring only: how long each part of a tick takes.
use std::cell::{Cell, RefCell};
use bevy_ecs::prelude::World;
thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static LAST: Cell<f64> = const { Cell::new(0.0) };
    static SPENT: RefCell<Vec<(&'static str, f64)>> = const { RefCell::new(Vec::new()) };
    static COUNTS: RefCell<Vec<(&'static str, u64)>> = const { RefCell::new(Vec::new()) };
    static EVERYONE: Cell<bool> = const { Cell::new(false) };
}
/// Milliseconds.
#[cfg(not(target_arch = "wasm32"))]
pub fn now() -> f64 {
    static BEGAN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    BEGAN.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
}
#[cfg(target_arch = "wasm32")]
pub fn now() -> f64 {
    #[link(wasm_import_module = "env")]
    extern "C" { fn lab_now() -> f64; }
    unsafe { lab_now() }
}
pub fn time_laps(on: bool) { ON.set(on); }
/// Whether a computer plays every seat, the human's too.
pub fn everyone() -> bool { EVERYONE.get() }
pub fn let_everyone(on: bool) { EVERYONE.set(on); }
pub fn begin() { if ON.get() { LAST.set(now()); } }
/// Everything since the last mark went into `part`.
pub fn mark(part: &'static str) {
    if !ON.get() { return }
    let now = now(); let took = now - LAST.replace(now);
    SPENT.with_borrow_mut(|spent| match spent.iter_mut().find(|(name, _)| std::ptr::eq(*name, part) || *name == part) { Some((_, all)) => *all += took, None => spent.push((part, took)) });
}
/// `more` of `what` happened.
pub fn count(what: &'static str, more: u64) {
    if !ON.get() { return }
    COUNTS.with_borrow_mut(|counts| match counts.iter_mut().find(|(name, _)| *name == what) { Some((_, all)) => *all += more, None => counts.push((what, more)) });
}
/// What this tick's parts took (milliseconds) and what was counted, and start anew.
pub fn take() -> (Vec<(&'static str, f64)>, Vec<(&'static str, u64)>) {
    let spent = SPENT.with_borrow_mut(|spent| { let s = spent.clone(); spent.iter_mut().for_each(|(_, all)| *all = 0.0); s });
    let counts = COUNTS.with_borrow_mut(|counts| { let c = counts.clone(); counts.iter_mut().for_each(|(_, all)| *all = 0); c });
    (spent, counts)
}
/// A system that marks the end of the one before it.
pub fn lap(part: &'static str) -> impl FnMut(&mut World) + Send + Sync + 'static { move |_: &mut World| mark(part) }
