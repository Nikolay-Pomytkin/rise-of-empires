//! Research, in pictures.
//!
//! On the menu each line of research has one tile, with its next step: the
//! picture, what the step does, what it costs or waits for, and a mark for
//! every step of the line. The Tree button beside the tiles opens all there
//! is to research at the building over the map ([`tree`]). A click on a
//! picture orders its step, here or there.
//!
//! The Library, a Temple, a workshop, a gate and the buildings that train
//! soldiers all show their research this way ([`card`] or [`beside`]).

mod tree;

use std::collections::HashMap;
use std::sync::Arc;

use bevy_egui::egui::{
    self, pos2, vec2, Color32, FontId, Galley, Painter, Pos2, Rect, Sense, Stroke, Ui, Vec2,
};
use shared::{
    BuildingDef, BuildingType, Effect, EntityId, PlayerSnapshot, QueueKind, ResourceBundle,
    WorldSnapshot,
};

use super::floating;
use super::tile::{on_two_lines, one_line, paint_picture, reason, tick};
use super::{
    age_about, capitalised, cost, format_range_tiles, icon_tooltip, in_brief, line_label, palette,
    roman, seconds_label, theme, tutorial_glow, with_unlocks, Tile, GLOW_IN,
};
use crate::session::{MatchInfo, SimSession};
use crate::ui::hud_bar::BarLayout;

/// Between two tiles.
const GAP: f32 = 4.0;
/// The narrowest tile that says all it has to while it stands. Narrower ones
/// lie on their sides.
const STANDING: f32 = 90.0;
/// The widest tile beside a trainer's.
const BESIDE: f32 = 118.0;
/// Before the words after the tiles, and how wide those are.
const NOTES_GAP: f32 = 14.0;
const NOTES: f32 = 210.0;
/// Between a tile's words and its sides. Letters stick out a little from the
/// width that counts for them, and the tutorial's outline still goes between.
const SIDES: f32 = GLOW_IN + 2.0;
/// The edge of a step that can be ordered now.
const READY: Color32 = Color32::from_rgb(250, 240, 214);
/// The red over a step the player can't pay for. It rises as high as on the
/// build menu's tiles, but these pictures are larger, and all a step is
/// known by at a glance: the red lets them through.
const SHORT_WASH: Color32 = Color32::from_rgba_premultiplied(46, 9, 7, 60);

/// One thing to research.
#[derive(Clone)]
pub(super) struct Step {
    /// The id of the age or technology, or a gate's fitting by its label.
    pub id: String,
    pub tile: Tile,
    /// Which step of its line it is, from 1.
    pub level: usize,
    /// The age it belongs to, from 1.
    pub age: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// The ages. What the other lines lead to, so last on the menu.
    Ages,
    /// Steps that go by their number: "Military III".
    Track,
    /// Four independent choices in a single row below the tracks.
    Projects { unlocked: bool },
    /// A unit's upgrades, each of which goes by the new unit's name.
    Unit,
    /// A step in no line.
    Alone,
}

/// Steps that follow each other: each needs the one before.
#[derive(Clone)]
pub(super) struct Line {
    pub kind: Kind,
    /// "Military", "Hoplite".
    pub name: String,
    /// The colour of its marks.
    pub hue: Color32,
    pub steps: Vec<Step>,
}

impl Line {
    /// The first step that isn't done.
    fn next(&self) -> Option<&Step> {
        self.steps.iter().find(|step| !step.tile.done)
    }

    /// The next step, or the last once all are done.
    pub(super) fn shown(&self) -> &Step {
        self.next()
            .unwrap_or_else(|| self.steps.last().expect("a line has a step"))
    }

    /// What stands over a step's picture: "Military III", "Next age".
    fn heading(&self, step: &Step) -> Option<String> {
        match self.kind {
            Kind::Ages if step.tile.done => Some(format!("Age {}", roman(step.level))),
            Kind::Ages => Some("Next age".to_owned()),
            Kind::Track => Some(format!("{} {}", self.name, roman(step.level))),
            Kind::Projects { .. } => Some(line_label(
                shared::LibraryProject::ALL[step.level - 1].track(),
            )),
            Kind::Unit | Kind::Alone => None,
        }
    }
}

/// Everything a building researches.
pub(super) struct Shelf<'a> {
    pub building: EntityId,
    pub lines: Vec<Line>,
    /// The player's age, from 1.
    pub age: usize,
    /// What the building does itself.
    pub notes: &'a str,
}

impl Shelf<'_> {
    /// Whether there is more than the menu's tiles show.
    fn has_tree(&self) -> bool {
        self.lines.iter().any(|line| line.steps.len() > 1)
    }
}

/// The number of `player`'s age, from 1.
pub(super) fn age_number(info: &MatchInfo, player: &PlayerSnapshot) -> usize {
    let age = info.tech_tree().get_age(&player.current_age.0);
    age.map_or(1, |age| age.order as usize)
}

/// How many lines there are to research at `here`: [`lines`] has as many.
pub(super) fn count(tree: &sim::TechTree, here: BuildingType) -> usize {
    let mut named: Vec<&str> = Vec::new();
    let mut alone = 0;
    let mut projects = false;
    for tech in tree.techs.iter().filter(|tech| tech.researched_at == here) {
        if tech.project().is_some() {
            projects = true;
            continue;
        }
        match tech.line.as_deref() {
            Some(line) if named.contains(&line) => {}
            Some(line) => named.push(line),
            None => alone += 1,
        }
    }
    let ages = tree.ages.iter().any(|age| age.researched_at == here);
    usize::from(ages) + named.len() + alone + usize::from(projects)
}

