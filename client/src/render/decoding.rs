//! How long a frame spends on new pictures, in the browser.
//!
//! A page has one thread. New art comes in dozens of pictures at a time (a
//! save opens, an age begins, a rival is met), and taking each in as it comes
//! stops the game for a good part of a second. Here each frame gives them what
//! it can spare.
//!
//! Unit sheets are decoded on that thread, a few rows at a time
//! (`render::sheets`). Every other picture is unpacked beside the page
//! (`render::pictures`), but its pixels still have to be copied and handed to
//! the graphics chip, so it waits for its [`turn`]. So does one that this
//! thread has to unpack after all.

use std::cell::RefCell;
use std::task::Waker;

use bevy::platform::time::Instant;
use bevy::prelude::*;

use super::MatchArtLoading;
use crate::game_state::GameState;

/// What a frame has to get done beside decoding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pressure {
    /// The match is held until its art is here, or there is none. Only how
    /// soon it is all done counts.
    None,
    /// A unit the player can see can't be drawn yet.
    Seen,
    /// They all can. The rest can take its time.
    Play,
}

impl Pressure {
    /// Without looking at what is missing.
    pub fn of(state: &GameState, loading: &MatchArtLoading) -> Self {
        match state {
            GameState::InGame | GameState::Paused if !loading.waiting() => Pressure::Play,
            _ => Pressure::None,
        }
    }
}

/// How many milliseconds of a frame to decode for, when the last one took
/// `work` of them for everything else.
pub fn allowance(pressure: Pressure, work: f32) -> f32 {
    /// A frame at 60 a second.
    const FRAME: f32 = 1000.0 / 60.0;
    /// What the browser itself needs of one.
    const MARGIN: f32 = 2.0;
    /// So that the last of a match's art does come.
    const LEAST: f32 = 3.0;
    /// While a match goes on.
    const MOST: f32 = 40.0;
    /// While none does: a progress bar still moves.
    const HELD: f32 = 120.0;
    // What is left until the display next refreshes costs nothing.
    let refreshes = ((work + LEAST) / FRAME).ceil();
    let spare = refreshes * FRAME - work - MARGIN;
    // That can be next to nothing, and a slow computer has much to decode, so
    // there it is a share of the frame. One that keeps up goes on doing so.
    let share = match pressure {
        Pressure::None => return (work * 2.0).clamp(MOST, HELD),
        Pressure::Seen => 1.0,
        Pressure::Play if refreshes > 1.0 => 0.35,
        Pressure::Play => 0.0,
    };
    spare.max(work * share).clamp(LEAST, MOST)
}

/// How many texels a frame takes in of pictures that were unpacked beside the
/// page. A million take 1.5 ms on a fast computer and several times that on a
/// slow one, most of it as the frame is drawn, where nothing here can time it.
fn room(pressure: Pressure) -> u32 {
    match pressure {
        // A progress bar still moves.
        Pressure::None => 6 << 20,
        // The largest building.
        Pressure::Seen | Pressure::Play => 1 << 20,
    }
}

#[derive(Default)]
struct Pace {
    /// When this frame began.
    began: Option<Instant>,
    /// What the last frame took beside decoding, in ms.
    work: f32,
    /// What this one may decode for, and has, in ms.
    allowed: f32,
    decoded: f32,
    /// How many texels it may still take in.
    room: u32,
    /// Whole pictures that had no turn yet.
    waiting: Vec<Waker>,
    /// How many there were as this frame began. They follow one another once
    /// its own work is done.
    due: usize,
    /// When the first of them had its turn.
    first: Option<Instant>,
}

impl Pace {
    /// Start a frame, and return the pictures to wake.
    fn begin(&mut self, pressure: Pressure) -> Vec<Waker> {
        self.began = Some(Instant::now());
        self.allowed = allowance(pressure, self.work);
        self.decoded = 0.0;
        self.room = room(pressure);
        self.first = None;
        self.due = self.waiting.len();
        std::mem::take(&mut self.waiting)
    }

    /// Whether this frame has time for another whole picture: to take in its
    /// `texels`, or with none, to unpack it. There always is for one, however
    /// long the frame.
    #[cfg(any(target_arch = "wasm32", test))]
    fn has_time(&mut self, texels: u32) -> bool {
        let fits = match self.first {
            Some(first) => texels <= self.room && ms_since(first) < self.allowed - self.decoded,
            None => {
                self.first = Some(Instant::now());
                true
            }
        };
        if fits {
            self.room = self.room.saturating_sub(texels);
        }
        fits
    }
}

thread_local! {
    static PACE: RefCell<Pace> = RefCell::default();
}

fn ms_since(at: Instant) -> f32 {
    at.elapsed().as_secs_f32() * 1000.0
}

/// What the last frame took beside decoding, in milliseconds.
pub fn work() -> f32 {
    PACE.with_borrow(|pace| pace.work)
}

/// Note `ms` of this frame as spent decoding.
pub fn spent(ms: f32) {
    PACE.with_borrow_mut(|pace| pace.decoded += ms);
}

