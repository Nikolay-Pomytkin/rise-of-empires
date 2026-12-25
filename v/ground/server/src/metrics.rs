//! Runtime operational counters for the admin dashboard and 5-minute
//! concurrency samples.
//!
//! All counters are monotonically increasing `AtomicU64` values incremented
//! with `Ordering::Relaxed` on hot paths so instrumentation never contends
//! with matches or connections.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;

/// A point-in-time snapshot of all operational counters since process start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct CountersSnapshot {
    pub slow_ticks: u64,
    pub match_panics: u64,
    pub kicked_slow: u64,
    pub protocol_mismatches: u64,
    pub rate_limited_events: u64,
    pub rate_limited_api: u64,
    pub rate_limited_auth: u64,
    pub mail_failures: u64,
    pub dropped_records: u64,
}

/// Counter increments since the previous 5-minute sample, clamped to `i32::MAX`
/// for storage in `server_samples`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SampleDelta {
    pub slow_ticks: i32,
    pub panics: i32,
    pub kicked_slow: i32,
    pub protocol_mismatches: i32,
    pub rate_limited: i32,
    pub mail_failures: i32,
}

/// Process-wide operational metrics shared across all tasks and match threads.
pub struct Metrics {
    /// Unix timestamp (seconds) when the server started.
    pub started_at: i64,
    slow_ticks: AtomicU64,
    match_panics: AtomicU64,
    kicked_slow: AtomicU64,
    protocol_mismatches: AtomicU64,
    rate_limited_events: AtomicU64,
    rate_limited_api: AtomicU64,
    rate_limited_auth: AtomicU64,
    mail_failures: AtomicU64,
    dropped_records: AtomicU64,
    prev_sample: Mutex<CountersSnapshot>,
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new(crate::unix_now())
    }
}

impl Metrics {
    pub fn new(started_at: i64) -> Self {
        Self {
            started_at,
            slow_ticks: AtomicU64::new(0),
            match_panics: AtomicU64::new(0),
            kicked_slow: AtomicU64::new(0),
            protocol_mismatches: AtomicU64::new(0),
            rate_limited_events: AtomicU64::new(0),
            rate_limited_api: AtomicU64::new(0),
            rate_limited_auth: AtomicU64::new(0),
            mail_failures: AtomicU64::new(0),
            dropped_records: AtomicU64::new(0),
            prev_sample: Mutex::new(CountersSnapshot::default()),
        }
    }

    pub fn inc_slow_ticks(&self) {
        self.slow_ticks.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_match_panics(&self) {
        self.match_panics.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_kicked_slow(&self) {
        self.kicked_slow.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_protocol_mismatches(&self) {
        self.protocol_mismatches.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_rate_limited_events(&self) {
        self.rate_limited_events.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_rate_limited_api(&self) {
        self.rate_limited_api.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_rate_limited_auth(&self) {
        self.rate_limited_auth.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_mail_failures(&self) {
        self.mail_failures.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_dropped_records(&self) {
        self.dropped_records.fetch_add(1, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> CountersSnapshot {
        CountersSnapshot {
            slow_ticks: self.slow_ticks.load(Ordering::Relaxed),
            match_panics: self.match_panics.load(Ordering::Relaxed),
            kicked_slow: self.kicked_slow.load(Ordering::Relaxed),
            protocol_mismatches: self.protocol_mismatches.load(Ordering::Relaxed),
            rate_limited_events: self.rate_limited_events.load(Ordering::Relaxed),
            rate_limited_api: self.rate_limited_api.load(Ordering::Relaxed),
            rate_limited_auth: self.rate_limited_auth.load(Ordering::Relaxed),
            mail_failures: self.mail_failures.load(Ordering::Relaxed),
            dropped_records: self.dropped_records.load(Ordering::Relaxed),
        }
    }

    /// Return the counter deltas since the last call to `take_sample_delta`,
    /// advancing the baseline to the current counters.
    pub fn take_sample_delta(&self) -> SampleDelta {
        let mut prev = self
            .prev_sample
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let now = self.snapshot();
        let rate_limited = now
            .rate_limited_events
            .saturating_sub(prev.rate_limited_events)
            .saturating_add(now.rate_limited_api.saturating_sub(prev.rate_limited_api))
            .saturating_add(now.rate_limited_auth.saturating_sub(prev.rate_limited_auth));
        let delta = SampleDelta {
            slow_ticks: clamp_i32(now.slow_ticks.saturating_sub(prev.slow_ticks)),
            panics: clamp_i32(now.match_panics.saturating_sub(prev.match_panics)),
            kicked_slow: clamp_i32(now.kicked_slow.saturating_sub(prev.kicked_slow)),
            protocol_mismatches: clamp_i32(
                now.protocol_mismatches
                    .saturating_sub(prev.protocol_mismatches),
            ),
            rate_limited: clamp_i32(rate_limited),
            mail_failures: clamp_i32(now.mail_failures.saturating_sub(prev.mail_failures)),
        };
        *prev = now;
        delta
    }
}

fn clamp_i32(value: u64) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_increment_snapshot_and_take_deltas() {
        let metrics = Metrics::new(1_700_000_000);
        assert_eq!(metrics.started_at, 1_700_000_000);
        assert_eq!(metrics.snapshot(), CountersSnapshot::default());

        metrics.inc_slow_ticks();
        metrics.inc_slow_ticks();
        metrics.inc_match_panics();
        metrics.inc_kicked_slow();
        metrics.inc_protocol_mismatches();
        metrics.inc_rate_limited_events();
        metrics.inc_rate_limited_api();
        metrics.inc_rate_limited_auth();
        metrics.inc_mail_failures();
        metrics.inc_dropped_records();

        let snap = metrics.snapshot();
        assert_eq!(
            snap,
            CountersSnapshot {
                slow_ticks: 2,
                match_panics: 1,
                kicked_slow: 1,
                protocol_mismatches: 1,
                rate_limited_events: 1,
                rate_limited_api: 1,
                rate_limited_auth: 1,
                mail_failures: 1,
                dropped_records: 1,
            }
        );

        let first = metrics.take_sample_delta();
        assert_eq!(
            first,
            SampleDelta {
                slow_ticks: 2,
                panics: 1,
                kicked_slow: 1,
                protocol_mismatches: 1,
                rate_limited: 3,
                mail_failures: 1,
            }
        );

        // Second call with no increments returns zeros.
        assert_eq!(metrics.take_sample_delta(), SampleDelta::default());

        metrics.inc_rate_limited_api();
        metrics.inc_mail_failures();
        let second = metrics.take_sample_delta();
        assert_eq!(
            second,
            SampleDelta {
                rate_limited: 1,
                mail_failures: 1,
                ..SampleDelta::default()
            }
        );
    }
}
