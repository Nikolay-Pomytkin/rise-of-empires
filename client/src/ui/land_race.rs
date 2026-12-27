//! The race for the land in a territory match: how near each empire is to
//! winning, the countdown everyone sees over the map while one holds enough
//! of the settled land, and the news when a countdown starts, breaks or runs
//! out.
//!
//! The sim keeps each player's share and countdown
//! (`PlayerSnapshot::settled_share`, `wins_at`); all of this is read from
//! them.

use std::collections::BTreeMap;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Stroke, StrokeKind};
use shared::{
    BuildingType, EntityType, PlayerId, PlayerSnapshot, PlayerStatus, VictoryCondition,
    WorldSnapshot, TERRITORY_CITIES, TERRITORY_HOLD_SECONDS, TERRITORY_WIN_PERMILLE,
};

use super::battle::Tone;
use super::theme::{self, palette};
use crate::input::SelectionState;
use crate::session::{MatchRoster, SimSession};
use crate::sound::Cue;

/// An empire this near the share that wins, in thousandths, is close.
const CLOSE: u32 = 100;
/// The countdown stands out more once it has this long to go, in seconds.
const LAST_CALL: u64 = 60;
/// The plaque's least width, in points.
const WIDTH: f32 = 330.0;
/// Room left under the plaque for what comes below it.
const GAP: f32 = 8.0;

/// How a player stands in the race for the land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Claim {
    /// Their share of the settled land, in thousandths.
    pub share: u32,
    /// Their cities that count: finished, and settled if taken.
    pub cities: u32,
    /// Seconds until they win, while their countdown runs.
    pub left: Option<u64>,
}

impl Claim {
    pub fn of(player: &PlayerSnapshot, snapshot: &WorldSnapshot, rate: u32) -> Self {
        let cities = snapshot
            .entities
            .iter()
            .filter(|e| {
                e.owner == Some(player.id)
                    && e.entity_type == EntityType::Building(BuildingType::TownCenter)
                    && e.construction.is_none()
                    && e.assimilating.is_none()
            })
            .count() as u32;
        Self {
            share: player.settled_share,
            cities,
            left: player
                .wins_at
                .filter(|_| player.status == PlayerStatus::Playing)
                .map(|tick| {
                    tick.saturating_sub(snapshot.tick)
                        .div_ceil(u64::from(rate.max(1)))
                }),
        }
    }

    /// What they hold of what wins, a line each.
    pub fn needs(&self) -> [String; 2] {
        [
            format!(
                "Settled land: {}% ({}% wins)",
                self.share / 10,
                TERRITORY_WIN_PERMILLE / 10
            ),
            format!("Cities: {} (at least {TERRITORY_CITIES})", self.cities),
        ]
    }

    /// Whether they are about to start a countdown, or have: a little more
    /// land, or a city, away from it.
    pub fn close(&self) -> bool {
        self.left.is_some()
            || (self.share + CLOSE >= TERRITORY_WIN_PERMILLE && self.cities + 1 >= TERRITORY_CITIES)
    }
}

/// "2:41".
pub(super) fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// A player's countdown, as the news compares it from one look to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Seen {
    /// The tick it ends at, while there is one.
    ends: Option<u64>,
    playing: bool,
    won: bool,
}

pub(super) type Countdowns = BTreeMap<PlayerId, Seen>;

pub(super) fn countdowns(snapshot: &WorldSnapshot) -> Countdowns {
    snapshot
        .players
        .iter()
        .map(|p| {
            let seen = Seen {
                ends: p.wins_at,
                playing: p.status == PlayerStatus::Playing,
                won: p.status == PlayerStatus::Won,
            };
            (p.id, seen)
        })
        .collect()
}