/// Everything researched at `here`: the ages (at a library), then each line,
/// then any techs outside a line. Every step is there: done, under way,
/// queued behind something else, ready, short of resources, or locked (with
/// what it needs), at the player's discounted price. Nothing more can be
/// ordered while every queue it could go to is full (`queue_full`).
/// `pictures` are by the id of what they show.
pub(super) fn lines(
    session: &SimSession,
    snapshot: &WorldSnapshot,
    player: &PlayerSnapshot,
    discount: u32,
    here: BuildingType,
    queue_full: bool,
    pictures: &HashMap<String, theme::Portrait>,
) -> Vec<Line> {
    let Some(info) = session.info.as_ref() else {
        return Vec::new();
    };
    let tree = info.tech_tree();
    let tick_rate = session.tick_rate;
    // Research queued anywhere, and how far along it is if it is under way:
    // first in its building's queue. The rest waits its turn.
    let mut queued: HashMap<String, Option<f32>> = HashMap::new();
    for queue in snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(player.id))
        .filter_map(|e| e.production_queue.as_ref())
    {
        for (i, item) in queue.items.iter().enumerate() {
            if let QueueKind::Research(id) = &item.kind {
                let done = (i == 0)
                    .then(|| 1.0 - item.ticks_remaining as f32 / item.total_ticks.max(1) as f32);
                queued.insert(id.clone(), done);
            }
        }
    }
    let current = tree.get_age(&player.current_age.0).map_or(0, |a| a.order);

    // What a step says in its tooltip (`tells`) and on its tile (`about`).
    let tile = |id: &str, title: &str, tells: &str, about: String, done, locked: Option<String>| {
        let price = tree.research_price(id, discount);
        let time = price.as_ref().map_or(String::new(), |(_, ticks)| {
            let mut text = seconds_label(info.setup().rules.research_ticks(*ticks), tick_rate);
            if discount > 0 {
                text.push_str(&format!(" ({discount}% off)"));
            }
            text
        });
        let cost = price.as_ref().map(|(cost, _)| *cost);
        let known = Tile {
            title: title.to_owned(),
            about,
            icon: pictures.get(id).copied(),
            ..Default::default()
        };
        if done {
            Tile {
                subtitle: "Researched".to_owned(),
                tooltip: tells.to_owned(),
                done: true,
                ..known
            }
        } else if let Some(&progress) = queued.get(id) {
            let (subtitle, tooltip) = match progress {
                Some(_) => ("In progress", tells.to_owned()),
                None => (
                    "Queued",
                    format!("{tells}\nQueued: it starts when what is ahead of it is done."),
                ),
            };
            Tile {
                subtitle: subtitle.to_owned(),
                tooltip,
                price: cost,
                time,
                selected: true,
                progress,
                ..known
            }
        } else {
            let blocker = locked.or_else(|| queue_full.then(|| "Queue full".to_owned()));
            let short = cost.map_or(ResourceBundle::ZERO, |cost| {
                cost::shortfall(&cost, &player.resources)
            });
            Tile {
                tooltip: tells.to_owned(),
                price: cost,
                time,
                short,
                enabled: blocker.is_none() && short == ResourceBundle::ZERO,
                blocker,
                ..known
            }
        }
    };

    let mut found = Vec::new();
    let mut ages: Vec<_> = tree
        .ages
        .iter()
        .filter(|a| a.researched_at == here)
        .collect();
    ages.sort_by_key(|a| a.order);
    if !ages.is_empty() {
        let steps = ages.iter().map(|age| {
            let before = tree.ages.iter().find(|a| a.order + 1 == age.order);
            let raise = age
                .population_cap
                .saturating_sub(before.map_or(0, |a| a.population_cap));
            let tells = age_about(info, age, raise);
            // The age before first; then, for the next one, this age's
            // Library research.
            let capped = age.order > u32::from(info.setup().rules.final_age);
            let locked = if capped {
                Some("Beyond the final age".to_owned())
            } else if age.order > current + 1 {
                before.map(|a| format!("Needs the {}", a.name))
            } else if age.order == current + 1 {
                tree.advance_needs(&player.current_age.0, age, &player.researched_techs)
            } else {
                None
            };
            let about = age_in_short(age, raise);
            let done = age.order <= current;
            let mut tile = tile(&age.id, &age.name, &tells, about, done, locked);
            let known = tree.researched_in(&player.current_age.0, &player.researched_techs);
            if !capped && age.order == current + 1 && known < age.needs_research {
                tile.subtitle = format!("{known} of {} tracks done", age.needs_research);
            }
            Step {
                id: age.id.clone(),
                tile,
                level: age.order as usize,
                age: age.order as usize,
            }
        });
        found.push(Line {
            kind: Kind::Ages,
            name: "Ages".to_owned(),
            hue: hue(here, "Ages"),
            steps: steps.collect(),
        });
    }
    let techs: Vec<_> = tree
        .techs
        .iter()
        .filter(|t| t.researched_at == here)
        .collect();
    let mut named: Vec<&str> = Vec::new();
    for line in techs.iter().filter_map(|tech| tech.line.as_deref()) {
        if !named.contains(&line) {
            named.push(line);
        }
    }
    let step = |tech: &sim::TechDef, level: usize| {
        let done = player.researched_techs.contains(&tech.id);
        let locked = tree.locked_because(&tech.id, &player.current_age.0, &player.researched_techs);
        let opens = info.unlocked_by(&tech.id);
        let mut tells = with_unlocks(&tech.description, &opens);
        let mut about = in_short(tech, &opens);
        if let Some(project) = tech.project() {
            let name = line_label(project.track());
            tells = format!("{name} project · {tells}.\nFinish every level of all four tracks in the Information Age. Choose projects in any order.");
        }
        // Keep the research name (also used by the queue and prerequisites)
        // and show what this empire actually fields, both into and out of
        // the signature tier.
        let mut signature = false;
        if let Some((unit, tier)) = upgraded(tech) {
            let at = |tier| info.unit_at(Some(player.id), unit, tier);
            if let (Some(from), Some(to)) = (at(tier - 1), at(tier)) {
                if from.signature.is_some() || to.signature.is_some() {
                    about = format!("{} to {}", from.name, to.name);
                    tells = format!(
                        "{about}\nUpgrades every unit of this line and all future recruits."
                    );
                    if let Some(replacement) = &to.signature {
                        signature = true;
                        tells.push('\n');
                        tells.push_str(&replacement.detail);
                    }
                }
            }
        }
        let mut tile = tile(&tech.id, &tech.name, &tells, about, done, locked);
        tile.signature = signature;
        // An upgrade's tooltip shows the unit it makes.
        tile.picture = tile.icon.filter(|_| upgraded(tech).is_some());
        Step {
            id: tech.id.clone(),
            tile,
            level,
            age: tree.age_of_tech(tech).order as usize,
        }
    };
    for line in named {
        let steps: Vec<_> = techs
            .iter()
            .filter(|t| t.line.as_deref() == Some(line))
            .collect();
        // A unit's line goes by its first tier's name ("Hoplite").
        let unit = steps
            .iter()
            .find_map(|tech| info.unit_at(Some(player.id), upgraded(tech)?.0, 1));
        let name = unit.map_or_else(|| line_label(line), |def| def.name.clone());
        found.push(Line {
            kind: if unit.is_some() {
                Kind::Unit
            } else {
                Kind::Track
            },
            hue: hue(here, &name),
            name,
            steps: steps
                .iter()
                .enumerate()
                .map(|(index, tech)| step(tech, index + 1))
                .collect(),
        });
    }
    if here == BuildingType::Library {
        let steps: Vec<_> = shared::LibraryProject::ALL
            .into_iter()
            .enumerate()
            .filter_map(|(i, project)| {
                techs
                    .iter()
                    .find(|t| t.project() == Some(project))
                    .map(|tech| step(tech, i + 1))
            })
            .collect();
        if !steps.is_empty() {
            let unlocked = tree.projects_unlocked(&player.current_age.0, &player.researched_techs);
            found.push(Line {
                kind: Kind::Projects { unlocked },
                name: "Projects".to_owned(),
                hue: palette::GOLD,
                steps,
            });
        }
    }
    found.extend(
        techs
            .iter()
            .filter(|t| t.line.is_none() && t.project().is_none())
            .map(|tech| Line {
                kind: Kind::Alone,
                name: tech.name.clone(),
                hue: hue(here, &tech.name),
                steps: vec![step(tech, 1)],
            }),
    );
    found
}

