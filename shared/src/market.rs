//! The market exchange: food, wood, stone and oil bought and sold for gold,
//! a lot at a time, at prices every player shares.
//!
//! Each resource has one price for the whole match, in gold per lot. A
//! purchase by anyone raises it, a sale lowers it, and between trades it
//! creeps back toward where it started. Buying costs more than the price and
//! selling pays less (the market's cut, [`SPREAD_PERCENT`]), so buying and
//! selling straight back always loses gold.
//!
//! Integers only: the sim keeps the prices ([`MarketPrices`]), hashes them
//! and sends them in every snapshot, and the client reads them from there.

use serde::{Deserialize, Serialize};

use crate::hash::StateHasher;
use crate::resources::ResourceType;

/// How much of a resource one trade buys or sells.
pub const LOT: u32 = 100;

/// The market's cut, in percent of the price: a lot is bought for this much
/// more than the price and sold for this much less.
pub const SPREAD_PERCENT: u32 = 30;

/// How far one trade moves a price, in percent of it (at least a gold).
pub const STEP_PERCENT: u32 = 3;

/// A price never falls below this, nor rises above [`MAX_PRICE`].
pub const MIN_PRICE: u32 = 20;
pub const MAX_PRICE: u32 = 999;

/// How often each price moves a gold back toward its starting price.
pub const SETTLE_SECONDS: u32 = 5;

/// What can be traded, in the order the prices are kept.
pub const TRADED: [ResourceType; 4] = [
    ResourceType::Food,
    ResourceType::Wood,
    ResourceType::Stone,
    ResourceType::Oil,
];

/// Whether `resource` is bought and sold at the market (gold is what it is
/// paid in, and knowledge can't be traded).
pub fn traded(resource: ResourceType) -> bool {
    TRADED.contains(&resource)
}

/// The price a resource starts at, and settles back to: gold per lot.
pub fn base_price(resource: ResourceType) -> u32 {
    match resource {
        ResourceType::Stone => 120,
        ResourceType::Oil => 150,
        _ => 100,
    }
}

/// Whether a trade buys or sells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Deal {
    Buy,
    Sell,
}

/// The price of each traded resource, in gold per [`LOT`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MarketPrices {
    /// In [`TRADED`] order.
    pub prices: [u32; 4],
}

impl Default for MarketPrices {
    fn default() -> Self {
        Self {
            prices: TRADED.map(base_price),
        }
    }
}

impl MarketPrices {
    fn slot(resource: ResourceType) -> Option<usize> {
        TRADED.iter().position(|&r| r == resource)
    }

    /// The price of a lot of `resource`, before the market's cut.
    pub fn price(&self, resource: ResourceType) -> Option<u32> {
        Some(self.prices[Self::slot(resource)?])
    }

    /// The gold a lot of `resource` costs to buy, or pays when sold.
    pub fn gold_for(&self, resource: ResourceType, deal: Deal) -> Option<u32> {
        let price = self.price(resource)?;
        Some(match deal {
            Deal::Buy => (price * (100 + SPREAD_PERCENT)).div_ceil(100),
            Deal::Sell => price * (100 - SPREAD_PERCENT) / 100,
        })
    }

    /// Move the price of `resource` for a lot traded: up for a purchase,
    /// down for a sale.
    pub fn trade(&mut self, resource: ResourceType, deal: Deal) {
        let Some(slot) = Self::slot(resource) else {
            return;
        };
        let price = self.prices[slot];
        let step = (price * STEP_PERCENT / 100).max(1);
        self.prices[slot] = match deal {
            Deal::Buy => price + step,
            Deal::Sell => price.saturating_sub(step),
        }
        .clamp(MIN_PRICE, MAX_PRICE);
    }

    /// Move every price a gold back toward where it started.
    pub fn settle(&mut self) {
        for (price, resource) in self.prices.iter_mut().zip(TRADED) {
            let base = base_price(resource);
            *price = match (*price).cmp(&base) {
                std::cmp::Ordering::Less => *price + 1,
                std::cmp::Ordering::Greater => *price - 1,
                std::cmp::Ordering::Equal => base,
            };
        }
    }

    /// How far `resource` is from its starting price, in percent: positive
    /// when dearer.
    pub fn change_percent(&self, resource: ResourceType) -> Option<i32> {
        let price = self.price(resource)? as i32;
        let base = base_price(resource) as i32;
        Some((price - base) * 100 / base)
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        for price in self.prices {
            h.u32(price);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buying_raises_a_price_and_selling_lowers_it() {
        let mut market = MarketPrices::default();
        let wood = ResourceType::Wood;
        assert_eq!(market.price(wood), Some(100));
        assert_eq!(market.gold_for(wood, Deal::Buy), Some(130));
        assert_eq!(market.gold_for(wood, Deal::Sell), Some(70));
        market.trade(wood, Deal::Buy);
        market.trade(wood, Deal::Buy);
        assert_eq!(market.price(wood), Some(106));
        // Other prices don't move.
        assert_eq!(market.price(ResourceType::Food), Some(100));
        for _ in 0..10 {
            market.trade(wood, Deal::Sell);
        }
        // Ten sales from 106, each 3% off.
        assert_eq!(market.price(wood), Some(83));
        assert_eq!(market.change_percent(wood), Some(-17));
        // Gold and knowledge aren't traded.
        assert_eq!(market.price(ResourceType::Gold), None);
        assert_eq!(market.price(ResourceType::Knowledge), None);
    }

    #[test]
    fn buying_and_selling_straight_back_loses_gold() {
        for resource in TRADED {
            for start in [MIN_PRICE, 100, 400, MAX_PRICE] {
                let mut market = MarketPrices::default();
                market.prices[MarketPrices::slot(resource).unwrap()] = start;
                let paid = market.gold_for(resource, Deal::Buy).unwrap();
                market.trade(resource, Deal::Buy);
                let back = market.gold_for(resource, Deal::Sell).unwrap();
                assert!(back < paid, "{resource:?} at {start}: {paid} -> {back}");
            }
        }
    }

    #[test]
    fn prices_stay_in_bounds_and_settle_back() {
        let mut market = MarketPrices::default();
        for _ in 0..500 {
            market.trade(ResourceType::Stone, Deal::Buy);
            market.trade(ResourceType::Food, Deal::Sell);
        }
        assert_eq!(market.price(ResourceType::Stone), Some(MAX_PRICE));
        assert_eq!(market.price(ResourceType::Food), Some(MIN_PRICE));
        for _ in 0..MAX_PRICE {
            market.settle();
        }
        assert_eq!(market, MarketPrices::default());
    }
}
