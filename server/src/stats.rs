//! The stats page: what the usage reports kept add up to.
//!
//! [`Stats::of`] is a pure function of the reports of a stretch of days,
//! and [`page`] writes it out as one HTML page of figures and tables, with
//! nothing fetched from anywhere else. Days are UTC days.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use protocol::telemetry::Event;

use crate::events::Kept;

/// Seconds in a day.
pub const DAY: i64 = 86_400;

/// The stretches the page offers, in days.
pub const STRETCHES: [u32; 5] = [1, 7, 30, 90, 365];
pub const DEFAULT_STRETCH: u32 = 30;

/// A match is "played a while" from this many seconds, and "played long"
/// from this many: the steps of the funnel between starting one and
/// finishing one.
const A_WHILE: u32 = 5 * 60;
const LONG: u32 = 20 * 60;

/// Frames a second under which a match is hard to play.
const SLOW_FPS: u16 = 30;

/// Matches of one kind, by how they went.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Tally {
    pub started: usize,
    pub won: usize,
    pub lost: usize,
    pub left: usize,
    /// Minutes played, of each match some were reported for.
    pub minutes: Vec<f32>,
}

impl Tally {
    /// Matches with no end reported: the game was closed on them, or they
    /// are still being played.
    pub fn open(&self) -> usize {
        self.started
            .saturating_sub(self.won + self.lost + self.left)
    }

    /// Wins among the matches played to an end, in percent.
    pub fn win_rate(&self) -> Option<u32> {
        percent(self.won, self.won + self.lost)
    }

    pub fn median_minutes(&self) -> Option<f32> {
        median(&self.minutes)
    }

    fn add(&mut self, game: &Match) {
        self.started += 1;
        match game.result.as_deref() {
            Some("won") => self.won += 1,
            Some("lost") => self.lost += 1,
            Some(_) => self.left += 1,
            None => {}
        }
        if game.played > 0 {
            self.minutes.push(game.played as f32 / 60.0);
        }
    }
}

/// One day's activity.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// Days since 1970.
    pub day: i64,
    pub players: usize,
    pub new_players: usize,
    pub sessions: usize,
    pub matches: usize,
}

/// Where the game is played: a platform, and for the web a browser.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub label: String,
    pub players: usize,
    pub sessions: usize,
    /// Of the frame rates matches reported there.
    pub median_fps: Option<u16>,
    /// The share of them under [`SLOW_FPS`], in percent.
    pub slow: Option<u32>,
}

/// What the reports of a stretch of days add up to.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Stats {
    pub days: u32,
    pub now: i64,
    /// Copies of the game heard from: a browser, or an installed game.
    pub players: usize,
    /// Those never heard from before the stretch.
    pub new_players: usize,
    pub sessions: usize,
    pub matches: Tally,
    pub hours_played: f64,
    /// Newest first, every day of the stretch.
    pub by_day: Vec<Day>,
    /// How far players got, each step counting players.
    pub funnel: Vec<(&'static str, usize)>,
    /// Of the new players old enough to tell: how many were heard from a
    /// day or more after their first report, and a week or more after
    /// (those who were, those who could have been).
    pub back_after_a_day: (usize, usize),
    pub back_after_a_week: (usize, usize),
    pub places: Vec<Place>,
    pub versions: Vec<(String, usize)>,
    pub modes: Vec<(String, Tally)>,
    /// The tables below leave the tutorial out: it is always the same match.
    pub maps: Vec<(String, Tally)>,
    pub difficulties: Vec<(String, Tally)>,
    pub opponents: Vec<(String, Tally)>,
    pub victories: Vec<(String, Tally)>,
    pub empires: Vec<(String, Tally)>,
    /// The age matches got to: each age, and the matches that ended there
    /// (or were there when last heard from).
    pub ages: Vec<(u8, usize)>,
    /// Players who began the tutorial, and those who got past each step.
    pub tutorial_started: usize,
    pub tutorial_steps: Vec<usize>,
}

/// A match, put together from its reports.
#[derive(Debug, Default)]
struct Match {
    mode: String,
    map: String,
    difficulty: String,
    opponents: u8,
    victory: String,
    empire: String,
    result: Option<String>,
    played: u32,
    age: u8,
}

/// What is known of one player in the stretch.
#[derive(Debug, Default)]
struct Player {
    days: BTreeSet<i64>,
    last: i64,
    started: bool,
    longest: u32,
    finished: bool,
    tutorial: bool,
    steps: u8,
}

#[derive(Default)]
struct PlaceSoFar<'a> {
    players: HashSet<&'a str>,
    sessions: HashSet<(&'a str, &'a str)>,
    fps: Vec<u16>,
}