/// Countdowns started, stopped and run out between two looks: a notice for
/// everyone, told from `me`'s side. The plaque has the numbers, so these say
/// what to do. Empires are named by `name`.
pub(super) fn news(
    before: &Countdowns,
    now: &Countdowns,
    me: PlayerId,
    name: impl Fn(PlayerId) -> String,
) -> Vec<(String, Tone)> {
    let mut news = Vec::new();
    // Someone already out only watches.
    let playing = now.get(&me).is_some_and(|mine| mine.playing);
    for (player, seen) in now {
        let mine = *player == me;
        let empire = super::battle::capitalised(&name(*player));
        let Some(was) = before.get(player) else {
            continue;
        };
        news.push(match (was.ends, seen.ends) {
            // Run out: the end-of-match screen says so too.
            (_, Some(_)) if seen.won && !was.won => {
                if mine {
                    ("You have won by land!".to_owned(), Tone::Good)
                } else {
                    (format!("{empire} has won by land."), Tone::Bad)
                }
            }
            // One that stopped and began again between two looks is new.
            (_, Some(_)) if !seen.won && was.ends != seen.ends => {
                if mine {
                    let text = "You are winning by land! Hold it until the time runs out.";
                    (text.to_owned(), Tone::Good)
                } else if playing {
                    let text = format!(
                        "{empire} is winning by land! Take a city or settle more to stop it."
                    );
                    (text, Tone::Bad)
                } else {
                    (format!("{empire} is winning by land!"), Tone::Plain)
                }
            }
            (Some(_), None) => {
                if mine {
                    let text = "You no longer hold enough land. Your countdown has stopped.";
                    (text.to_owned(), Tone::Bad)
                } else {
                    let text =
                        format!("{empire} no longer holds enough land. Its countdown has stopped.");
                    (text, Tone::Good)
                }
            }
            _ => continue,
        });
    }
    news
}

/// What [`news`] sounds like: a countdown of the player's own begun, a
/// rival's, or one stopped. One that runs out ends the match, which has a
/// sound of its own.
pub(super) fn heard(before: &Countdowns, now: &Countdowns, me: PlayerId) -> Option<Cue> {
    let mut heard = None;
    for (player, seen) in now {
        let Some(was) = before.get(player).filter(|_| !seen.won) else {
            continue;
        };
        match (was.ends, seen.ends) {
            (_, Some(_)) if was.ends != seen.ends => {
                return Some(if *player == me {
                    Cue::Race
                } else {
                    Cue::RaceRival
                });
            }
            (Some(_), None) => heard = Some(Cue::RaceOver),
            _ => {}
        }
    }
    heard
}

/// Why the match ended, on the end-of-match screen, if it was won by land.
pub(super) fn won_by_land(
    players: &[PlayerSnapshot],
    me: PlayerId,
    name: impl Fn(PlayerId) -> String,
) -> Option<String> {
    let winner = players
        .iter()
        .find(|p| p.status == PlayerStatus::Won && p.wins_at.is_some())?;
    let held = format!(
        "held {}% of the settled land for {} minutes",
        TERRITORY_WIN_PERMILLE / 10,
        TERRITORY_HOLD_SECONDS / 60
    );
    Some(if winner.id == me {
        format!("You {held}.")
    } else {
        let empire = super::battle::capitalised(&name(winner.id));
        format!("{empire} {held} and has won the match.")
    })
}

/// The key the plaque's depth is kept under, for what is drawn below it.
const DEPTH: &str = "land_countdown_depth";

/// How much of the top middle of the screen the countdown takes, in points:
/// nothing while there is none.
pub(super) fn depth(ctx: &egui::Context) -> f32 {
    ctx.data(|data| data.get_temp(egui::Id::new(DEPTH)))
        .unwrap_or(0.0)
}

