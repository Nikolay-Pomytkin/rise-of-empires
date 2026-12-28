//! Every effect the game can make: its takes, how loud it is, how often it
//! may be heard, and which part of the mix it belongs to. To turn a whole
//! part up or down, change its one number in [`Part::level`].
use crate::settings::Settings;

/// In order of importance: when room runs out, the first are heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub(crate) enum Cue {
    // What the game tells its player.
    Won,
    Lost,
    Fallen,
    Alarm,
    /// Aircraft on their way to bomb something of the player's.
    Siren,
    RaceRival,
    Race,
    Taken,
    Wonder,
    WonderRival,
    Age,
    Founded,
    WonderBegun,
    RaceOver,
    Goal,
    Research,
    Tick,
    Chat,
    News,
    Built,
    Trained,
    // Answers to the player's own hand.
    Refused,
    Deal,
    AttackOrder,
    Order,
    Select,
    Ready,
    March,
    Charge,
    Labour,
    // Weapons and what they strike.
    Collapse,
    Gun,
    Cannon,
    Tank,
    Blast,
    StoneHit,
    Splash,
    Burst,
    Shot,
    Siege,
    Bow,
    Sling,
    Clash,
    Spear,
    Bayonet,
    Bullet,
    Hit,
    // Aircraft, their bombs, and the guns that shoot at them.
    ShotDown,
    Bomb,
    Flak,
    Jets,
    Biplanes,
    Airburst,
    BombFalls,
    // On the move.
    Engine,
    Steamer,
    Hoof,
    Wheels,
    Oars,
    Step,
    // Work.
    Coins,
    Build,
    Factory,
    Forge,
    Pump,
    Saw,
    Mill,
    Refinery,
    Airfield,
    Chop,
    DoubleChop,
    Pick,
    Nets,
    Pigs,
    Reap,
    Harbor,
    Market,
    Stable,
    // Animals. The land's own sounds are in `nature.rs`.
    Gull,
    Bird,
    Dove,
    Owl,
}

/// The parts of the mix, for turning each up or down as one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Part {
    News,
    Hand,
    Battle,
    Air,
    Travel,
    Work,
    Nature,
}

impl Part {
    /// How loud a part is beside how it was first made (1). Nature's number
    /// also counts for the wind, the water, the leaves and the crickets.
    pub(super) const fn level(self) -> f32 {
        match self {
            Self::News => 1.0,
            Self::Hand => 1.0,
            Self::Battle => 1.0,
            Self::Air => 1.0,
            Self::Travel => 1.0,
            Self::Work => 1.0,
            Self::Nature => 1.0,
        }
    }

    /// The most voices sounding at once when one of this part may still
    /// begin, and the most of its own. News always finds room. Those of
    /// aircraft count by themselves: a raid takes no voice from the battle
    /// below it, nor the battle from the raid.
    pub(super) fn room(self) -> (usize, usize) {
        match self {
            Self::News | Self::Hand => (16, 6),
            Self::Battle => (12, 10),
            Self::Air => (8, 8),
            Self::Travel => (9, 3),
            Self::Work => (8, 3),
            Self::Nature => (8, 2),
        }
    }

    /// How far it steps back while the player is being told something.
    pub(super) fn yields(self) -> f32 {
        match self {
            Self::News | Self::Hand => 0.0,
            Self::Battle | Self::Air => 0.3,
            Self::Travel | Self::Work | Self::Nature => 0.55,
        }
    }

    /// The channel in the player's settings that governs it.
    pub(super) fn channel(self, settings: &Settings) -> f32 {
        match self {
            Self::Work | Self::Nature => settings.ambience_volume,
            _ => settings.effects_volume,
        }
    }
}

struct Spec {
    cue: Cue,
    part: Part,
    /// Its takes. One is picked each time, never the same twice running.
    files: &'static [&'static str],
    gain: f32,
    /// The least seconds from one to the next.
    wait: f32,
    /// The first era anything in it belongs to: not loaded before then.
    era: u8,
}

const fn spec(
    cue: Cue,
    part: Part,
    files: &'static [&'static str],
    gain: f32,
    wait: f32,
    era: u8,
) -> Spec {
    Spec {
        cue,
        part,
        files,
        gain,
        wait,
        era,
    }
}