/// The unit a technology upgrades, and the tier it brings it to.
pub(super) fn upgraded(tech: &sim::TechDef) -> Option<(shared::UnitType, u8)> {
    tech.effects.iter().find_map(|effect| match effect {
        Effect::UnitUpgrade { unit, tier } => Some((*unit, *tier)),
        _ => None,
    })
}

/// The gates' fittings as one line, from a tile for each.
pub(super) fn gate_line(
    tiles: Vec<Tile>,
    def: &BuildingDef,
    info: &MatchInfo,
    tick_rate: u32,
    pictures: &HashMap<String, theme::Portrait>,
) -> Line {
    let steps = def.gate_upgrades.iter().zip(tiles).enumerate();
    let steps = steps.map(|(index, (fitting, mut tile))| {
        let label = fitting.kind.label();
        let attack = fitting.attack;
        tile.icon = pictures.get(label).copied();
        tile.about = format!(
            "{} every {}\nReaches {} tiles",
            fitting.kind.volley_phrase(attack.arrows),
            seconds_label(attack.cooldown_ticks, tick_rate).replace(" seconds", " s"),
            format_range_tiles(attack.range)
        );
        let age = fitting
            .required_age
            .as_deref()
            .or(def.required_age.as_deref());
        let age = age.and_then(|age| info.tech_tree().get_age(age));
        Step {
            id: label.to_owned(),
            tile,
            level: index + 1,
            age: age.map_or(1, |age| age.order as usize),
        }
    });
    Line {
        kind: Kind::Track,
        name: "Gates".to_owned(),
        hue: hue(BuildingType::Gate, "Gates"),
        steps: steps.collect(),
    }
}

/// The colour of a line's marks: its pictures' ground, a little brighter.
fn hue(here: BuildingType, line: &str) -> Color32 {
    match (here, line) {
        (BuildingType::Library, "Military") => Color32::from_rgb(200, 52, 40),
        (BuildingType::Library, "Civic") => Color32::from_rgb(48, 188, 180),
        (BuildingType::Library, "Commerce") => Color32::from_rgb(232, 170, 40),
        (BuildingType::Library, "Science") => Color32::from_rgb(66, 110, 226),
        (BuildingType::Library, _) => Color32::from_rgb(182, 130, 76),
        (BuildingType::Temple, _) => Color32::from_rgb(178, 70, 130),
        (
            BuildingType::TownCenter
            | BuildingType::Granary
            | BuildingType::LumberMill
            | BuildingType::Smelter
            | BuildingType::Refinery,
            _,
        ) => Color32::from_rgb(110, 156, 70),
        _ => Color32::from_rgb(200, 52, 40),
    }
}

/// What an age brings, in few words: each thing on a line of its own.
fn age_in_short(age: &sim::AgeDef, raise: u32) -> String {
    let mut lines = vec![format!("+{raise} population")];
    lines.extend(age.effects.iter().filter_map(effect_in_short));
    lines.join("\n")
}

/// What a technology does in the few words a tile has room for, each thing
/// on a line of its own, and what it opens first. The tooltip has the rest.
fn in_short(tech: &sim::TechDef, opens: &[&BuildingDef]) -> String {
    let mut lines = Vec::new();
    match opens {
        [] => {}
        [one] => lines.push(format!("New: {}", one.name.to_lowercase())),
        more => lines.push(format!("New: {} buildings", more.len())),
    }
    let gathers: Vec<&str> = tech
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::GatherRateBonus { resource, .. } => Some(resource.word()),
            _ => None,
        })
        .collect();
    if let (Some(Effect::GatherRateBonus { percent, .. }), [rest @ .., last]) =
        (tech.effects.first(), gathers.as_slice())
    {
        lines.push(if rest.is_empty() {
            format!("+{percent}% {last}")
        } else {
            format!("+{percent}% {} and {last}", rest.join(", "))
        });
    }
    // Taxes beside something else, as with Commerce. A temple's taxation says
    // below what it pays for the land.
    if tech.effects.len() > 1 {
        lines.extend(tech.effects.iter().filter_map(|effect| match effect {
            Effect::Taxation { percent } => Some(format!("Taxes +{percent}%")),
            _ => None,
        }));
    }
    lines.extend(tech.effects.iter().filter_map(effect_in_short));
    if lines.is_empty() {
        // "Taxation I: a gold a minute for every 60 tiles of land inside
        // your borders", or a sentence with an aside at the end.
        let text = tech.description.as_str();
        let text = match text.split_once(": ") {
            Some((start, _)) if start.contains(" become ") => start,
            Some((_, rest)) => rest,
            None => text,
        };
        let end = text.find([',', '.', '(']).unwrap_or(text.len());
        let text = text[..end].trim_end();
        let mut text = capitalised(text).replace(" inside your borders", "");
        // "Farms in a city with a granary produce 50% more": whoever reads
        // it stands at the granary.
        if let (Some(place), Some(verb)) = (
            text.find(" in a city")
                .or_else(|| text.find(" on the lands")),
            text.find(" produce ").or_else(|| text.find(" pump ")),
        ) {
            text.replace_range(place..verb, "");
        }
        lines.push(text);
    }
    lines.join("\n")
}