/// The countdown, over the map for everyone while one runs.
pub(super) fn ui_land_countdown(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    roster: Res<MatchRoster>,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let territory = session
        .info
        .as_ref()
        .is_some_and(|info| info.victory() == VictoryCondition::Territory);
    // The final launch cancels every race, including campaign objectives.
    let active = session.current.as_ref().filter(|s| s.launches_left() != 0);
    let running = active.filter(|_| territory).and_then(|snapshot| {
        snapshot.players.iter().find_map(|player| {
            let claim = Claim::of(player, snapshot, session.tick_rate);
            Some((player.id, claim, claim.left?))
        })
    });
    // Campaign objectives share the countdown's reserved space. Notices
    // and the placement prompt both use its measured lower edge.
    let mission = active.and_then(|_| session.runtime.as_ref()?.encounter());
    let depth = if let Some(battle) = mission {
        crate::conquest::mission(
            ctx,
            battle,
            session.tick(),
            session.tick_rate,
            super::top_bar::under_bar(ctx),
        ) + GAP
    } else {
        running.map_or(0.0, |(player, claim, left)| {
            let who = if player == selection.active_player {
                "You win in".to_owned()
            } else {
                let empire = super::battle::capitalised(&roster.empire_name(player));
                format!("{empire} wins in")
            };
            let mine = player == selection.active_player;
            show(ctx, player, &who, mine, claim, left) + GAP
        })
    };
    let mut lines = Vec::new();
    if let (Some(info), Some(world)) = (&session.info, &session.current) {
        let rate = u64::from(session.tick_rate.max(1));
        let peace = session.peace_ticks_left();
        if peace > 0 {
            lines.push(format!("Peace · {}", clock(peace.div_ceil(rate))));
        }
        if info.victory() == VictoryCondition::Classic {
            for player in world
                .players
                .iter()
                .filter(|p| p.status == PlayerStatus::Playing)
            {
                for (race, hold, earliest) in [
                    ("Land", player.classic.land, player.wins_at),
                    ("Wonders", player.classic.wonders, None),
                ] {
                    if let Some(end) = hold.ends() {
                        let who = if player.id == selection.active_player {
                            "You".to_owned()
                        } else {
                            super::battle::capitalised(&roster.empire_name(player.id))
                        };
                        let mut left = clock(end.saturating_sub(world.tick).div_ceil(rate));
                        if let Some(win) = earliest.filter(|&win| win > end) {
                            if world.tick >= end {
                                left = "Held".into();
                            }
                            left.push_str(&format!(" · Win at {}", clock(win.div_ceil(rate))));
                        }
                        lines.push(format!("{race} · {who} · {left}"));
                    }
                }
            }
        }
    }
    let depth = if lines.is_empty() {
        depth
    } else {
        depth + public_clocks(ctx, &lines, depth) + GAP
    };
    ctx.data_mut(|data| data.insert_temp(egui::Id::new(DEPTH), depth));
}

/// One compact line per active race, even if different empires lead.
fn public_clocks(ctx: &egui::Context, lines: &[String], offset: f32) -> f32 {
    let screen = ctx.viewport_rect();
    let top = screen.top() + super::top_bar::under_bar(ctx) + offset;
    theme::map_label("match_clocks")
        .anchor(Align2::CENTER_TOP, vec2(0., top))
        .constrain(false)
        .show(ctx, |ui| {
            let width = (screen.width() - 24.).clamp(120., 360.);
            let (rect, _) = ui.allocate_exact_size(
                vec2(width, 8. + 23. * lines.len() as f32),
                egui::Sense::hover(),
            );
            ui.painter().rect(
                rect,
                6.,
                palette::HUD,
                Stroke::new(1., palette::GOLD),
                StrokeKind::Inside,
            );
            for (i, text) in lines.iter().enumerate() {
                let line = theme::display_galley_within(
                    ui,
                    text,
                    15.,
                    0.4,
                    palette::GOLD_BRIGHT,
                    width - 18.,
                );
                let center = pos2(rect.center().x, rect.top() + 15.5 + 23. * i as f32);
                ui.painter()
                    .galley(center - line.size() * 0.5, line, palette::GOLD_BRIGHT);
            }
        })
        .response
        .rect
        .height()
}

/// In the empires panel, show what is banked even after losing the lead.
pub(super) fn progress(hold: shared::HoldClock, tick: u64, rate: u32) -> String {
    let Some(left) = hold.ticks_left(tick) else {
        return "Not started".into();
    };
    let left = clock(left.div_ceil(u64::from(rate.max(1))));
    if hold.ends().is_some() {
        format!("{left} to hold")
    } else {
        format!("Paused · {left} left")
    }
}