#[rustfmt::skip]
const TABLE: [Spec; Cue::Owl as usize + 1] = {
    use Part::*;
    [
        spec(Cue::Won, News, &["won"], 0.70, 9.0, 1),
        spec(Cue::Lost, News, &["lost"], 0.70, 9.0, 1),
        spec(Cue::Fallen, News, &["fallen"], 0.70, 3.0, 1),
        spec(Cue::Alarm, News, &["alarm"], 0.65, 12.0, 1),
        // RaidWatch groups targets and spaces its own warnings.
        spec(Cue::Siren, News, &["siren"], 0.80, 0.0, 3),
        spec(Cue::RaceRival, News, &["race_rival"], 0.66, 3.0, 1),
        spec(Cue::Race, News, &["race"], 0.58, 3.0, 1),
        spec(Cue::Taken, News, &["taken"], 0.60, 3.0, 1),
        spec(Cue::Wonder, News, &["wonder"], 0.60, 3.0, 1),
        spec(Cue::WonderRival, News, &["wonder_rival"], 0.56, 3.0, 1),
        spec(Cue::Age, News, &["age"], 0.47, 2.0, 1),
        spec(Cue::Founded, News, &["founded"], 0.48, 3.0, 1),
        spec(Cue::WonderBegun, News, &["wonder_begun"], 0.44, 3.0, 1),
        spec(Cue::RaceOver, News, &["race_over"], 0.44, 2.0, 1),
        spec(Cue::Goal, News, &["goal"], 0.43, 2.0, 1),
        spec(Cue::Research, News, &["research"], 0.34, 1.0, 1),
        spec(Cue::Tick, News, &["tick"], 0.70, 0.5, 1),
        spec(Cue::Chat, News, &["chat"], 0.34, 0.8, 1),
        spec(Cue::News, News, &["news"], 0.33, 4.0, 1),
        spec(Cue::Built, News, &["built"], 0.34, 5.0, 1),
        spec(Cue::Trained, News, &["trained"], 0.28, 8.0, 1),
        spec(Cue::Refused, Hand, &["refused"], 0.42, 0.3, 1),
        spec(Cue::Deal, Hand, &["coins", "coins_2"], 0.27, 0.12, 1),
        spec(Cue::AttackOrder, Hand, &["attack_order"], 0.17, 0.115, 1),
        spec(Cue::Order, Hand, &["order"], 0.17, 0.115, 1),
        spec(Cue::Select, Hand, &["select"], 0.14, 0.095, 1),
        // The local empire supplies these takes (replies.rs). Waits are
        // per response, in addition to the pause shared by all four.
        spec(Cue::Ready, Hand, &[], 0.33, 8.0, 1),
        spec(Cue::March, Hand, &[], 0.35, 4.5, 1),
        spec(Cue::Charge, Hand, &[], 0.39, 4.5, 1),
        spec(Cue::Labour, Hand, &[], 0.35, 7.0, 1),
        spec(Cue::Collapse, Battle, &["collapse"], 0.48, 1.5, 1),
        spec(Cue::Gun, Battle, &["gun"], 0.68, 0.62, 4),
        spec(Cue::Cannon, Battle, &["cannon"], 0.50, 0.52, 1),
        spec(Cue::Tank, Battle, &["tank"], 0.62, 0.45, 4),
        spec(Cue::Blast, Battle, &["blast"], 0.48, 0.57, 1),
        spec(Cue::StoneHit, Battle, &["stone_hit", "stone_hit_2"], 0.48, 0.57, 1),
        spec(Cue::Splash, Battle, &["splash"], 0.40, 0.7, 1),
        spec(Cue::Burst, Battle, &["burst", "burst_2", "burst_3"], 0.56, 0.24, 3),
        spec(Cue::Shot, Battle, &["shot", "shot_2", "shot_3"], 0.38, 0.175, 2),
        spec(Cue::Siege, Battle, &["siege"], 0.38, 0.45, 1),
        spec(Cue::Bow, Battle, &["bow", "bow_2", "bow_3"], 0.34, 0.22, 1),
        spec(Cue::Sling, Battle, &["sling", "sling_2"], 0.46, 0.24, 1),
        spec(Cue::Clash, Battle, &["clash", "clash_2", "clash_3"], 0.38, 0.25, 1),
        spec(Cue::Spear, Battle, &["spear", "spear_2", "spear_3"], 0.46, 0.25, 1),
        spec(Cue::Bayonet, Battle, &["bayonet", "bayonet_2"], 0.50, 0.25, 3),
        spec(Cue::Bullet, Battle, &["bullet", "bullet_2"], 0.32, 0.18, 2),
        spec(Cue::Hit, Battle, &["hit", "hit_2", "hit_3"], 0.29, 0.18, 1),
        spec(Cue::ShotDown, Air, &["shot_down"], 0.70, 2.5, 3),
        spec(Cue::Bomb, Air, &["bomb", "bomb_2", "bomb_3"], 0.68, 0.45, 3),
        spec(Cue::Flak, Air, &["flak", "flak_2", "flak_3"], 0.54, 0.3, 3),
        spec(Cue::Jets, Air, &["jets"], 0.50, 3.1, 4),
        spec(Cue::Biplanes, Air, &["biplanes"], 0.47, 3.6, 3),
        spec(Cue::Airburst, Air, &["airburst", "airburst_2"], 0.34, 0.35, 3),
        spec(Cue::BombFalls, Air, &["bomb_falls"], 0.43, 1.2, 3),
        spec(Cue::Engine, Travel, &["engine"], 0.22, 1.5, 4),
        spec(Cue::Steamer, Travel, &["steamer"], 0.19, 2.0, 3),
        spec(Cue::Hoof, Travel, &["hoof", "hoof_2"], 0.22, 0.51, 1),
        spec(Cue::Wheels, Travel, &["wheels"], 0.16, 1.7, 1),
        spec(Cue::Oars, Travel, &["oars"], 0.16, 2.1, 1),
        spec(Cue::Step, Travel, &["step", "step_2", "step_3"], 0.14, 0.305, 1),
        spec(Cue::Coins, Work, &["coins", "coins_2"], 0.34, 3.0, 1),
        spec(Cue::Build, Work, &["build", "build_2", "build_3"], 0.50, 2.8, 1),
        spec(Cue::Factory, Work, &["factory"], 0.36, 7.5, 3),
        spec(Cue::Forge, Work, &["forge"], 0.36, 6.1, 1),
        spec(Cue::Pump, Work, &["pump"], 0.32, 7.5, 2),
        spec(Cue::Saw, Work, &["saw"], 0.27, 8.5, 3),
        spec(Cue::Mill, Work, &["mill"], 0.25, 8.5, 1),
        spec(Cue::Refinery, Work, &["refinery"], 0.27, 9.5, 3),
        spec(Cue::Airfield, Work, &["airfield"], 0.33, 8.5, 3),
        spec(Cue::Chop, Work, &["chop_3"], 0.48, 5.5, 1),
        spec(Cue::DoubleChop, Work, &["chop", "chop_2"], 0.48, 5.5, 1),
        spec(Cue::Pick, Work, &["pick", "pick_2", "pick_3"], 0.42, 6.0, 1),
        spec(Cue::Nets, Work, &["nets"], 0.27, 7.0, 1),
        spec(Cue::Pigs, Work, &["pigs", "pigs_2"], 0.26, 11.0, 1),
        spec(Cue::Reap, Work, &["reap", "reap_2"], 0.24, 7.0, 1),
        spec(Cue::Harbor, Work, &["harbor"], 0.33, 7.8, 1),
        spec(Cue::Market, Work, &["market"], 0.29, 6.7, 1),
        spec(Cue::Stable, Work, &["snort"], 0.23, 14.0, 1),
        spec(Cue::Gull, Nature, &["gull", "gull_2"], 0.33, 9.0, 1),
        spec(Cue::Bird, Nature, &["bird", "bird_2", "bird_3", "bird_4"], 0.33, 2.0, 1),
        spec(Cue::Dove, Nature, &["dove"], 0.33, 12.0, 1),
        spec(Cue::Owl, Nature, &["owl"], 0.33, 14.0, 1),
    ]
};