fn effect_in_short(effect: &Effect) -> Option<String> {
    Some(match effect {
        Effect::CityLimitBonus { amount: 1 } => "+1 city".to_owned(),
        Effect::CityLimitBonus { amount } => format!("+{amount} cities"),
        Effect::BorderBonus { tiles } => format!("Borders {tiles} further"),
        Effect::StorageBonus { amount } => format!("+{amount} storage"),
        Effect::ResearchDiscount { percent } => {
            format!("Research {percent}% cheaper and faster")
        }
        Effect::CityDefenceBonus {
            border, hp_percent, ..
        } => {
            format!("+{hp_percent}% city hit points\nBorders {border} further")
        }
        Effect::Project(_)
        | Effect::PopulationCapBonus { .. }
        | Effect::ProductionSpeedBonus { .. }
        | Effect::BuildSpeedBonus { .. } => effect.describe()?,
        _ => return None,
    })
}

/// How a step stands.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stand {
    Done,
    /// How far, 0..1.
    UnderWay(f32),
    Queued,
    Ready,
    /// Only the price is in the way.
    Short,
    Locked,
}

impl Stand {
    fn of(tile: &Tile) -> Self {
        if tile.done {
            Self::Done
        } else if let Some(progress) = tile.progress {
            Self::UnderWay(progress.clamp(0.0, 1.0))
        } else if tile.selected {
            Self::Queued
        } else if tile.blocker.is_some() {
            Self::Locked
        } else if tile.unaffordable() {
            Self::Short
        } else {
            Self::Ready
        }
    }

    fn badge(self) -> Option<Badge> {
        match self {
            Self::Done => Some(Badge::Tick),
            Self::Queued => Some(Badge::Hourglass),
            Self::Locked => Some(Badge::Padlock),
            Self::UnderWay(_) | Self::Ready | Self::Short => None,
        }
    }
}

#[derive(Clone, Copy)]
enum Badge {
    Tick,
    Hourglass,
    Padlock,
}

impl Badge {
    fn paint(self, painter: &Painter, center: Pos2, radius: f32) {
        painter.circle(
            center,
            radius,
            palette::INK_DEEP,
            Stroke::new(1.0, palette::GOLD_DIM),
        );
        self.glyph(painter, center, radius);
    }

    fn glyph(self, painter: &Painter, center: Pos2, radius: f32) {
        let at = |x: f32, y: f32| center + vec2(x, y) * radius;
        match self {
            Badge::Tick => tick(painter, center, radius * 0.125),
            Badge::Hourglass => {
                for up in [-1.0, 1.0] {
                    painter.add(egui::Shape::convex_polygon(
                        vec![at(-0.42, 0.55 * up), at(0.42, 0.55 * up), center],
                        palette::GOLD_BRIGHT,
                        Stroke::NONE,
                    ));
                }
            }
            Badge::Padlock => {
                let pen = Stroke::new(radius * 0.18, palette::GOLD);
                painter.circle_stroke(at(0.0, -0.24), radius * 0.31, pen);
                painter.rect_filled(
                    Rect::from_center_size(at(0.0, 0.25), vec2(0.98, 0.7) * radius),
                    1.0,
                    palette::GOLD,
                );
            }
        }
    }
}

/// A step's picture and how it stands: the ones that can be ordered are the
/// brightest thing on the card, with a pale edge.
fn paint_step(ui: &Ui, rect: Rect, tile: &Tile, hovered: bool, badge: bool) {
    let painter = ui.painter();
    let stand = Stand::of(tile);
    let hovered = hovered && tile.enabled;
    painter.rect_filled(rect, 0.0, palette::INK_DEEP);
    let picture = rect.shrink(1.0);
    let tint = match stand {
        Stand::Ready if hovered => Color32::WHITE,
        Stand::Ready | Stand::UnderWay(_) | Stand::Queued => Color32::from_gray(238),
        Stand::Done => Color32::from_gray(176),
        Stand::Short => Color32::from_gray(150),
        Stand::Locked => Color32::from_rgb(74, 77, 86),
    };
    if let Some(art) = tile.icon {
        paint_picture(painter, picture, art, tint, 0.0);
    }
    match stand {
        Stand::UnderWay(done) => {
            let split = picture.left() + picture.width() * done;
            painter.rect_filled(
                picture.with_min_x(split),
                0.0,
                Color32::from_black_alpha(150),
            );
            let deep = (picture.height() * 0.07).clamp(3.0, 5.0);
            let bar = picture.with_min_y(picture.bottom() - deep);
            painter.rect_filled(bar, 0.0, palette::INK_DEEP);
            painter.rect_filled(bar.with_max_x(split), 0.0, palette::GOLD_BRIGHT);
        }
        Stand::Short => {
            let cover = cost::short_cover(&tile.price.unwrap_or_default(), &tile.short);
            let top = picture.bottom() - picture.height() * cover;
            painter.rect_filled(picture.with_min_y(top), 0.0, SHORT_WASH);
            painter.hline(picture.x_range(), top, Stroke::new(1.0, palette::DANGER));
        }
        _ => {}
    }
    if tile.signature {
        theme::paint_signature(painter, picture);
    }
    let edge = match stand {
        Stand::Ready if hovered => Stroke::new(2.0, palette::GOLD_BRIGHT),
        Stand::Ready => Stroke::new(2.0, READY),
        Stand::UnderWay(_) | Stand::Queued => Stroke::new(2.0, palette::GOLD),
        Stand::Done | Stand::Short => Stroke::new(1.0, palette::GOLD_DIM),
        Stand::Locked => Stroke::new(1.0, palette::GOLD_DIM.gamma_multiply(0.45)),
    };
    painter.rect_stroke(rect, 0.0, edge, egui::StrokeKind::Inside);
    if let Some(badge) = stand.badge().filter(|_| badge) {
        let radius = (rect.width() * 0.155).clamp(5.5, 9.0);
        let inset = radius + 1.0;
        badge.paint(painter, rect.right_top() + vec2(-inset, inset), radius);
    }
}

