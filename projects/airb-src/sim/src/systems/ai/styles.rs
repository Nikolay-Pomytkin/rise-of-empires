//! Which style suits whom. Each bonus of an empire and its leader speaks for
//! a style, by points, so a new leader gets a sensible one without being
//! named here, and the opponents of a match share the styles out by them.
//!
//! A style is neither saved nor sent. The sim, a saved match carried on and
//! the client's panel each work it out from the seed, the opponents' levels
//! and who they lead.
use super::*;
use crate::data::EmpireData;
use shared::{Effect, Ruler};

/// What sets the draw between styles that suit equally apart from the
/// match's other draws.
const DRAW: u64 = 0x7374_796c_6573;

impl Strategy {
    /// The styles Medium and Hard opponents share out.
    pub const STYLES: [Self; 4] = [
        Self::Expansionist,
        Self::Isolationist,
        Self::Merchant,
        Self::Warmonger,
    ];

    /// How well each of [`Self::STYLES`] suits `ruler`: the points their
    /// empire's bonuses and their leader's have for it. None for a ruler
    /// who isn't in the data.
    pub fn points(ruler: &Ruler, empires: &EmpireData) -> [u32; 4] {
        let mut points = [0; 4];
        for (style, more) in empires.effects_of(ruler).filter_map(speaks_for) {
            for (sum, of) in points.iter_mut().zip(Self::STYLES) {
                *sum += if of == style { more } else { 0 };
            }
        }
        points
    }

    /// The style that suits `ruler` best: what an opponent of theirs plays
    /// when it is alone. Several if they suit equally, for the seed to
    /// choose from.
    pub fn suiting(ruler: &Ruler, empires: &EmpireData) -> Vec<Self> {
        let points = Self::points(ruler, empires);
        let most = points.iter().max();
        let styles = Self::STYLES.iter().zip(&points);
        styles
            .filter(|(_, points)| Some(*points) == most)
            .map(|(style, _)| *style)
            .collect()
    }

    /// How each computer opponent of the match seeded with `seed` plays:
    /// `opponents` has each one's level and who it leads, in the order of
    /// their seats. Easy and the tutorial's rival are even-handed. The
    /// others come four at a time (the last ones may be fewer), and no two
    /// of the same four are alike: of all ways to hand the styles out, they
    /// get the one with the most points together. The seed decides between
    /// ways that are as good.
    pub fn of_opponents(
        opponents: &[(AiDifficulty, Option<&Ruler>)],
        seed: u64,
        empires: &EmpireData,
    ) -> Vec<Self> {
        let mut styles = vec![Self::Balanced; opponents.len()];
        let mut dice = Dice(seed ^ DRAW);
        let with_style: Vec<usize> = (0..opponents.len())
            .filter(|&at| matches!(opponents[at].0, AiDifficulty::Medium | AiDifficulty::Hard))
            .collect();
        for four in with_style.chunks(Self::STYLES.len()) {
            let points: Vec<[u32; 4]> = four
                .iter()
                .map(|&at| opponents[at].1)
                .map(|ruler| ruler.map_or([0; 4], |ruler| Self::points(ruler, empires)))
                .collect();
            let together = |way: &[usize; 4]| -> u32 {
                points.iter().zip(way).map(|(points, &at)| points[at]).sum()
            };
            let most = ways().map(|way| together(&way)).max();
            let best: Vec<[usize; 4]> = ways().filter(|way| Some(together(way)) == most).collect();
            let way = best[dice.below(best.len() as u64) as usize];
            for (&at, style) in four.iter().zip(way) {
                styles[at] = Self::STYLES[style];
            }
        }
        styles
    }
}

impl AiPlayers {
    /// Have every opponent play the style that suits who it leads
    /// ([`Strategy::of_opponents`]), as `led` says. Once a match, when its
    /// rulers are seated: a style bends the profile it is given.
    pub(crate) fn take_styles<'a>(
        &mut self,
        seed: u64,
        led: impl Fn(PlayerId) -> Option<&'a Ruler>,
        empires: &EmpireData,
    ) {
        let opponents: Vec<_> = self
            .controllers
            .iter()
            .map(|(&id, controller)| (controller.difficulty, led(PlayerId(id))))
            .collect();
        let styles = Strategy::of_opponents(&opponents, seed, empires);
        for ((&id, controller), style) in self.controllers.iter_mut().zip(styles) {
            let style = lab_style(PlayerId(id), seed, style); let close = lab_named("OLD", PlayerId(id)) && lab_undoes("apart");
            controller.profile = if close { lab_close_style(controller.profile, style) } else { controller.profile.specialize(style) };
        }
    }
}

/// Every way to hand four styles out to four opponents: the places in
/// [`Strategy::STYLES`] of the first's, the second's and so on. Fewer
/// opponents take the first ones.
fn ways() -> impl Iterator<Item = [usize; 4]> {
    (0..256)
        .map(|n| [n & 3, n >> 2 & 3, n >> 4 & 3, n >> 6])
        .filter(|way| (0..4).all(|style| way.contains(&style)))
}

