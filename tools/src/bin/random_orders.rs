//! Random orders in many matches at once ([`tools::random_orders`]).
//!
//! `random_orders <first seed> <matches> <ticks> [threads]`
//!
//! It says what went wrong and in which match, and exits with 1 if anything
//! did. A release build is ten times as fast, and with these two it still
//! stops at an overflow or a failed `debug_assert`:
//!
//! `CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true
//! cargo run --release -p tools --bin random_orders -- 1 48 6000`

use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use tools::random_orders::{last_order, play, Tally};

fn main() -> ExitCode {
    let numbers: Option<Vec<u64>> = std::env::args().skip(1).map(|n| n.parse().ok()).collect();
    let Some([first, matches, ticks, threads @ ..]) = numbers.as_deref() else {
        eprintln!("usage: random_orders <first seed> <matches> <ticks> [threads]");
        return ExitCode::from(2);
    };
    let (first, matches, ticks) = (*first, *matches, *ticks);
    let all = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = threads.first().map_or(all, |threads| *threads as usize);

    // A panic ends a release build on the spot: say first what led to it.
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        eprintln!("after {}", last_order());
        usual(panic);
    }));

    let next = AtomicU64::new(first);
    let sum: Mutex<(Tally, u64)> = Mutex::default();
    std::thread::scope(|scope| {
        for _ in 0..threads.min(matches as usize) {
            scope.spawn(|| loop {
                let seed = next.fetch_add(1, Ordering::Relaxed);
                if seed >= first + matches {
                    return;
                }
                let played = play(seed, ticks);
                let mut sum = sum.lock().expect("no thread fails while it counts");
                match played {
                    Ok(tally) => {
                        println!("seed {seed}: fine, at most {} things", tally.most);
                        sum.0.add(tally);
                    }
                    Err(what) => {
                        println!("{what}\n  after {}", last_order());
                        sum.1 += 1;
                    }
                }
            });
        }
    });
    let (tally, wrong) = sum.into_inner().expect("every thread is done");
    println!(
        "{} ticks and {} saves were fine, {wrong} matches weren't",
        tally.ticks, tally.saves
    );
    println!("orders: {:?}", tally.orders);
    println!("{} sorts of things: {:?}", tally.kinds.len(), tally.kinds);
    ExitCode::from(u8::from(wrong > 0))
}