/// A picture that orders its step when clicked. Returns whether it is
/// hovered and whether it was ordered.
fn press(ui: &mut Ui, rect: Rect, step: &Step) -> (bool, bool) {
    let response = ui.interact(rect, ui.id().with(("research", &step.id)), Sense::click());
    let found = (response.hovered(), response.clicked() && step.tile.enabled);
    let response = response.on_hover_ui(|ui| icon_tooltip(ui, &step.tile));
    if step.tile.enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    found
}

/// What a step costs, or why it can't be ordered, in few words.
enum Foot {
    Price(cost::Fitted),
    Words(Option<Badge>, Arc<Galley>),
}

impl Foot {
    fn new(painter: &Painter, tile: &Tile, room: f32, size: f32) -> Self {
        let words = |badge: Option<Badge>, text: &str, ink| {
            let room = room - badge.map_or(0.0, |_| size * 1.2);
            // "Needs the Gunpowder Age", "Gunpowder Age", then smaller, and
            // only then "Gunpowder".
            let brief = text.trim_start_matches("Needs the ");
            let smaller = [size, size - 0.5, size - 1.0, size - 1.5];
            let galley = std::iter::once((text, size))
                .chain(smaller.map(|size| (brief, size)))
                .map(|(text, size)| {
                    let font = FontId::proportional(size);
                    painter.layout_no_wrap(text.to_owned(), font, ink)
                })
                .find(|galley| galley.size().x <= room)
                .unwrap_or_else(|| reason(painter, text, size - 1.5, room, ink));
            Foot::Words(badge, galley)
        };
        match Stand::of(tile) {
            // "Researched", or for a gate's fitting "Unlocked".
            Stand::Done => words(Some(Badge::Tick), &tile.subtitle, palette::BONUS),
            Stand::UnderWay(done) => {
                let text = format!("{:.0}% done", done * 100.0);
                words(None, &text, palette::GOLD_BRIGHT)
            }
            Stand::Queued => words(Some(Badge::Hourglass), "Queued", palette::GOLD_BRIGHT),
            Stand::Locked => {
                let why = if tile.subtitle.is_empty() {
                    in_brief(tile.blocker.as_deref().unwrap_or_default())
                } else {
                    tile.subtitle.clone()
                };
                words(Some(Badge::Padlock), &why, palette::GOLD)
            }
            Stand::Ready | Stand::Short => {
                let price = tile.price.unwrap_or_default();
                let fit = |least: f32| {
                    let ink = palette::PARCHMENT;
                    cost::fit(painter, &price, ink, &tile.short, room, size, least)
                };
                // Five or six amounts are too wide for the narrowest tile.
                let fitted = fit(8.0);
                Foot::Price(if fitted.width() > room {
                    fit(7.5)
                } else {
                    fitted
                })
            }
        }
    }

    fn size(&self) -> Vec2 {
        match self {
            Foot::Price(price) => vec2(price.width(), price.height()),
            Foot::Words(badge, words) => {
                words.size() + vec2(badge.map_or(0.0, |_| words.size().y), 0.0)
            }
        }
    }

    fn paint(&self, painter: &Painter, at: Pos2) {
        match self {
            Foot::Price(price) => price.paint(painter, at + vec2(price.width() / 2.0, 0.0)),
            Foot::Words(badge, words) => {
                let tall = words.size().y;
                let mut left = at.x;
                if let Some(badge) = badge {
                    badge.glyph(
                        painter,
                        pos2(left + tall * 0.36, at.y + tall / 2.0),
                        tall * 0.42,
                    );
                    left += tall;
                }
                painter.galley(pos2(left, at.y), words.clone(), palette::PARCHMENT);
            }
        }
    }
}

fn face(tile: &Tile, hovered: bool) -> Color32 {
    match Stand::of(tile) {
        Stand::UnderWay(_) | Stand::Queued => palette::CARD_SELECTED,
        _ if hovered && tile.enabled => palette::BUTTON_HOVER,
        Stand::Ready => Color32::from_rgb(20, 43, 62),
        _ => palette::PLAQUE,
    }
}

fn ink(tile: &Tile, hovered: bool) -> Color32 {
    match Stand::of(tile) {
        Stand::UnderWay(_) | Stand::Queued => palette::GOLD_BRIGHT,
        _ if hovered && tile.enabled => palette::GOLD_BRIGHT,
        Stand::Ready | Stand::Short | Stand::Done => palette::PARCHMENT,
        Stand::Locked => Color32::from_rgb(178, 170, 148),
    }
}

/// The edge of a whole tile, or in its place the tutorial's outline.
fn paint_edge(ui: &Ui, rect: Rect, tile: &Tile, hovered: bool) {
    if tile.glow {
        tutorial_glow(ui, rect);
        return;
    }
    let edge = match Stand::of(tile) {
        Stand::UnderWay(_) | Stand::Queued => Stroke::new(1.5, palette::GOLD),
        Stand::Ready if hovered => Stroke::new(1.5, palette::GOLD_BRIGHT),
        Stand::Ready => Stroke::new(1.5, READY),
        _ => Stroke::new(1.0, palette::GOLD_DIM.gamma_multiply(0.7)),
    };
    ui.painter()
        .rect_stroke(rect, 0.0, edge, egui::StrokeKind::Inside);
}

