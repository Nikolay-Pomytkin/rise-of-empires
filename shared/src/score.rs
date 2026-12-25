//! What the score in the empires panel counts. The game reckons it
//! (`client/src/ui/score.rs`), the wiki lists it, and it never reaches the
//! sim.

/// Points for each unit of population.
pub const PER_POPULATION: u32 = 10;
/// Points for each soldier or warship, on top of its population.
pub const PER_SOLDIER: u32 = 5;
/// Resources spent on finished buildings that make a point.
pub const SPENT_FOR_A_POINT: u32 = 10;
/// Income a minute, every resource together, that makes a point.
pub const INCOME_FOR_A_POINT: u32 = 2;
/// Resources in store that make a point.
pub const STORED_FOR_A_POINT: u32 = 10;
/// Points for each age advanced.
pub const PER_AGE: u32 = 150;
/// Points for each technology.
pub const PER_TECHNOLOGY: u32 = 30;