impl Stats {
    /// Add up `reports`, those of the `days` days up to `now` in time
    /// order. `first_seen` says when each of their players was first heard
    /// from, which may be before them.
    pub fn of(reports: &[Kept], first_seen: &HashMap<String, i64>, now: i64, days: u32) -> Stats {
        let since = since(now, days);
        let today = now.div_euclid(DAY);
        let first_day = since.div_euclid(DAY);

        let mut players: HashMap<&str, Player> = HashMap::new();
        let mut sessions: HashSet<(&str, &str)> = HashSet::new();
        let mut matches: BTreeMap<(&str, &str, u32), Match> = BTreeMap::new();
        let mut day_players: BTreeMap<i64, HashSet<&str>> = BTreeMap::new();
        let mut day_sessions: BTreeMap<i64, HashSet<(&str, &str)>> = BTreeMap::new();
        let mut day_matches: BTreeMap<i64, usize> = BTreeMap::new();
        let mut places: BTreeMap<String, PlaceSoFar> = BTreeMap::new();
        let mut versions: BTreeMap<&str, HashSet<&str>> = BTreeMap::new();
        let mut tutorial_of = 0u8;

        for report in reports.iter().filter(|report| report.at >= since) {
            let install = report.install.as_str();
            let session = (install, report.session.as_str());
            let day = report.at.div_euclid(DAY);
            let player = players.entry(install).or_default();
            player.days.insert(day);
            player.last = player.last.max(report.at);
            sessions.insert(session);
            day_players.entry(day).or_default().insert(install);
            day_sessions.entry(day).or_default().insert(session);
            versions.entry(&report.version).or_default().insert(install);
            let place = places
                .entry(place_label(&report.platform, &report.agent))
                .or_default();
            place.players.insert(install);
            place.sessions.insert(session);

            match &report.event {
                Event::Launch => {}
                Event::MatchStart {
                    number,
                    mode,
                    map,
                    opponents,
                    difficulty,
                    victory,
                    empire,
                    ..
                } => {
                    player.started = true;
                    player.tutorial |= mode == "tutorial";
                    *day_matches.entry(day).or_default() += 1;
                    matches.insert(
                        (install, session.1, *number),
                        Match {
                            mode: mode.clone(),
                            map: map.clone(),
                            difficulty: difficulty.clone(),
                            opponents: *opponents,
                            victory: victory.clone(),
                            empire: empire.clone(),
                            ..Match::default()
                        },
                    );
                }
                Event::MatchProgress {
                    number,
                    played,
                    age,
                    fps,
                    ..
                } => {
                    player.longest = player.longest.max(*played);
                    if *fps > 0 {
                        place.fps.push(*fps);
                    }
                    if let Some(game) = matches.get_mut(&(install, session.1, *number)) {
                        game.played = game.played.max(*played);
                        game.age = game.age.max(*age);
                    }
                }
                Event::MatchEnd {
                    number,
                    result,
                    played,
                    age,
                    fps,
                    ..
                } => {
                    player.longest = player.longest.max(*played);
                    player.finished |= result == "won" || result == "lost";
                    if *fps > 0 {
                        place.fps.push(*fps);
                    }
                    if let Some(game) = matches.get_mut(&(install, session.1, *number)) {
                        game.result = Some(result.clone());
                        game.played = game.played.max(*played);
                        game.age = game.age.max(*age);
                    }
                }
                Event::TutorialStep { step, of } => {
                    player.tutorial = true;
                    player.steps = player.steps.max(*step);
                    tutorial_of = tutorial_of.max(*of);
                }
            }
        }

        // Who is new, and who of them came back.
        let first = |install: &str| first_seen.get(install).copied().unwrap_or(since);
        let new: Vec<(&str, &Player)> = players
            .iter()
            .filter(|(install, _)| first(install) >= since)
            .map(|(install, player)| (*install, player))
            .collect();
        let back_after = |wait: i64| {
            let could: Vec<_> = new
                .iter()
                .filter(|(install, _)| first(install) <= now - wait)
                .collect();
            let did = could
                .iter()
                .filter(|(install, player)| player.last >= first(install) + wait)
                .count();
            (did, could.len())
        };
        let mut new_on: BTreeMap<i64, usize> = BTreeMap::new();
        for (install, _) in &new {
            *new_on.entry(first(install).div_euclid(DAY)).or_default() += 1;
        }

        let by_day = (first_day..=today)
            .rev()
            .map(|day| Day {
                day,
                players: day_players.get(&day).map_or(0, HashSet::len),
                new_players: new_on.get(&day).copied().unwrap_or(0),
                sessions: day_sessions.get(&day).map_or(0, HashSet::len),
                matches: day_matches.get(&day).copied().unwrap_or(0),
            })
            .collect();

        let count = |which: fn(&Player) -> bool| players.values().filter(|p| which(p)).count();
        let funnel = vec![
            ("Opened the game", players.len()),
            ("Started a match", count(|p| p.started)),
            (
                "Played five minutes of one",
                count(|p| p.longest >= A_WHILE),
            ),
            ("Played twenty minutes of one", count(|p| p.longest >= LONG)),
            ("Played one to its end", count(|p| p.finished)),
            ("Came back on another day", count(|p| p.days.len() > 1)),
        ];

        let mut all = Tally::default();
        let mut seconds = 0u64;
        let mut ages: BTreeMap<u8, usize> = BTreeMap::new();
        let mut by: [BTreeMap<String, Tally>; 6] = Default::default();
        for game in matches.values() {
            all.add(game);
            seconds += u64::from(game.played);
            by[0].entry(game.mode.clone()).or_default().add(game);
            if game.mode == "tutorial" {
                continue;
            }
            by[1].entry(game.map.clone()).or_default().add(game);
            by[2].entry(game.difficulty.clone()).or_default().add(game);
            by[3]
                .entry(format!("{}", game.opponents))
                .or_default()
                .add(game);
            by[4].entry(game.victory.clone()).or_default().add(game);
            let empire = if game.empire.is_empty() {
                "(none)"
            } else {
                &game.empire
            };
            by[5].entry(empire.to_owned()).or_default().add(game);
            if game.age > 0 {
                *ages.entry(game.age).or_default() += 1;
            }
        }
        let [modes, maps, difficulties, mut opponents, victories, empires] =
            by.map(most_started_first);
        // How many opponents is a number: in its own order.
        opponents.sort_by_key(|(count, _)| count.parse::<u32>().unwrap_or(u32::MAX));

        let mut places: Vec<Place> = places
            .into_iter()
            .map(|(label, mut place)| {
                place.fps.sort_unstable();
                let slow = place.fps.iter().filter(|fps| **fps < SLOW_FPS).count();
                Place {
                    label,
                    players: place.players.len(),
                    sessions: place.sessions.len(),
                    median_fps: place.fps.get(place.fps.len() / 2).copied(),
                    slow: percent(slow, place.fps.len()),
                }
            })
            .collect();
        places.sort_by(|a, b| b.players.cmp(&a.players).then(a.label.cmp(&b.label)));

        let mut versions: Vec<(String, usize)> = versions
            .into_iter()
            .map(|(version, players)| (version.to_owned(), players.len()))
            .collect();
        versions.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.cmp(&a.0)));

        let tutorial_steps = (1..=tutorial_of)
            .map(|step| players.values().filter(|p| p.steps >= step).count())
            .collect();

        Stats {
            days,
            now,
            players: players.len(),
            new_players: new.len(),
            sessions: sessions.len(),
            matches: all,
            hours_played: seconds as f64 / 3600.0,
            by_day,
            funnel,
            back_after_a_day: back_after(DAY),
            back_after_a_week: back_after(7 * DAY),
            places,
            versions,
            modes,
            maps,
            difficulties,
            opponents,
            victories,
            empires,
            ages: ages.into_iter().collect(),
            tutorial_started: count(|p| p.tutorial),
            tutorial_steps,
        }
    }
}

