//! What a browser fetches first.
//!
//! Files asked for together share the line, and each makes all the others
//! come later. As the game starts, the player looks at the menu and waits for
//! nothing else. So the painting behind it and the game's name come first,
//! and the ground, the trees and the shaders of a match after them.

use std::task::Waker;

/// The files on their way into a page.
#[derive(Default)]
pub struct Line {
    under_way: usize,
    /// Whether the menu's painting has come, or never will. Then the name.
    painted: bool,
    named: bool,
    /// Whether the rest may be asked for.
    open: bool,
    waiting: Vec<Waker>,
}

impl Line {
    /// Whether `asset` may be asked for now.
    pub fn may_go(&self, asset: &str) -> bool {
        self.open || asset.starts_with("menu/")
    }

    /// Whether the menu has its picture and only `ahead` files are under way,
    /// which nobody waits for.
    pub fn quiet(&self, ahead: usize) -> bool {
        self.open && self.under_way <= ahead
    }

    /// `asset` has come, or never will. Returns whom to wake.
    #[must_use]
    pub fn settled(&mut self, asset: &str) -> Vec<Waker> {
        self.under_way = self.under_way.saturating_sub(1);
        self.named |= asset == "menu/wordmark.png";
        self.painted |= asset.starts_with("menu/") && asset.ends_with("-1080.webp");
        if self.named && self.painted {
            self.open()
        } else {
            Vec::new()
        }
    }

    /// Have everything come. Returns whom to wake, in the order they asked.
    #[must_use]
    pub fn open(&mut self) -> Vec<Waker> {
        self.open = true;
        std::mem::take(&mut self.waiting)
    }
}

mod page {
    use std::cell::RefCell;
    use std::task::Poll;

    use super::Line;

    thread_local! {
        static LINE: RefCell<Line> = RefCell::default();
    }

    /// Wait until `asset` may be asked for.
    pub async fn turn(asset: &str) {
        std::future::poll_fn(|context| {
            LINE.with_borrow_mut(|line| {
                if line.may_go(asset) {
                    line.under_way += 1;
                    return Poll::Ready(());
                }
                line.waiting.push(context.waker().clone());
                Poll::Pending
            })
        })
        .await;
    }

    /// Say that `asset` has come, or never will.
    pub fn settled(asset: &str) {
        for file in LINE.with_borrow_mut(|line| line.settled(asset)) {
            file.wake();
        }
    }

    /// Whether nothing but `ahead` files that nobody waits for is under way.
    pub fn quiet(ahead: usize) -> bool {
        LINE.with_borrow(|line| line.quiet(ahead))
    }

    /// The player has left the menu: nothing waits for its picture any more.
    pub fn open() {
        for file in LINE.with_borrow_mut(Line::open) {
            file.wake();
        }
    }
}

pub use page::{open, quiet, settled, turn};

#[cfg(test)]
mod tests {
    use super::*;

    const REST: [&str; 3] = [
        "sprites/terrain/grass.webp",
        "shaders/land.wesl",
        "audio/hearth.mp3",
    ];

    fn waiting() -> Line {
        Line {
            waiting: vec![Waker::noop().clone(); REST.len()],
            ..Default::default()
        }
    }

    #[test]
    fn the_rest_waits_for_the_painting_and_the_name() {
        for order in [
            ["menu/rome-1080.webp", "menu/wordmark.png"],
            ["menu/wordmark.png", "menu/rome-1080.webp"],
        ] {
            let mut line = waiting();
            assert!(order.iter().all(|asset| line.may_go(asset)));
            assert!(!REST.iter().any(|asset| line.may_go(asset)));
            // The panel a first visitor is asked on comes with them.
            assert!(line.may_go("menu/pause.png"));
            assert!(line.settled("menu/pause.png").is_empty());
            assert!(line.settled(order[0]).is_empty());
            assert!(!REST.iter().any(|asset| line.may_go(asset)));
            assert_eq!(line.settled(order[1]).len(), REST.len());
            assert!(REST.iter().all(|asset| line.may_go(asset)));
            // Nobody is woken twice.
            assert!(line.settled("menu/lantern-1080.webp").is_empty());
        }
    }

    #[test]
    fn a_file_held_back_goes_once_its_turn_comes() {
        use std::future::Future;
        let mut context = std::task::Context::from_waker(Waker::noop());
        let mut held = std::pin::pin!(turn(REST[0]));
        assert!(held.as_mut().poll(&mut context).is_pending());
        assert!(!quiet(0));
        for asset in ["menu/rome-1080.webp", "menu/wordmark.png"] {
            bevy::tasks::block_on(turn(asset));
            settled(asset);
        }
        assert!(quiet(0));
        assert!(held.as_mut().poll(&mut context).is_ready());
        // Somebody may wait for this one, unless it was fetched ahead.
        assert!(!quiet(0) && quiet(1));
        settled(REST[0]);
        assert!(quiet(0));
    }

    #[test]
    fn a_player_who_leaves_the_menu_waits_for_no_painting() {
        let mut line = waiting();
        assert_eq!(line.open().len(), REST.len());
        assert!(REST.iter().all(|asset| line.may_go(asset)));
    }
}