/// The whole tree over the map, and the button that opens it.
pub(super) struct Tree<'a> {
    pub hud: &'a BarLayout,
    /// The building whose tree is open.
    pub open: &'a mut Option<EntityId>,
    /// Whether the match goes on. Paused, or before it begins, no tree is
    /// shown or opened: the one open comes back with the match.
    pub live: bool,
}

impl Tree<'_> {
    /// The button at `rect`, and the tree while it is open. Returns the step
    /// ordered there.
    fn show(self, ui: &mut Ui, rect: Rect, shelf: &Shelf) -> Option<String> {
        let building = Some(shelf.building);
        let is_open = *self.open == building;
        if tree_button(ui, rect, is_open) && self.live {
            *self.open = building.filter(|_| !is_open);
        }
        (self.live && *self.open == building)
            .then(|| tree::show(ui.ctx(), self.hud, shelf))
            .flatten()
    }
}

/// Tiles are as wide on every card as five of them and the Tree button fit
/// in a `menu` this wide: as many as the Library has lines.
fn tile_width(menu: f32) -> f32 {
    (menu - button_width(menu)) / 5.0 - GAP
}

fn button_width(menu: f32) -> f32 {
    (menu * 0.05).clamp(16.0, 30.0)
}

/// How much of a `menu` this wide a building with so many `lines` fills,
/// with a few words after its tiles or none.
pub(super) fn card_width(menu: f32, lines: usize, words: bool) -> f32 {
    let tile = tile_width(menu);
    if tile < STANDING {
        return menu;
    }
    let words = if words { NOTES_GAP + NOTES } else { 0.0 };
    (lines as f32 * (tile + GAP) + button_width(menu) + words).min(menu)
}

/// The whole card of a building that only researches. Returns the step
/// ordered.
pub(super) fn card(ui: &mut Ui, menu: f32, shelf: &Shelf, tree: Tree) -> Option<String> {
    let mut card = ui.available_rect_before_wrap();
    let tiles = menu_tiles(&shelf.lines);
    let mut width = tile_width(menu);
    if let Some(unlocked) = shelf.lines.iter().find_map(|line| match line.kind {
        Kind::Projects { unlocked } => Some(unlocked),
        _ => None,
    }) {
        let text = if unlocked {
            width = (menu - button_width(menu)) / tiles.len() as f32 - GAP;
            "Library projects  ·  Research in any order".to_owned()
        } else {
            let levels = shelf
                .lines
                .iter()
                .filter(|line| line.kind == Kind::Track)
                .flat_map(|line| &line.steps);
            let total = levels.clone().count();
            let done = levels.filter(|step| step.tile.done).count();
            format!("Projects  ·  Information Age + all four tracks  ·  {done}/{total}")
        };
        let label = one_line(ui.painter(), &text, 12.0, card.width(), palette::GOLD);
        let at = card.center_top() - vec2(label.size().x / 2., 0.);
        card.min.y += label.size().y + 3.;
        ui.painter().galley(at, label, palette::GOLD);
    }
    let (clicked, button, words) = if width < STANDING {
        let (clicked, button) = lying(ui, card, &tiles, true);
        // Beside the button in a row it doesn't fill, or else under it.
        let beside = Rect::from_min_max(button.right_top() + vec2(NOTES_GAP, 0.0), card.max);
        let under = card.with_min_y(button.bottom() + 6.0);
        let words = if beside.width() > 100.0 {
            beside
        } else {
            under
        };
        (clicked, button, words)
    } else {
        let clicked = standing(ui, card, &tiles, width);
        let tiles = tiles.len() as f32 * (width + GAP);
        let size = vec2(button_width(menu), card.height());
        let button = Rect::from_min_size(card.min + vec2(tiles, 0.0), size);
        (clicked, button, card.with_min_x(button.right() + NOTES_GAP))
    };
    floating::words(ui, words, shelf.notes, 12.5, palette::PARCHMENT_DIM);
    clicked.or(tree.show(ui, button, shelf))
}

/// Research beside a trainer's tiles, in a `menu` this wide. Returns the
/// step ordered.
pub(super) fn beside(
    ui: &mut Ui,
    side: Rect,
    menu: f32,
    shelf: &Shelf,
    tree: Tree,
) -> Option<String> {
    // With one step to a line the tiles show all there is.
    let button = shelf.has_tree().then(|| button_width(menu));
    let room = side.with_max_x(side.right() - button.map_or(0.0, |width| width + GAP));
    let tiles = menu_tiles(&shelf.lines);
    let count = tiles.len().max(1) as f32;
    let width = ((room.width() + GAP) / count - GAP).min(BESIDE);
    let (clicked, edge) = if width < STANDING {
        (lying(ui, room, &tiles, false).0, room.right())
    } else {
        let clicked = standing(ui, room, &tiles, width);
        (clicked, room.left() + count * (width + GAP) - GAP)
    };
    let ordered = button.and_then(|width| {
        let at = pos2(edge + GAP, side.top());
        let button = Rect::from_min_size(at, vec2(width, side.height()));
        tree.show(ui, button, shelf)
    });
    clicked.or(ordered)
}

/// When all tracks are done, their places go to the four independent
/// projects. Until then the age follows the next level of each track.
pub(super) fn menu_tiles(lines: &[Line]) -> Vec<(&Line, &Step)> {
    if let Some(row) = lines
        .iter()
        .find(|line| matches!(line.kind, Kind::Projects { unlocked: true }))
    {
        return row.steps.iter().map(|step| (row, step)).collect();
    }
    let ordinary = lines
        .iter()
        .filter(|line| !matches!(line.kind, Kind::Projects { .. } | Kind::Ages));
    let ages = lines.iter().filter(|line| line.kind == Kind::Ages);
    ordinary
        .chain(ages)
        .map(|line| (line, line.shown()))
        .collect()
}

/// A tall tile for each line, its picture over the words.
fn standing(ui: &mut Ui, area: Rect, tiles: &[(&Line, &Step)], width: f32) -> Option<String> {
    let words: Vec<Said> = tiles
        .iter()
        .map(|(line, step)| Said::new(ui, line, step, width, area.height()))
        .collect();
    // Every picture is as tall as the next.
    let below = words.iter().map(Said::height).fold(0.0, f32::max);
    let mut clicked = None;
    for (index, ((line, step), said)) in tiles.iter().zip(&words).enumerate() {
        let rect = Rect::from_min_size(
            area.min + vec2(index as f32 * (width + GAP), 0.0),
            vec2(width, area.height()),
        );
        let (hovered, ordered) = press(ui, rect, step);
        if ordered {
            clicked = Some(step.id.clone());
        }
        said.paint(ui, rect, line, step, hovered, below);
    }
    clicked
}