/// The start of a stretch of `days` days ending at `now`: the start of the
/// UTC day `days - 1` days before today, so a stretch is whole days.
pub fn since(now: i64, days: u32) -> i64 {
    (now.div_euclid(DAY) - i64::from(days.max(1)) + 1) * DAY
}

fn most_started_first(tallies: BTreeMap<String, Tally>) -> Vec<(String, Tally)> {
    let mut rows: Vec<(String, Tally)> = tallies.into_iter().collect();
    rows.sort_by(|a, b| b.1.started.cmp(&a.1.started).then(a.0.cmp(&b.0)));
    rows
}

fn place_label(platform: &str, agent: &str) -> String {
    match agent.split_once('/') {
        Some((browser, system)) if platform == "web" => format!("web: {browser} on {system}"),
        _ => platform.to_owned(),
    }
}

fn percent(part: usize, whole: usize) -> Option<u32> {
    (whole > 0).then(|| ((part as f64 / whole as f64) * 100.0).round() as u32)
}

fn median(values: &[f32]) -> Option<f32> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.get(sorted.len() / 2).copied()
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
        date(at.div_euclid(DAY)),
        second / 3600,
        second / 60 % 60,
        second % 60
    )
}

/// `number` with its thousands apart: `12,345`.
fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `text` safe to put in a page.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// One hue for every bar, a lighter step of it for the track behind, and
/// inks that are text colours, not the bar's: in a light and a dark form.
const STYLE: &str = "
:root {
  color-scheme: light dark;
  --page: #f9f9f9; --surface: #ffffff; --ink: #191919; --ink-2: #666666;
  --line: #e7e7e7; --bar: #257de0; --track: #cce3fd;
}
@media (prefers-color-scheme: dark) {
  :root {
    --page: #0b0b0b; --surface: #191919; --ink: #efefef; --ink-2: #9c9c9c;
    --line: #303030; --bar: #338ced; --track: #0e3d7e;
  }
}
* { box-sizing: border-box; }
body {
  margin: 0; padding: 24px 16px 48px; background: var(--page); color: var(--ink);
  font: 15px/1.45 system-ui, -apple-system, 'Segoe UI', sans-serif;
}
main { max-width: 980px; margin: 0 auto; }
h1 { font-size: 22px; margin: 0 0 4px; }
h2 { font-size: 16px; margin: 0 0 2px; }
p { margin: 0 0 12px; color: var(--ink-2); }
a { color: inherit; }
nav { display: flex; flex-wrap: wrap; gap: 6px; margin: 14px 0 18px; }
nav a {
  padding: 4px 12px; border: 1px solid var(--line); border-radius: 999px;
  background: var(--surface); text-decoration: none;
}
nav a[aria-current] { border-color: var(--ink); font-weight: 600; }
nav a.export { margin-left: auto; }
.tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 10px; }
.tile, section {
  background: var(--surface); border: 1px solid var(--line); border-radius: 10px;
}
.tile { padding: 12px 14px; }
.tile .label { color: var(--ink-2); font-size: 13px; }
.tile .value { font-size: 26px; font-weight: 600; line-height: 1.2; }
.tile .note { color: var(--ink-2); font-size: 12px; }
section { margin-top: 14px; padding: 14px 16px; overflow-x: auto; }
table { border-collapse: collapse; width: 100%; font-variant-numeric: tabular-nums; }
th, td { padding: 5px 10px 5px 0; text-align: right; white-space: nowrap; }
th:first-child, td:first-child { text-align: left; width: 24%; }
th { color: var(--ink-2); font-weight: 500; font-size: 13px; border-bottom: 1px solid var(--line); }
td { border-bottom: 1px solid var(--line); }
tr:last-child td { border-bottom: 0; }
td.meter { width: 30%; min-width: 90px; padding-right: 14px; }
.track { display: block; height: 8px; border-radius: 4px; background: var(--track); }
.fill { display: block; height: 8px; border-radius: 4px; background: var(--bar); }
.none { color: var(--ink-2); }
";