// Each row in its cue's place, checked as this compiles.
const _: () = {
    let mut i = 0;
    while i < TABLE.len() {
        assert!(TABLE[i].cue as usize == i);
        assert!(TABLE[i].files.is_empty() == TABLE[i].cue.spoken());
        i += 1;
    }
};

impl Cue {
    /// Every cue, the most important first.
    pub(super) fn all() -> impl Iterator<Item = Self> {
        TABLE.iter().map(|spec| spec.cue)
    }

    fn spec(self) -> &'static Spec {
        &TABLE[self as usize]
    }

    pub(super) fn part(self) -> Part {
        self.spec().part
    }

    pub(super) fn files(self) -> &'static [&'static str] {
        self.spec().files
    }

    pub(super) fn wait(self) -> f32 {
        self.spec().wait
    }

    /// Whose wait it shares: a crowd with all sorts of arms strikes no more
    /// often than a crowd with one.
    pub(super) fn kin(self) -> Self {
        match self {
            Self::Gun | Self::Tank => Self::Cannon,
            Self::AttackOrder => Self::Order,
            Self::StoneHit | Self::Splash => Self::Blast,
            Self::Jets => Self::Biplanes,
            Self::Burst => Self::Shot,
            Self::Sling => Self::Bow,
            Self::Spear | Self::Bayonet => Self::Clash,
            Self::Bullet => Self::Hit,
            Self::DoubleChop => Self::Chop,
            cue => cue,
        }
    }

    pub(super) fn era(self) -> u8 {
        self.spec().era
    }

    /// How many of its part's voices it leaves to what matters more. Guns
    /// that fire every half second would hold them all, and nobody would hear
    /// a squadron go down.
    pub(super) fn leaves(self) -> usize {
        match self {
            Self::Flak | Self::Airburst | Self::BombFalls => 3,
            Self::Bomb | Self::Jets | Self::Biplanes => 1,
            _ => 0,
        }
    }

    /// Always at its own pitch, and never kept out by a crowd.
    pub(super) fn alert(self) -> bool {
        matches!(self.part(), Part::News | Part::Hand)
    }

    /// News worth waiting to say. The rest is dropped if something else is
    /// being said: the next soldier out of the barracks will do as well.
    pub(super) fn keeps(self) -> bool {
        self.part() == Part::News
            && !matches!(
                self,
                Self::Tick | Self::Chat | Self::News | Self::Built | Self::Trained
            )
    }

    pub(super) fn volume(self, settings: &Settings) -> f32 {
        let part = self.part();
        settings.master_volume * part.channel(settings) * part.level() * self.spec().gain
    }
}