/// Everything on a standing tile besides its picture.
struct Said {
    heading: Option<Arc<Galley>>,
    name: Arc<Galley>,
    about: Option<Arc<Galley>>,
    foot: Foot,
    marks: bool,
}

/// How deep the strip over the picture is, and the line of marks at the foot
/// with the space around it.
const HEADING: f32 = 17.0;
const MARKS: f32 = 12.0;

impl Said {
    fn new(ui: &Ui, line: &Line, step: &Step, width: f32, height: f32) -> Self {
        let painter = ui.painter();
        let tile = &step.tile;
        let room = width - 2.0 * SIDES;
        let heading = line.heading(step).filter(|_| height >= 130.0).map(|text| {
            // The padlock's place stays free.
            let room = width - 2.0 * HEADING - 1.0;
            let mut size = 11.0;
            loop {
                let galley = theme::display_galley(ui, &text, size, 0.6, palette::GOLD);
                if galley.size().x <= room || size <= 7.0 {
                    return galley;
                }
                size -= 0.5;
            }
        });
        // A long name in a narrow tile takes two lines, or it would be cut.
        let ink = Color32::PLACEHOLDER;
        let mut name = one_line(painter, &tile.title, 14.0, room, ink);
        if name.elided {
            name = on_two_lines(painter, &tile.title, 11.0, room, ink);
        }
        let about = (height >= 150.0).then(|| {
            let quiet = palette::PARCHMENT_DIM.lerp_to_gamma(palette::PARCHMENT, 0.35);
            let at = |size: f32| {
                let font = FontId::proportional(size);
                let mut job = egui::text::LayoutJob::simple(tile.about.clone(), font, quiet, room);
                job.halign = egui::Align::Center;
                job.wrap.max_rows = 2;
                painter.layout_job(job)
            };
            // Smaller where that has room for all of it.
            let mut sizes = [11.5, 11.0, 10.5, 10.0, 9.5, 9.0].into_iter().map(at);
            sizes
                .find(|about| !about.elided)
                .unwrap_or_else(|| at(11.5))
        });
        Self {
            heading,
            name,
            about,
            foot: Foot::new(painter, tile, room, 13.0),
            marks: line.steps.len() > 1 && !matches!(line.kind, Kind::Projects { .. }),
        }
    }

    /// The words under the picture and the marks at the foot.
    fn height(&self) -> f32 {
        let about = self.about.as_ref().map_or(0.0, |about| about.size().y);
        let marks = if self.marks { MARKS } else { 4.0 };
        3.0 + self.name.size().y + about + 3.0 + self.foot.size().y + marks
    }

    fn paint(&self, ui: &Ui, rect: Rect, line: &Line, step: &Step, hovered: bool, below: f32) {
        let tile = &step.tile;
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 0.0, face(tile, hovered));
        let mut picture = rect.with_max_y(rect.bottom() - below);
        if let Some(heading) = &self.heading {
            picture.min.y += HEADING;
            let strip = rect.with_max_y(picture.top());
            painter.rect_filled(strip, 0.0, palette::INK_DEEP);
            let mut middle = strip.center();
            if let Some(badge) = Stand::of(tile).badge() {
                let at = strip.right_center() - vec2(HEADING / 2.0 + 1.0, 0.0);
                badge.glyph(&painter, at, 6.5);
                middle.x -= 4.0;
            }
            let at = middle - heading.size() / 2.0;
            painter.galley(at, heading.clone(), palette::GOLD);
        }
        paint_step(ui, picture, tile, hovered, self.heading.is_none());
        let middle = rect.center().x;
        let mut y = picture.bottom() + 3.0;
        let left = middle - self.name.rect.center().x;
        painter.galley(pos2(left, y), self.name.clone(), ink(tile, hovered));
        y += self.name.size().y;
        if let Some(about) = &self.about {
            let left = middle - about.rect.center().x;
            painter.galley(pos2(left, y), about.clone(), palette::PARCHMENT_DIM);
        }
        let marks = if self.marks { MARKS } else { 4.0 };
        let foot = pos2(
            middle - self.foot.size().x / 2.0,
            rect.bottom() - marks - self.foot.size().y,
        );
        self.foot.paint(&painter, foot);
        if self.marks {
            let strip = Rect::from_min_max(
                pos2(rect.left() + 6.0, rect.bottom() - 9.0),
                pos2(rect.right() - 6.0, rect.bottom() - 4.0),
            );
            paint_marks(&painter, strip, line);
        }
        paint_edge(ui, rect, tile, hovered);
    }
}

/// Where there is no room for standing tiles: each line's next step on a
/// tile lying on its side, two in a row where they fit. With a `spare`, one
/// more place than there are lines, and returned.
fn lying(ui: &mut Ui, area: Rect, tiles: &[(&Line, &Step)], spare: bool) -> (Option<String>, Rect) {
    let count = tiles.len() + usize::from(spare);
    let columns = if area.width() < 290.0 { 1 } else { 2 };
    let rows = count.div_ceil(columns).max(1) as f32;
    let size = (area.size() + vec2(GAP, GAP)) / vec2(columns as f32, rows) - vec2(GAP, GAP);
    let size = size.min(vec2(f32::INFINITY, 64.0));
    let cell = |index: usize| {
        let place = vec2((index % columns) as f32, (index / columns) as f32);
        Rect::from_min_size(area.min + place * (size + vec2(GAP, GAP)), size)
    };
    let mut clicked = None;
    for (index, (line, step)) in tiles.iter().enumerate() {
        let rect = cell(index);
        let (hovered, ordered) = press(ui, rect, step);
        if ordered {
            clicked = Some(step.id.clone());
        }
        paint_lying(ui, rect, line, step, hovered);
    }
    (clicked, cell(tiles.len()))
}