/// Whether whole pictures have a turn in this frame.
pub fn pictures_wait() -> bool {
    PACE.with_borrow(|pace| pace.due > 0)
}

/// Wait until a frame has time to take in a picture of so many `texels`, or
/// with none, to unpack one.
#[cfg(target_arch = "wasm32")]
pub async fn turn(texels: u32) {
    use std::task::Poll;
    std::future::poll_fn(|context| {
        PACE.with_borrow_mut(|pace| {
            if pace.has_time(texels) {
                Poll::Ready(())
            } else {
                pace.waiting.push(context.waker().clone());
                Poll::Pending
            }
        })
    })
    .await;
}

fn begin_frame(state: Res<State<GameState>>, loading: Res<MatchArtLoading>) {
    let pressure = Pressure::of(&state, &loading);
    // A page runs what is woken once this frame's own work is done.
    for picture in PACE.with_borrow_mut(|pace| pace.begin(pressure)) {
        picture.wake();
    }
}

fn end_frame() {
    PACE.with_borrow_mut(|pace| {
        if let Some(began) = pace.began {
            pace.work = (ms_since(began) - pace.decoded).max(0.0);
        }
    });
}

/// Times the frames of a page, where drawing them is part of the same turn.
pub(super) struct DecodingPlugin;

impl Plugin for DecodingPlugin {
    fn build(&self, app: &mut App) {
        use bevy::render::{Render, RenderApp, RenderSystems};
        if !cfg!(target_arch = "wasm32") {
            return;
        }
        app.add_systems(First, begin_frame);
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(Render, end_frame.after(RenderSystems::PostCleanup));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoding_takes_what_a_frame_can_spare() {
        // A quick frame has most of a refresh left, which nobody misses.
        assert!((allowance(Pressure::Play, 6.0) - 8.67).abs() < 0.01);
        // One that only just makes it gives the least there is.
        assert_eq!(allowance(Pressure::Play, 13.0), 3.0);
        // One past it is shown a refresh later whatever is decoded.
        assert!(allowance(Pressure::Play, 18.0) > 13.0);
        // On a slow computer the art still comes, in a share of each frame.
        for work in [50.0, 70.0, 90.0] {
            let play = allowance(Pressure::Play, work);
            assert!(play >= work * 0.35, "{work}: {play}");
            assert!(play <= allowance(Pressure::Seen, work));
        }
    }

    #[test]
    fn a_unit_nobody_can_see_yet_comes_first_but_never_stops_the_game() {
        for work in [4.0, 12.0, 30.0, 200.0] {
            let seen = allowance(Pressure::Seen, work);
            assert!(seen >= work.min(40.0), "{work}: {seen}");
            assert!(seen <= 40.0);
        }
    }

    #[test]
    fn a_match_that_waits_for_its_art_has_nothing_to_lose() {
        // Most of each frame goes into the art, on a slow computer too, and
        // its progress still shows several times a second.
        for work in [4.0, 12.0, 30.0, 60.0] {
            let held = allowance(Pressure::None, work);
            assert!(held >= 40.0 && held >= work * 2.0, "{work}: {held}");
        }
        assert_eq!(allowance(Pressure::None, 300.0), 120.0);
    }

    #[test]
    fn one_picture_a_frame_is_decoded_whatever_the_time() {
        let mut pace = Pace {
            work: 13.0,
            waiting: vec![Waker::noop().clone(); 3],
            ..default()
        };
        assert_eq!(pace.begin(Pressure::Play).len(), 3);
        assert_eq!((pace.due, pace.waiting.len()), (3, 0));
        // The sheets have used up the frame's time.
        pace.decoded = pace.allowed;
        assert!(pace.has_time(0) && !pace.has_time(0));
        pace.waiting = vec![Waker::noop().clone(); 2];
        pace.begin(Pressure::Play);
        assert_eq!(pace.due, 2);
        // With time to spare, they follow one another.
        pace.allowed = 1000.0;
        assert!(pace.has_time(0) && pace.has_time(0));
    }

    #[test]
    fn a_frame_takes_in_only_so_much_of_what_was_unpacked_elsewhere() {
        let mut pace = Pace::default();
        let mut taken = |pressure, texels| {
            pace.begin(pressure);
            pace.allowed = 1000.0;
            (0..100).filter(|_| pace.has_time(texels)).count()
        };
        // A building of a quarter of a megapixel a layer.
        assert_eq!(taken(Pressure::Play, 512 * 512), 4);
        // While the match waits, many at a time.
        assert_eq!(taken(Pressure::None, 512 * 512), 24);
        // The largest texture still gets in, if on its own.
        assert_eq!(taken(Pressure::Play, 2048 * 2048), 1);
    }

    #[test]
    fn only_a_match_that_is_going_on_presses() {
        let here = MatchArtLoading::default();
        assert_eq!(Pressure::of(&GameState::InGame, &here), Pressure::Play);
        assert_eq!(Pressure::of(&GameState::Paused, &here), Pressure::Play);
        assert_eq!(Pressure::of(&GameState::MainMenu, &here), Pressure::None);
    }
}