/// A thin bar, `part` of `whole` long, which says so when pointed at.
fn meter(part: usize, whole: usize, what: &str) -> String {
    let width = if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64 * 100.0).clamp(0.0, 100.0)
    };
    // A sliver for the smallest that isn't nothing, so it can be seen.
    let width = if part > 0 { width.max(1.5) } else { 0.0 };
    format!(
        "<td class=\"meter\" title=\"{} {}\"><span class=\"track\">\
         <span class=\"fill\" style=\"width:{width:.1}%\"></span></span></td>",
        grouped(part),
        escaped(what)
    )
}

fn or_dash(value: Option<String>) -> String {
    value.unwrap_or_else(|| "<span class=\"none\">–</span>".to_owned())
}

fn tile(out: &mut String, label: &str, value: String, note: &str) {
    let _ = write!(
        out,
        "<div class=\"tile\"><div class=\"label\">{}</div><div class=\"value\">{}</div>\
         <div class=\"note\">{}</div></div>",
        escaped(label),
        value,
        escaped(note)
    );
}

fn section(out: &mut String, title: &str, about: &str, body: String) {
    let _ = write!(
        out,
        "<section><h2>{}</h2><p>{}</p>{body}</section>",
        escaped(title),
        escaped(about)
    );
}

/// A table of matches by `what` (a map, a difficulty), most played first.
fn tally_table(what: &str, rows: &[(String, Tally)]) -> String {
    if rows.is_empty() {
        return "<p class=\"none\">No matches yet.</p>".to_owned();
    }
    let most = rows
        .iter()
        .map(|(_, tally)| tally.started)
        .max()
        .unwrap_or(0);
    let mut out = format!(
        "<table><tr><th>{}</th><th></th><th>Started</th><th>Won</th><th>Lost</th>\
         <th>Left</th><th>No end</th><th>Won of ended</th><th>Median minutes</th></tr>",
        escaped(what)
    );
    for (label, tally) in rows {
        let _ = write!(
            out,
            "<tr><td>{}</td>{}<td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>\
             <td>{}</td><td>{}</td></tr>",
            escaped(label),
            meter(tally.started, most, "started"),
            grouped(tally.started),
            grouped(tally.won),
            grouped(tally.lost),
            grouped(tally.left),
            grouped(tally.open()),
            or_dash(tally.win_rate().map(|rate| format!("{rate}%"))),
            or_dash(
                tally
                    .median_minutes()
                    .map(|minutes| format!("{minutes:.0}"))
            ),
        );
    }
    out.push_str("</table>");
    out
}