/// The picture, and beside it which step it is, its name, and what it costs
/// or waits for.
fn paint_lying(ui: &Ui, rect: Rect, line: &Line, step: &Step, hovered: bool) {
    let tile = &step.tile;
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, face(tile, hovered));
    let picture = rect.with_max_x(rect.left() + rect.height());
    paint_step(ui, picture, tile, hovered, true);
    let words = rect.with_min_x(picture.right() + 6.0).shrink(2.0);
    let room = rect.right() - SIDES - words.left();
    let ink = ink(tile, hovered);
    let name = one_line(&painter, &tile.title, 13.0, room, ink);
    const FOOT: f32 = 12.0;
    let foot = Foot::new(&painter, tile, room, FOOT);
    // A price on two lines takes the place of what is over the name, and on
    // the lowest tile has none itself: the tooltip says it.
    let left = words.height() + 1.0 - name.size().y - foot.size().y;
    let foot = Some(foot).filter(|_| left >= 0.0);
    let heading = line
        .heading(step)
        .map(|text| theme::display_galley(ui, &text, 8.5, 0.5, palette::GOLD));
    let above = heading.as_ref().map_or(0.0, |text| text.size().y - 2.0);
    let heading = heading.filter(|_| foot.is_some() && above <= left);
    let above = if heading.is_some() { above } else { 0.0 };
    // The marks, where nothing says which step it is: if there is room for
    // them under a price as well, or tiles side by side would differ.
    const BELOW: f32 = 6.0;
    let least = words.height() + 1.0 - name.size().y - cost::glyph(FOOT);
    let marks = line.steps.len() > 1
        && !matches!(line.kind, Kind::Projects { .. })
        && heading.is_none()
        && foot.is_some();
    let marks = marks && BELOW <= left.min(least);
    let below = if marks { BELOW } else { 0.0 };
    let foot_height = foot.as_ref().map_or(0.0, |foot| foot.size().y);
    let height = above + name.size().y + foot_height + below;
    let top = words.center().y - height / 2.0;
    if let Some(heading) = heading {
        painter.galley(pos2(words.left(), top), heading, palette::GOLD);
    }
    let middle = top + above + name.size().y;
    painter.galley(pos2(words.left(), top + above), name, ink);
    if let Some(foot) = foot {
        foot.paint(&painter, pos2(words.left(), middle));
    }
    if marks {
        let strip = Rect::from_min_max(
            pos2(words.left(), top + height - 3.0),
            pos2(words.right() - 4.0, top + height + 1.0),
        );
        paint_marks(&painter, strip, line);
    }
    paint_edge(ui, rect, tile, hovered);
}

/// A mark for each step of a line: full for what is done, an outline for
/// what is next, dark for what comes after.
fn paint_marks(painter: &Painter, strip: Rect, line: &Line) {
    let count = line.steps.len() as f32;
    let gap = 2.5;
    let width = (strip.width() + gap) / count - gap;
    let next = line.next().map(|step| step.level);
    for (index, step) in line.steps.iter().enumerate() {
        let left = strip.left() + index as f32 * (width + gap);
        let mark = strip.with_min_x(left).with_max_x(left + width);
        if step.tile.done {
            painter.rect_filled(mark, 0.0, line.hue);
            continue;
        }
        painter.rect_filled(mark, 0.0, palette::INK_DEEP);
        let edge = if next == Some(step.level) {
            let done = match Stand::of(&step.tile) {
                Stand::UnderWay(done) => done,
                Stand::Queued => 1.0,
                _ => 0.0,
            };
            let full = mark.with_max_x(mark.left() + mark.width() * done);
            painter.rect_filled(full, 0.0, palette::GOLD);
            palette::GOLD_BRIGHT
        } else {
            palette::GOLD_DIM.gamma_multiply(0.55)
        };
        painter.rect_stroke(mark, 0.0, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    }
}

/// The button after the tiles. Returns whether it was clicked.
fn tree_button(ui: &mut Ui, rect: Rect, open: bool) -> bool {
    let response = ui
        .interact(rect, ui.id().with("tree"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if open {
            "Close the tree (Esc)"
        } else {
            "Open the whole tree"
        });
    let painter = ui.painter();
    let fill = if response.hovered() {
        palette::BUTTON_HOVER
    } else if open {
        palette::CARD_SELECTED
    } else {
        palette::PLAQUE
    };
    painter.rect(
        rect,
        4.0,
        fill,
        Stroke::new(1.0, palette::GOLD_DIM),
        egui::StrokeKind::Inside,
    );
    // A chevron, a small tree of pictures and a word: one under the other,
    // or in a row where the button is wide.
    let wide = rect.width() > rect.height();
    let c = rect.center();
    let (chevron, grid, word) = if wide {
        (c - vec2(34.0, 0.0), c - vec2(12.0, 0.0), c + vec2(6.0, 0.0))
    } else {
        (c - vec2(0.0, 26.0), c, c + vec2(0.0, 22.0))
    };
    let pen = Stroke::new(1.6, palette::GOLD_BRIGHT);
    let tip = if open { 2.5 } else { -2.5 };
    for side in [-1.0, 1.0] {
        let end = chevron + vec2(5.0 * side, -tip);
        painter.line_segment([chevron + vec2(0.0, tip), end], pen);
    }
    // Small enough for a narrow button.
    let cell = (rect.width() * 0.17).clamp(3.0, 5.0);
    for row in 0..3 {
        for column in 0..3 {
            let at = grid + vec2(column as f32 - 1.0, row as f32 - 1.0) * (cell + 1.5);
            let square = Rect::from_center_size(at, vec2(cell, cell));
            painter.rect_filled(square, 0.0, palette::GOLD);
        }
    }
    if rect.width() >= 26.0 {
        let ink = palette::GOLD_BRIGHT;
        let label = one_line(painter, "Tree", if wide { 13.0 } else { 12.0 }, 40.0, ink);
        let along = if wide { 0.0 } else { label.size().x / 2.0 };
        painter.galley(word - vec2(along, label.size().y / 2.0), label, ink);
    }
    response.clicked()
}

#[cfg(test)]
mod tests;