/// Draw the plaque and give its height.
fn show(
    ctx: &egui::Context,
    player: PlayerId,
    who: &str,
    mine: bool,
    claim: Claim,
    left: u64,
) -> f32 {
    let accent = match (mine, left <= LAST_CALL) {
        (true, _) => palette::BONUS,
        (false, false) => palette::GOLD_BRIGHT,
        (false, true) => palette::DANGER,
    };
    let screen = ctx.viewport_rect();
    let top = screen.top() + super::top_bar::under_bar(ctx);
    theme::map_label("land_countdown")
        .anchor(Align2::CENTER_TOP, vec2(0.0, top))
        .constrain(false)
        .show(ctx, |ui| {
            let most = (screen.width() - 24.0).max(120.0);
            // Shrink a long name before it reaches the edges.
            let time = ui.painter().layout_no_wrap(
                clock(left),
                FontId::monospace(23.0),
                super::top_bar::IVORY,
            );
            let title = theme::display_galley_within(
                ui,
                who,
                16.0,
                0.8,
                accent,
                (most - time.size().x - 62.0).max(40.0),
            );
            let detail = ui.painter().layout_no_wrap(
                format!(
                    "{}% of the settled land · Under {}% stops it",
                    claim.share / 10,
                    TERRITORY_WIN_PERMILLE / 10
                ),
                FontId::proportional(13.0),
                super::top_bar::MUTED,
            );
            let line = title.size().x + 12.0 + time.size().x;
            let width = (line.max(detail.size().x) + 50.0).max(WIDTH).min(most);
            let (rect, _) = ui.allocate_exact_size(vec2(width, 60.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect(
                rect,
                8.0,
                palette::HUD,
                Stroke::new(1.25_f32, accent),
                StrokeKind::Inside,
            );
            for x in [rect.left() + 14.0, rect.right() - 14.0] {
                let at = pos2(x, rect.center().y - 3.0);
                theme::paint_diamond(p, at, 6.0, palette::INK_DEEP);
                theme::paint_diamond(p, at, 4.5, theme::team_color(Some(player)));
            }
            let start = rect.center().x - line * 0.5;
            let row = rect.top() + 20.0;
            p.galley(pos2(start, row - title.size().y * 0.5), title, accent);
            p.galley(
                pos2(start + line - time.size().x, row - time.size().y * 0.5),
                time,
                super::top_bar::IVORY,
            );
            p.galley(
                pos2(rect.center().x - detail.size().x * 0.5, rect.top() + 34.0),
                detail,
                super::top_bar::MUTED,
            );
            bar(p, rect, left as f32 / TERRITORY_HOLD_SECONDS as f32, accent);
        })
        .response
        .rect
        .height()
}

/// What is left of the time, along the plaque's lower edge.
fn bar(painter: &egui::Painter, plaque: Rect, left: f32, color: Color32) {
    let track = Rect::from_min_max(
        pos2(plaque.left() + 12.0, plaque.bottom() - 7.0),
        pos2(plaque.right() - 12.0, plaque.bottom() - 4.0),
    );
    painter.rect_filled(track, 1.5, palette::INK_DEEP);
    let mut rest = track;
    rest.set_width(track.width() * left.clamp(0.0, 1.0));
    painter.rect_filled(rest, 1.5, color);
}

#[cfg(test)]
mod tests {
    use super::super::battle::tests::world;
    use super::*;
    use PlayerStatus::{Defeated, Playing, Won};

    const ME: PlayerId = PlayerId(1);
    const RIVAL: PlayerId = PlayerId(2);

    fn name(player: PlayerId) -> String {
        match player {
            RIVAL => "the Roman Empire".to_owned(),
            _ => format!("Player {}", player.0),
        }
    }

    /// One look at a match: each player's status, share and countdown.
    fn look(players: &[(PlayerId, PlayerStatus, u32, Option<u64>)]) -> Countdowns {
        let mut snapshot = world(100, &players.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>());
        for (player, (.., share, ends)) in snapshot.players.iter_mut().zip(players) {
            (player.settled_share, player.wins_at) = (*share, *ends);
        }
        countdowns(&snapshot)
    }

    #[test]
    fn everyone_hears_a_countdown_start_stop_and_run_out() {
        let quiet = look(&[(ME, Playing, 380, None), (RIVAL, Playing, 590, None)]);
        let running = look(&[(ME, Playing, 360, None), (RIVAL, Playing, 627, Some(3_700))]);
        let tell = |before: &Countdowns, now: &Countdowns, me| news(before, now, me, name);

        // From both sides, once.
        assert_eq!(
            tell(&quiet, &running, ME),
            [(
                "The Roman Empire is winning by land! Take a city or settle more to stop it."
                    .to_owned(),
                Tone::Bad
            )]
        );
        assert_eq!(
            tell(&quiet, &running, RIVAL),
            [(
                "You are winning by land! Hold it until the time runs out.".to_owned(),
                Tone::Good
            )]
        );
        assert!(tell(&running, &running, ME).is_empty());
        assert_eq!(heard(&quiet, &running, ME), Some(Cue::RaceRival));
        assert_eq!(heard(&quiet, &running, RIVAL), Some(Cue::Race));
        assert_eq!(heard(&running, &running, ME), None);
        assert_eq!(heard(&running, &quiet, ME), Some(Cue::RaceOver));
        assert_eq!(heard(&Countdowns::new(), &running, ME), None);
        // Someone who is out can't do anything about it.
        let out = look(&[(ME, Defeated, 0, None), (RIVAL, Playing, 627, Some(3_700))]);
        assert_eq!(
            tell(&quiet, &out, ME),
            [(
                "The Roman Empire is winning by land!".to_owned(),
                Tone::Plain
            )]
        );

        // Stopped.
        let [(text, tone)] = &tell(&running, &quiet, ME)[..] else {
            panic!("one notice")
        };
        assert!(text.starts_with("The Roman Empire no longer holds"));
        assert_eq!(*tone, Tone::Good);
        assert_eq!(tell(&running, &quiet, RIVAL)[0].1, Tone::Bad);
        // Stopped and started again before anyone looked: a new one.
        let again = look(&[(ME, Playing, 360, None), (RIVAL, Playing, 627, Some(3_900))]);
        assert_eq!(tell(&running, &again, ME).len(), 1);

        // Run out.
        let over = look(&[(ME, Defeated, 0, None), (RIVAL, Won, 627, Some(3_700))]);
        assert_eq!(
            tell(&running, &over, ME),
            [("The Roman Empire has won by land.".to_owned(), Tone::Bad)]
        );
        assert_eq!(tell(&running, &over, RIVAL)[0].0, "You have won by land!");
        assert_eq!(heard(&running, &over, RIVAL), None);
        assert!(tell(&over, &over, ME).is_empty());
        // Nothing to tell of a match joined part-way.
        assert!(tell(&Countdowns::new(), &running, ME).is_empty());
    }

    #[test]
    fn close_needs_nearly_the_land_and_nearly_the_cities() {
        let claim = |share, cities| Claim {
            share,
            cities,
            left: None,
        };
        // As two empires start.
        assert!(!claim(500, 1).close());
        assert!(claim(500, TERRITORY_CITIES - 1).close());
        assert!(claim(TERRITORY_WIN_PERMILLE, TERRITORY_CITIES - 1).close());
        assert!(!claim(TERRITORY_WIN_PERMILLE - CLOSE - 1, TERRITORY_CITIES).close());
        let left = Some(12);
        assert!(Claim {
            left,
            ..claim(610, 4)
        }
        .close());
    }

    #[test]
    fn the_time_left_counts_whole_seconds_down_to_the_win() {
        let mut snapshot = world(40, &[(ME, Playing)]);
        snapshot.players[0].wins_at = Some(40 + 20 * 161);
        let left = |snapshot: &WorldSnapshot| Claim::of(&snapshot.players[0], snapshot, 20).left;
        assert_eq!(left(&snapshot).map(clock).as_deref(), Some("2:41"));
        snapshot.tick += 1;
        assert_eq!(left(&snapshot), Some(161));
        snapshot.tick += 19;
        assert_eq!(left(&snapshot).map(clock).as_deref(), Some("2:40"));
        // Won, it is over.
        snapshot.players[0].status = Won;
        assert_eq!(left(&snapshot), None);
    }

    #[test]
    fn classic_progress_counts_pauses_and_resumes() {
        use shared::HoldClock::*;
        assert_eq!(progress(Idle, 0, 20), "Not started");
        assert_eq!(progress(Running(3820), 220, 20), "3:00 to hold");
        assert_eq!(progress(Paused(1201), 5000, 20), "Paused · 1:01 left");
        assert_eq!(progress(Running(6201), 5001, 20), "1:00 to hold");
    }

    #[test]
    fn the_plaque_fits_and_pushes_the_notices_down() {
        let claim = Claim {
            share: 634,
            cities: 5,
            left: Some(161),
        };
        for width in [420.0, 1280.0] {
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 600.0));
            let mut height = 0.0;
            for _ in 0..2 {
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(screen),
                    ..default()
                });
                let who = "The Japanese Shogunate wins in";
                height = show(&ctx, RIVAL, who, false, claim, 161);
                ctx.data_mut(|data| data.insert_temp(egui::Id::new(DEPTH), height + GAP));
                ctx.end_pass().drop_without_applying_deltas();
            }
            let plaque = ctx.memory(|m| m.area_rect(egui::Id::new("land_countdown")).unwrap());
            assert!(screen.contains_rect(plaque), "{plaque:?} in {width}");
            assert_eq!(plaque.height(), height);
            assert!(super::super::top_bar::below_center(&ctx) > plaque.bottom());
            assert!(!crate::ui::pointer_over_ui(&ctx));
        }
    }
}
