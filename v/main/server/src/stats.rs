//! Shared UTC date and time helpers for usage analytics and exports.

/// Seconds in a day.
pub const DAY: i64 = 86_400;

/// The stretches offered by default, in days.
pub const STRETCHES: [u32; 5] = [1, 7, 30, 90, 365];
pub const DEFAULT_STRETCH: u32 = 30;

/// The UTC day number (days since 1970-01-01) for unix timestamp `ts`.
pub fn utc_day(ts: i64) -> i64 {
    ts.div_euclid(DAY)
}

/// The start of a stretch of `days` days ending at `now`: the start of the
/// UTC day `days - 1` days before today, so a stretch is whole days.
pub fn since(now: i64, days: u32) -> i64 {
    (utc_day(now) - i64::from(days.max(1)) + 1) * DAY
}

/// The date of day `day` (days since 1970), as `2026-01-31`.
pub fn date(day: i64) -> String {
    // Days to a civil date, after Howard Hinnant's `civil_from_days`.
    let shifted = day + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * of_year + 2) / 153;
    let day_of_month = of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

/// `at` (seconds since 1970) as `2026-01-31T23:59:59Z`.
pub fn timestamp(at: i64) -> String {
    let second = at.rem_euclid(DAY);
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        date(utc_day(at)),
        second / 3600,
        second / 60 % 60,
        second % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 20_000 * DAY + 12 * 3600;

    #[test]
    fn days_and_times_are_written_as_dates() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(59), "1970-03-01");
        assert_eq!(date(11_016), "2000-02-29");
        assert_eq!(date(19_723), "2024-01-01");
        assert_eq!(date(20_431), "2025-12-09");
        assert_eq!(timestamp(86_399), "1970-01-01T23:59:59Z");
        assert_eq!(utc_day(NOW), 20_000);
        // A stretch of one day starts at today's midnight.
        assert_eq!(since(NOW, 1), 20_000 * DAY);
        assert_eq!(since(NOW, 7), 19_994 * DAY);
        assert_eq!(STRETCHES[0], 1);
    }
}