/// The style `effect` speaks for, if any, and how loudly: a point for every
/// percent, and ten for what empires and leaders give instead of ten percent
/// (a point of armour, a tile of border, a hit point a second, ten gold a
/// minute, room for a hundred more of everything). Two are worth more: a
/// city more, and taxation, which at 50% pays some 25 gold a minute for
/// every city.
fn speaks_for(effect: &Effect) -> Option<(Strategy, u32)> {
    use Strategy::{Expansionist, Isolationist, Merchant, Warmonger};
    let percent_of = |percent: i32| u32::try_from(percent).unwrap_or(0);
    Some(match *effect {
        Effect::AttackBonus { unit, percent } | Effect::SpeedBonus { unit, percent } => {
            (fielding(unit)?, percent)
        }
        Effect::ArmorBonus { unit, amount } => (fielding(unit)?, 10 * amount),
        Effect::ProductionSpeedBonus { percent } => (Warmonger, percent_of(percent)),
        Effect::UnitAttackBonus { amount } => (Warmonger, 10 * percent_of(amount)),
        Effect::NoAttrition => (Warmonger, 10),

        Effect::TradeBonus { percent } => (Merchant, percent),
        Effect::Tribute { per_minute, .. } => (Merchant, per_minute),
        Effect::StorageBonus { amount } => (Merchant, amount / 10),
        Effect::Taxation { percent } => (Merchant, percent / 2),

        Effect::CityLimitBonus { amount } => (Expansionist, 15 * amount),
        Effect::BorderBonus { tiles } => (Expansionist, 10 * tiles),
        Effect::WaterSpeed { percent } => (Expansionist, percent),

        Effect::CityDefenceBonus { hp_percent, .. } => (Isolationist, hp_percent),
        Effect::AttritionBonus { per_second } | Effect::Healing { per_second } => {
            (Isolationist, 10 * per_second)
        }
        Effect::BuildSpeedBonus { percent } => (Isolationist, percent_of(percent)),
        Effect::ResearchDiscount { percent } => (Isolationist, percent),

        // Gold is the Merchant's and knowledge the Isolationist's, who
        // spends it on research. Everyone lives on the rest.
        Effect::GatherRateBonus { resource, percent } => {
            (gathering(resource)?, percent_of(percent))
        }
        Effect::BoostBonus { resource, percent } => (gathering(resource)?, percent),
        _ => return None,
    })
}

/// The style that a better `unit` speaks for.
fn fielding(unit: UnitType) -> Option<Strategy> {
    match unit {
        UnitType::Warship | UnitType::HeavyWarship | UnitType::FishingBoat => {
            Some(Strategy::Expansionist)
        }
        UnitType::Caravan | UnitType::Merchant => Some(Strategy::Merchant),
        _ => unit.is_military().then_some(Strategy::Warmonger),
    }
}

/// The style that more of `resource` speaks for.
fn gathering(resource: ResourceType) -> Option<Strategy> {
    match resource {
        ResourceType::Gold => Some(Strategy::Merchant),
        ResourceType::Knowledge => Some(Strategy::Isolationist),
        _ => None,
    }
}

/// For the lab: the style of `player`, who has the style `usual`.
fn lab_style(player: PlayerId, seed: u64, usual: Strategy) -> Strategy {
    if usual == Strategy::Balanced { return usual }
    let by_seat = [Strategy::Expansionist, Strategy::Isolationist, Strategy::Merchant, Strategy::Warmonger][usize::from(((seed ^ (seed >> 32)) as u8).wrapping_add(player.0) % 4)];
    let set = std::env::var("STYLES").ok().and_then(|list| list.split(',').find_map(|p| p.strip_prefix(&format!("{}:", player.0)).map(str::to_owned)));
    let style = match set {
        Some(name) => Strategy::STYLES.into_iter().find(|s| s.label() == name).expect("a style"),
        None if lab_named("OLD", player) && lab_undoes("styles") => by_seat,
        None => usual,
    };
    println!("STYLE p{} {} suits {} by seat {}", player.0, style.label(), usual.label(), by_seat.label());
    style
}

/// For the lab: the styles as they were in #262.
fn lab_close_style(mut p: AiProfile, strategy: Strategy) -> AiProfile {
    p.strategy = strategy;
    match strategy {
        Strategy::Balanced => {}
        Strategy::Expansionist => if p.expands { p.improves_first = false; p.expand_lead = 2; p.work[1].1 = 10; },
        Strategy::Isolationist => { p.improves_first = true; p.expand_lead = 0; p.work[2].1 = 6; p.army_share = p.army_share * 95 / 100; }
        Strategy::Merchant => { p.work[1].1 = 10; p.improves_first = false; p.army_share = p.army_share * 90 / 100; p.work_share += 2; }
        Strategy::Warmonger => { p.improves_first = false; p.barracks_lead = 2; p.work[0].1 = 10; p.army_share = p.army_share * 110 / 100; p.work_share = p.work_share.saturating_sub(2); }
    }
    p
}