/// A table of `rows` (a name and a count each), with a bar against `whole`
/// and the share of it.
fn share_table(headings: [&str; 2], rows: &[(String, usize)], whole: usize) -> String {
    if rows.is_empty() || whole == 0 {
        return "<p class=\"none\">Nothing yet.</p>".to_owned();
    }
    let mut out = format!(
        "<table><tr><th>{}</th><th></th><th>{}</th><th>Share</th></tr>",
        escaped(headings[0]),
        escaped(headings[1])
    );
    for (label, count) in rows {
        let _ = write!(
            out,
            "<tr><td>{}</td>{}<td>{}</td><td>{}</td></tr>",
            escaped(label),
            meter(*count, whole, headings[1]),
            grouped(*count),
            or_dash(percent(*count, whole).map(|share| format!("{share}%"))),
        );
    }
    out.push_str("</table>");
    out
}

/// The page for `stats`. `kept` is how many reports the store holds, and
/// `keep_days` for how long it holds them (0: for good). `accounts` are the
/// account tables' counts, where they could be read.
pub fn page(
    stats: &Stats,
    kept: u64,
    keep_days: u32,
    accounts: Option<&crate::signin::Counts>,
) -> String {
    let mut out = String::from(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\"><title>Rise RTS: who is playing</title><style>",
    );
    out.push_str(STYLE);
    out.push_str("</style></head><body><main>");
    let stretch = |days: u32| match days {
        1 => "Today".to_owned(),
        days => format!("{days} days"),
    };
    let _ = write!(
        out,
        "<h1>Who is playing</h1><p>{} up to {} UTC. A player is one copy of the game: \
         a browser, or an installed game. Nobody is named.</p><nav>",
        escaped(&stretch(stats.days)),
        escaped(&timestamp(stats.now).replace('T', " ").replace('Z', "")),
    );
    for days in STRETCHES {
        let current = if days == stats.days {
            " aria-current=\"page\""
        } else {
            ""
        };
        let _ = write!(
            out,
            "<a href=\"?days={days}\"{current}>{}</a>",
            escaped(&stretch(days))
        );
    }
    let _ = write!(
        out,
        "<a class=\"export\" href=\"stats/events.csv?days={}\">Download the reports (CSV)</a></nav>",
        stats.days
    );

    // The headline figures.
    out.push_str("<div class=\"tiles\">");
    tile(
        &mut out,
        "Players",
        grouped(stats.players),
        &format!("{} new", grouped(stats.new_players)),
    );
    tile(
        &mut out,
        "Times the game was opened",
        grouped(stats.sessions),
        "",
    );
    tile(
        &mut out,
        "Matches started",
        grouped(stats.matches.started),
        &format!(
            "{} played to an end",
            grouped(stats.matches.won + stats.matches.lost)
        ),
    );
    tile(
        &mut out,
        "Hours played",
        if stats.hours_played < 10.0 {
            format!("{:.1}", stats.hours_played)
        } else {
            grouped(stats.hours_played.round() as usize)
        },
        "in matches, pauses left out",
    );
    let (back, could) = stats.back_after_a_day;
    tile(
        &mut out,
        "New players who came back",
        or_dash(percent(back, could).map(|share| format!("{share}%"))),
        &format!(
            "{} of {} first seen a day or more ago",
            grouped(back),
            grouped(could)
        ),
    );
    out.push_str("</div>");

    // How far players get.
    let funnel: Vec<(String, usize)> = stats
        .funnel
        .iter()
        .map(|(step, count)| ((*step).to_owned(), *count))
        .collect();
    let (week_back, week_could) = stats.back_after_a_week;
    section(
        &mut out,
        "How far players get",
        &format!(
            "Of the players in this stretch, how many did each thing. Of {} new players \
             first seen a week or more ago, {} were back a week or more later.",
            grouped(week_could),
            grouped(week_back)
        ),
        share_table(["Step", "Players"], &funnel, stats.players),
    );

    // Day by day.
    let most = stats
        .by_day
        .iter()
        .map(|day| day.players)
        .max()
        .unwrap_or(0);
    let mut days = String::from(
        "<table><tr><th>Day</th><th></th><th>Players</th><th>New</th>\
         <th>Times opened</th><th>Matches started</th></tr>",
    );
    for day in &stats.by_day {
        let _ = write!(
            days,
            "<tr><td>{}</td>{}<td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            date(day.day),
            meter(day.players, most, "players"),
            grouped(day.players),
            grouped(day.new_players),
            grouped(day.sessions),
            grouped(day.matches),
        );
    }
    days.push_str("</table>");
    section(
        &mut out,
        "Day by day",
        "Days are UTC days, newest first.",
        days,
    );

    section(
        &mut out,
        "Kinds of match",
        "No end: the game was closed on the match, or it is still being played. \
         A saved match carried on counts as a match of its own (loaded).",
        tally_table("Kind", &stats.modes),
    );

    // The tutorial.
    let steps: Vec<(String, usize)> = stats
        .tutorial_steps
        .iter()
        .enumerate()
        .map(|(index, count)| {
            (
                format!("Step {} of {}", index + 1, stats.tutorial_steps.len()),
                *count,
            )
        })
        .collect();
    section(
        &mut out,
        "The tutorial",
        &format!(
            "{} players began it. How many got past each step:",
            grouped(stats.tutorial_started)
        ),
        share_table(["Step", "Players"], &steps, stats.tutorial_started),
    );

    let apart = "The tutorial is left out.";
    section(&mut out, "Maps", apart, tally_table("Map", &stats.maps));
    section(
        &mut out,
        "Difficulty",
        apart,
        tally_table("Opponents' level", &stats.difficulties),
    );
    section(
        &mut out,
        "Computer opponents",
        apart,
        tally_table("Opponents", &stats.opponents),
    );
    section(
        &mut out,
        "How the match is won",
        apart,
        tally_table("Victory", &stats.victories),
    );
    section(
        &mut out,
        "Empires",
        "The player's own. The tutorial is left out.",
        tally_table("Empire", &stats.empires),
    );

    let reached: usize = stats.ages.iter().map(|(_, count)| count).sum();
    let ages: Vec<(String, usize)> = stats
        .ages
        .iter()
        .map(|(age, count)| (format!("Age {age}"), *count))
        .collect();
    section(
        &mut out,
        "The age matches got to",
        "The player's age when the match ended, or when it was last heard from. \
         The tutorial is left out.",
        share_table(["Age", "Matches"], &ages, reached),
    );

    // Where it is played, and how well it runs there.
    let mut places = String::from(
        "<table><tr><th>Where</th><th></th><th>Players</th><th>Times opened</th>\
         <th>Median frames a second</th><th>Reports under 30</th></tr>",
    );
    for place in &stats.places {
        let _ = write!(
            places,
            "<tr><td>{}</td>{}<td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            escaped(&place.label),
            meter(place.players, stats.players, "players"),
            grouped(place.players),
            grouped(place.sessions),
            or_dash(place.median_fps.map(|fps| fps.to_string())),
            or_dash(place.slow.map(|share| format!("{share}%"))),
        );
    }
    places.push_str("</table>");
    section(
        &mut out,
        "Where it is played",
        "Frames a second are what matches reported every few minutes while they were played.",
        if stats.places.is_empty() {
            "<p class=\"none\">Nothing yet.</p>".to_owned()
        } else {
            places
        },
    );

    section(
        &mut out,
        "Versions",
        "A player on two versions in the stretch counts under both.",
        share_table(["Version", "Players"], &stats.versions, stats.players),
    );

    if let Some(counts) = accounts {
        let mut body = String::from("<div class=\"tiles\">");
        tile(
            &mut body,
            "Accounts",
            grouped(counts.accounts as usize),
            &format!("{} signed in by email", grouped(counts.signed_in as usize)),
        );
        tile(
            &mut body,
            "Matches recorded today",
            grouped((counts.multiplayer_today + counts.single_today) as usize),
            &format!(
                "{} multiplayer, {} single-player",
                grouped(counts.multiplayer_today as usize),
                grouped(counts.single_today as usize)
            ),
        );
        tile(
            &mut body,
            "Replays held",
            grouped(counts.replays as usize),
            &format!("{:.1} MB", counts.replay_bytes as f64 / 1_000_000.0),
        );
        tile(
            &mut body,
            "Sign-in emails today",
            grouped(counts.emails_today as usize),
            &format!("of {} a day", crate::signin::ALL_PER_DAY),
        );
        body.push_str("</div>");
        section(
            &mut out,
            "Accounts",
            "Counts from the account tables, which are kept apart from these reports. \
             Today is the last 24 hours.",
            body,
        );
    }

    let keeping = match keep_days {
        0 => "They are kept for good.".to_owned(),
        days => format!("They are kept for {days} days."),
    };
    let _ = write!(
        out,
        "<p style=\"margin-top:16px\">{} reports are held. {}</p></main></body></html>",
        grouped(kept as usize),
        escaped(&keeping)
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 20_000 * DAY + 12 * 3600;

    struct Reports {
        kept: Vec<Kept>,
        first_seen: HashMap<String, i64>,
    }

    impl Reports {
        fn new() -> Self {
            Self {
                kept: Vec::new(),
                first_seen: HashMap::new(),
            }
        }

        /// A report from player `who`, in their run `session`, `ago`
        /// seconds before [`NOW`].
        fn add(&mut self, who: char, session: char, ago: i64, platform: &str, event: Event) {
            let install = who.to_string().repeat(32);
            let at = NOW - ago;
            let first = self.first_seen.entry(install.clone()).or_insert(at);
            *first = (*first).min(at);
            self.kept.push(Kept {
                at,
                install,
                session: session.to_string().repeat(16),
                version: "0.6.0".to_owned(),
                platform: platform.split(':').next().unwrap_or_default().to_owned(),
                agent: platform.split(':').nth(1).unwrap_or_default().to_owned(),
                event,
            });
            self.kept.sort_by_key(|kept| kept.at);
        }

        fn stats(&self, days: u32) -> Stats {
            Stats::of(&self.kept, &self.first_seen, NOW, days)
        }
    }

    fn start(number: u32, mode: &str, map: &str) -> Event {
        Event::MatchStart {
            number,
            mode: mode.to_owned(),
            map: map.to_owned(),
            opponents: 2,
            humans: 1,
            difficulty: "medium".to_owned(),
            victory: "capital".to_owned(),
            empire: "british".to_owned(),
            leader: "elizabeth".to_owned(),
            requirements: true,
            goals: true,
        }
    }

    fn progress(number: u32, played: u32, fps: u16) -> Event {
        Event::MatchProgress {
            number,
            played,
            clock: played,
            age: 2,
            fps,
        }
    }

    fn end(number: u32, result: &str, played: u32) -> Event {
        Event::MatchEnd {
            number,
            result: result.to_owned(),
            played,
            clock: played,
            age: 3,
            fps: 60,
        }
    }

    /// Three players: `a` plays two matches today on the web and was here
    /// three days ago too; `b` opened the game once ten days ago and never
    /// again; `c` does the tutorial on desktop today.
    fn a_small_week() -> Reports {
        let mut reports = Reports::new();
        let web = "web:chrome/windows";
        reports.add('a', '1', 3 * DAY, web, Event::Launch);
        reports.add('a', '2', 4000, web, Event::Launch);
        reports.add('a', '2', 3900, web, start(1, "skirmish", "islands"));
        reports.add('a', '2', 3800, web, progress(1, 60, 24));
        reports.add('a', '2', 3000, web, progress(1, 900, 28));
        reports.add('a', '2', 2000, web, end(1, "won", 1900));
        reports.add('a', '2', 1900, web, start(2, "skirmish", "open"));
        reports.add('a', '2', 1800, web, progress(2, 60, 45));

        reports.add('b', '3', 10 * DAY, "web:safari/macos", Event::Launch);

        reports.add('c', '4', 500, "windows", Event::Launch);
        reports.add('c', '4', 490, "windows", start(1, "tutorial", "open"));
        reports.add(
            'c',
            '4',
            400,
            "windows",
            Event::TutorialStep { step: 1, of: 3 },
        );
        reports.add(
            'c',
            '4',
            300,
            "windows",
            Event::TutorialStep { step: 2, of: 3 },
        );
        reports.add('c', '4', 100, "windows", end(1, "left", 380));
        reports
    }

    #[test]
    fn a_week_adds_up() {
        let stats = a_small_week().stats(7);
        assert_eq!(
            (stats.players, stats.new_players, stats.sessions),
            (2, 2, 3)
        );
        assert_eq!(
            stats.matches,
            Tally {
                started: 3,
                won: 1,
                lost: 0,
                left: 1,
                minutes: stats.matches.minutes.clone(),
            }
        );
        assert_eq!(stats.matches.open(), 1);
        assert_eq!(stats.matches.win_rate(), Some(100));
        // 1900 + 60 + 380 seconds.
        assert!((stats.hours_played - 2340.0 / 3600.0).abs() < 1e-9);

        let funnel: Vec<usize> = stats.funnel.iter().map(|(_, count)| *count).collect();
        assert_eq!(funnel, [2, 2, 2, 1, 1, 1]);

        // Seven days, newest first, the quiet ones too.
        assert_eq!(stats.by_day.len(), 7);
        let today = &stats.by_day[0];
        assert_eq!(
            (
                today.players,
                today.new_players,
                today.sessions,
                today.matches
            ),
            (2, 1, 2, 3)
        );
        assert_eq!(stats.by_day[3].players, 1);
        assert_eq!(stats.by_day[3].new_players, 1);
        assert_eq!(stats.by_day[1].players, 0);

        // `a` came back three days after their first report; `c` is too new
        // to tell, and nobody has had a week.
        assert_eq!(stats.back_after_a_day, (1, 1));
        assert_eq!(stats.back_after_a_week, (0, 0));
    }

    #[test]
    fn matches_are_told_apart_by_what_they_were() {
        let stats = a_small_week().stats(7);
        let modes: Vec<(&str, usize)> = stats
            .modes
            .iter()
            .map(|(mode, tally)| (mode.as_str(), tally.started))
            .collect();
        assert_eq!(modes, [("skirmish", 2), ("tutorial", 1)]);
        // The tutorial's map is not among the maps.
        let maps: Vec<(&str, usize, usize)> = stats
            .maps
            .iter()
            .map(|(map, tally)| (map.as_str(), tally.started, tally.won))
            .collect();
        assert_eq!(maps, [("islands", 1, 1), ("open", 1, 0)]);
        assert_eq!(stats.opponents[0].0, "2");
        assert_eq!(stats.empires[0].0, "british");
        assert_eq!(
            stats.empires[0].1.median_minutes().map(|m| m.round()),
            Some(32.0)
        );
        // The match won ended in age 3; the one still going was last in age 2.
        assert_eq!(stats.ages, [(2, 1), (3, 1)]);

        assert_eq!(stats.tutorial_started, 1);
        assert_eq!(stats.tutorial_steps, [1, 1, 0]);
    }

    #[test]
    fn places_have_their_players_and_their_pace() {
        let stats = a_small_week().stats(7);
        let web = &stats.places[0];
        assert_eq!(web.label, "web: chrome on windows");
        assert_eq!((web.players, web.sessions), (1, 2));
        // 24, 28, 45, 60: the upper middle one, and two of four under 30.
        assert_eq!((web.median_fps, web.slow), (Some(45), Some(50)));
        assert_eq!(stats.places[1].label, "windows");
        assert_eq!(stats.versions, [("0.6.0".to_owned(), 2)]);
    }

    #[test]
    fn a_longer_stretch_knows_who_was_here_before_a_shorter_one() {
        let reports = a_small_week();
        // A month takes `b` in, who never came back.
        let month = reports.stats(30);
        assert_eq!((month.players, month.new_players), (3, 3));
        assert_eq!(month.back_after_a_day, (1, 2));
        assert_eq!(month.back_after_a_week, (0, 1));
        // Today alone: `a` was first seen three days ago, so only `c` is new.
        let today = reports.stats(1);
        assert_eq!((today.players, today.new_players), (2, 1));
        assert_eq!(today.by_day.len(), 1);
    }

    #[test]
    fn nothing_adds_up_to_nothing() {
        let stats = Reports::new().stats(30);
        assert_eq!(stats.players, 0);
        assert_eq!(stats.by_day.len(), 30);
        assert_eq!(stats.matches.win_rate(), None);
        let page = page(&stats, 0, 400, None);
        assert!(page.contains("No matches yet."));
        assert!(page.contains("kept for 400 days"));
    }

    #[test]
    fn the_page_shows_the_figures_and_escapes_what_it_is_given() {
        let mut reports = a_small_week();
        reports.add(
            'd',
            '5',
            50,
            "web:chrome/windows",
            start(1, "skirmish", "<b>"),
        );
        let page = page(
            &reports.stats(7),
            15,
            0,
            Some(&crate::signin::Counts {
                accounts: 12,
                signed_in: 5,
                emails_today: 3,
                ..Default::default()
            }),
        );
        assert!(page.contains("5 signed in by email"), "{page}");
        assert!(page.starts_with("<!doctype html>"));
        assert!(page.contains("<div class=\"value\">3</div>"), "players");
        assert!(page.contains("web: chrome on windows"));
        assert!(page.contains("Step 2 of 3"));
        assert!(page.contains("&lt;b&gt;") && !page.contains("<td><b></td>"));
        assert!(page.contains("href=\"?days=7\" aria-current=\"page\""));
        assert!(page.contains("stats/events.csv?days=7"));
        assert!(page.contains("kept for good"));
        // Nothing is fetched from anywhere.
        assert!(!page.contains("http://") && !page.contains("https://"));
    }

    #[test]
    fn days_and_times_are_written_as_dates() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(59), "1970-03-01");
        assert_eq!(date(11_016), "2000-02-29");
        assert_eq!(date(19_723), "2024-01-01");
        assert_eq!(date(20_431), "2025-12-09");
        assert_eq!(timestamp(86_399), "1970-01-01T23:59:59Z");
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert_eq!(grouped(999), "999");
        // A stretch of one day starts at today's midnight.
        assert_eq!(since(NOW, 1), 20_000 * DAY);
        assert_eq!(since(NOW, 7), 19_994 * DAY);
    }
}
