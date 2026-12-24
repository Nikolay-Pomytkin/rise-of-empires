//! Trade: what a caravan earns walking between two of its owner's cities.
//!
//! A caravan goes back and forth between two trade posts (a market or a
//! town center, `trade_post` in buildings.roe) in different cities, and is
//! paid in gold each time it arrives at one. The sim pays it and the client
//! shows the same numbers, so both work them out here, in integers.
//!
//! Pay grows with the square of the route's length, so a trip to a far city
//! pays more than one to a near city by more than the extra walk: a caravan
//! makes fewer trips a minute on a longer route (one over the length), so
//! with pay that only grew with the length the gold a minute would be the
//! same at any distance. With the square, the gold a minute grows with the
//! length, and far cities are worth connecting.
//!
//! The numbers, for a caravan's 2.5 tiles a second (units.roe):
//!
//! | Route (tiles) | Gold a trip | Trips a minute | Gold a minute |
//! |---|---|---|---|
//! | 15 | 0 | 10 | 0 |
//! | 20 | 1 | 7.5 | 7.5 |
//! | 30 | 3 | 5 | 15 |
//! | 45 | 6 | 3.3 | 20 |
//! | 60 | 12 | 2.5 | 30 |
//!
//! Those are trips in a straight line; round buildings and corners a
//! caravan makes somewhat fewer, so a typical 30-tile route brings in about
//! 12 to 15 gold a minute, what a fishing boat nets (12).

/// A trip pays the route's length squared over this, in gold.
pub const TRADE_DIVISOR: u32 = 300;

/// The most a trip pays, however far it goes (reached at 123 tiles).
pub const MAX_GOLD_PER_TRIP: u32 = 50;

/// A caravan has arrived at a trade post once it is this near its edge, in
/// tiles: where it stops beside the building, with room for others jostling
/// for the same spot.
pub const TRADE_REACH: f32 = 1.5;

/// The tile under grid position (x, z), as the borders count them.
fn tile(x: f32, z: f32) -> (i64, i64) {
    if !x.is_finite() || !z.is_finite() {
        return (0, 0);
    }
    ((x + 0.5).floor() as i64, (z + 0.5).floor() as i64)
}

/// How long a route between two trade posts at grid positions `a` and `b`
/// is, in tiles: the larger of the two differences between their tiles
/// (Chebyshev distance), in integers so every machine agrees.
pub fn route_tiles(a: (f32, f32), b: (f32, f32)) -> u32 {
    let (ax, az) = tile(a.0, a.1);
    let (bx, bz) = tile(b.0, b.1);
    (ax - bx)
        .abs()
        .max((az - bz).abs())
        .min(i64::from(u32::MAX)) as u32
}

/// The gold a caravan is paid on arriving at either end of a route
/// `tiles` long: `tiles² / TRADE_DIVISOR`, at most [`MAX_GOLD_PER_TRIP`].
pub fn gold_per_trip(tiles: u32) -> u32 {
    let squared = u64::from(tiles) * u64::from(tiles);
    (squared / u64::from(TRADE_DIVISOR)).min(u64::from(MAX_GOLD_PER_TRIP)) as u32
}

/// What a caravan of a player whose caravans are paid `bonus` percent more
/// (the Grand Bazaar's `TradeBonus`) is paid a trip on a route `tiles`
/// long: [`gold_per_trip`], capped as ever, then raised by the bonus.
pub fn paid_per_trip(tiles: u32, bonus: u32) -> u32 {
    (u64::from(gold_per_trip(tiles)) * (100 + u64::from(bonus)) / 100) as u32
}

/// About how much gold a minute a caravan walking `speed_centi` hundredths
/// of a tile a second brings in on a route `tiles` long, if it walked
/// straight, for an owner whose caravans are paid `bonus` percent more:
/// the pay a trip times the trips a minute. The resource bar counts it.
pub fn gold_per_minute(tiles: u32, speed_centi: u32, bonus: u32) -> u32 {
    if tiles == 0 {
        return 0;
    }
    let per_trip = u64::from(paid_per_trip(tiles, bonus));
    // Trips a minute: speed × 60 / tiles.
    (per_trip * u64::from(speed_centi) * 60 / (100 * u64::from(tiles))) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_as_long_as_its_longer_side_in_whole_tiles() {
        assert_eq!(route_tiles((0.0, 0.0), (30.0, 0.0)), 30);
        assert_eq!(route_tiles((0.0, 0.0), (-12.0, 20.0)), 20);
        // Half tiles round to the tile they are on.
        assert_eq!(route_tiles((0.4, 0.0), (10.6, 0.0)), 11);
        assert_eq!(route_tiles((0.0, 0.0), (0.0, 0.0)), 0);
        assert_eq!(route_tiles((f32::NAN, 0.0), (5.0, 0.0)), 5);
    }

    #[test]
    fn far_cities_pay_more_a_trip_and_more_a_minute() {
        assert_eq!(gold_per_trip(10), 0);
        assert_eq!(gold_per_trip(20), 1);
        assert_eq!(gold_per_trip(30), 3);
        assert_eq!(gold_per_trip(60), 12);
        assert_eq!(gold_per_trip(10_000), MAX_GOLD_PER_TRIP);
        // A bonus raises the capped pay: the longest route pays 75 at +50%.
        assert_eq!(paid_per_trip(10_000, 50), 75);
        assert_eq!(paid_per_trip(10_000, 0), MAX_GOLD_PER_TRIP);
        assert_eq!(paid_per_trip(0, 50), 0);
        // Pay a minute grows with the route, where linear pay would leave
        // it the same.
        let speed = 250;
        assert!(gold_per_minute(60, speed, 0) > gold_per_minute(30, speed, 0));
        assert!(gold_per_minute(30, speed, 0) > gold_per_minute(20, speed, 0));
        assert_eq!(gold_per_minute(0, speed, 0), 0);
    }

    #[test]
    fn a_thirty_tile_route_earns_about_what_a_fishing_boat_does() {
        // 3 gold a trip, 2.5 × 60 / 30 = 5 trips a minute in a straight
        // line: 15 a minute, somewhat less round corners. A fishing boat
        // nets 12 gold a minute (units.roe).
        assert_eq!(gold_per_minute(30, 250, 0), 15);
        // Half as much again with the Grand Bazaar, rounded down a trip
        // (3 gold becomes 4): 20 a minute.
        assert_eq!(gold_per_minute(30, 250, 50), 20);
        let walked = gold_per_minute(30, 250, 0) * 100 / 120;
        assert!((10..=15).contains(&walked), "{walked}");
    }
}
