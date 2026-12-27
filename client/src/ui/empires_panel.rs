//! The empires in the match: a list at the bottom right, just above the
//! minimap, one row each on a band of its team colour: the empire, its age and
//! its score, with who plays it (or how it stands) beside the name.
//!
//! Opponents often start across the sea, out of sight; this is where the
//! player sees that they are there and how they are doing.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, Color32, FontId, Mesh, Rect, Stroke};
use shared::{AiDifficulty, PlayerId, PlayerStatus, WorldSnapshot};
use sim::systems::Strategy;
use sim::EmpireData;

use super::hud_bar::bar_layout;
use super::land_race::{self, Claim};
use super::score::Score;
use super::theme::{self, palette};
use crate::session::{MatchRoster, Seat, SeatKind, SimSession};
use crate::settings::Settings;

/// One row: wide enough for a long empire name, its note, age and score.
pub(super) const ROW: egui::Vec2 = egui::vec2(346.0, 22.0);
const ROW_GAP: f32 = 2.0;
const MIN_ROW_HEIGHT: f32 = 18.0;
/// The score's column, from the row's right edge.
const SCORE_WIDTH: f32 = 42.0;
/// The same once anybody has ten thousand points.
const LONG_SCORE_WIDTH: f32 = 52.0;
/// The age's column, left of the score: "VIII", and the pointer beside it.
const AGE_WIDTH: f32 = 36.0;
/// Keep the upper tip of the minimap clear.
const MAP_GAP: f32 = 12.0;

pub fn ui_empires_panel(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    roster: Res<MatchRoster>,
    empires: Res<EmpireData>,
    settings: Res<Settings>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    show(ctx, &session, &roster, &empires, &settings);
}

fn show(
    ctx: &egui::Context,
    session: &SimSession,
    roster: &MatchRoster,
    empires: &EmpireData,
    settings: &Settings,
) {
    // Alone on the map there is nothing to compare.
    if roster.seats.len() < 2 {
        return;
    }
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let screen = ctx.viewport_rect();
    let hud = bar_layout(screen, settings);
    let bottom = hud.minimap.top().min(hud.panel_top()) - MAP_GAP;
    let top = super::limits::below_column(ctx, screen.top() + super::top_bar::height(ctx) + 8.);
    let room = bottom - top;
    if room < MIN_ROW_HEIGHT {
        // A tip or open goals panel temporarily occupies the space.
        return;
    }

    // A bottom-pivoted Area offers its previous height to the scroller.
    // After a multiplayer tip closes, that can leave only the human rows
    // showing. Size and place the list from this frame's free space instead.
    let rows = roster.seats.len() as f32;
    let row_height = (room / rows).floor().clamp(MIN_ROW_HEIGHT, ROW.y);
    let gap = ((room - rows * row_height) / (rows - 1.))
        .floor()
        .clamp(0., ROW_GAP);
    let content_height = rows * row_height + (rows - 1.) * gap;
    let height = content_height.min(room);
    egui::Area::new(egui::Id::new("empires_panel"))
        .fixed_pos(pos2(screen.right() - ROW.x, bottom - height))
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_width(ROW.x);
            ui.set_height(height);
            let mut scroll = egui::ScrollArea::vertical();
            if content_height > room {
                // Make the remaining opponents discoverable even before hover.
                ui.spacing_mut().scroll.dormant_handle_opacity = 1.;
            } else {
                // Restore the first seats immediately if the player scrolled.
                scroll = scroll.vertical_scroll_offset(0.);
            }
            scroll.min_scrolled_height(MIN_ROW_HEIGHT).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = gap;
                ui.spacing_mut().interact_size.y = row_height;
                let victory = session.info.as_ref().map(|info| info.victory());
                let classic = victory == Some(shared::VictoryCondition::Classic);
                let territory = classic || victory == Some(shared::VictoryCondition::Territory);
                let wonder_race = victory == Some(shared::VictoryCondition::Wonders);
                let info = session.info.as_ref();
                let seats: Vec<_> = roster
                    .seats
                    .iter()
                    .map(|seat| {
                        let player = snapshot
                            .players
                            .iter()
                            .find(|player| player.id == seat.player);
                        let age = player
                            .and_then(|p| info?.tech_tree().get_age(&p.current_age.0))
                            .map_or(1, |age| age.order);
                        let score = player.map(|player| {
                            Score::of(
                                player,
                                &snapshot.entities,
                                |building| Some(info?.building_def(building)?.cost),
                                age,
                            )
                        });
                        (seat, player, age, score)
                    })
                    .collect();
                // One width for all, so that the ages stand in line.
                let score_width = score_width(seats.iter().filter_map(|(.., score)| *score));
                for (seat, player, age, score) in seats {
                    let standing = Standing {
                        status: player.map_or(PlayerStatus::Playing, |p| p.status),
                        land: player
                            .filter(|_| territory)
                            .map(|p| Claim::of(p, snapshot, session.tick_rate)),
                        classic: player
                            .filter(|_| classic)
                            .map(|p| (p.classic, snapshot.tick, session.tick_rate)),
                        wonders: (classic || wonder_race).then(|| {
                            info.map_or(0, |info| info.wonders_held(seat.player, snapshot))
                        }),
                    };
                    // The wonders it holds, finished.
                    let wonders: Vec<String> = snapshot
                        .entities
                        .iter()
                        .filter(|e| e.owner == Some(seat.player) && e.construction.is_none())
                        .filter_map(|e| match e.entity_type {
                            shared::EntityType::Building(kind) => info?.building_def(kind),
                            _ => None,
                        })
                        .filter(|def| def.is_wonder())
                        .map(|def| def.name.clone())
                        .collect();
                    let score = (score, score_width);
                    let style = || style_of(seat, roster, snapshot, session.seed, empires);
                    seat_row(ui, seat, score, age, &standing, &wonders, style);
                }
            });
        });
}

/// How the computer opponent in `seat` plays: the sim's own rule
/// ([`Strategy::of_opponents`]), asked with whom every opponent leads in
/// `world`.
fn style_of(
    seat: &Seat,
    roster: &MatchRoster,
    world: &WorldSnapshot,
    seed: u64,
    empires: &EmpireData,
) -> Strategy {
    let opponents: Vec<(PlayerId, AiDifficulty)> = roster
        .seats
        .iter()
        .filter_map(|seat| match seat.kind {
            SeatKind::Computer(level) => Some((seat.player, level)),
            _ => None,
        })
        .collect();
    let led = |id| world.players.iter().find(|p| p.id == id)?.ruler.as_ref();
    let rulers: Vec<_> = opponents.iter().map(|&(id, l)| (l, led(id))).collect();
    let styles = Strategy::of_opponents(&rulers, seed, empires);
    let at = opponents.iter().position(|(id, _)| *id == seat.player);
    at.map_or(Strategy::Balanced, |at| styles[at])
}

/// Whose empire a seat's is, and for a computer opponent how it plays.
fn whose(seat: &Seat, style: impl Fn() -> Strategy) -> String {
    match seat.kind {
        SeatKind::Human => "Your empire".to_owned(),
        SeatKind::Other => format!("{}'s empire", seat.name),
        SeatKind::Computer(difficulty) => match style() {
            Strategy::Balanced => {
                format!("Computer opponent, {}", difficulty.label().to_lowercase())
            }
            style => format!("{} AI · {}", difficulty.label(), style.label()),
        },
    }
}

/// How wide a column these scores need.
fn score_width(scores: impl Iterator<Item = Score>) -> f32 {
    match scores.map(|score| score.total()).max() {
        Some(10_000..) => LONG_SCORE_WIDTH,
        _ => SCORE_WIDTH,
    }
}

/// Who plays a seat, in a word or two.
fn role(seat: &Seat) -> String {
    match seat.kind {
        SeatKind::Human => "You".to_owned(),
        SeatKind::Other => seat.name.clone(),
        SeatKind::Computer(difficulty) => format!("{} AI", difficulty.label()),
    }
}

/// An age's number as a numeral: I, II, III, IV...
fn numeral(order: u32) -> String {
    const NUMERALS: [(u32, &str); 9] = [
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut left = order.max(1);
    let mut out = String::new();
    for (value, letters) in NUMERALS {
        while left >= value {
            out.push_str(letters);
            left -= value;
        }
    }
    out
}

/// How a player stands in the match.
struct Standing {
    status: PlayerStatus,
    /// How near they are to winning by land, in a territory match.
    land: Option<Claim>,
    /// The wonders they hold that count towards the win, in a match won by
    /// wonders.
    wonders: Option<u32>,
    /// Both clocks and the time of this snapshot, for the hover detail.
    classic: Option<(shared::ClassicClocks, u64, u32)>,
}

impl Standing {
    /// What goes beside the name besides who plays: out of the match, the
    /// winner, or how near the win they are: in a territory match the share
    /// of the settled land held (in gold once it is nearly enough), or the
    /// time left of their countdown; in a wonders match the wonders held of
    /// those it takes (in gold once one more wins).
    fn note(&self, role: String) -> (String, Color32) {
        match (self.status, self.land, self.wonders) {
            (PlayerStatus::Defeated, ..) => ("Defeated".to_owned(), palette::DANGER),
            (PlayerStatus::Draw, ..) => ("Draw".to_owned(), palette::PARCHMENT),
            (PlayerStatus::Won, ..) => ("Victor".to_owned(), palette::GOLD_BRIGHT),
            (PlayerStatus::Playing, Some(land), Some(held)) => (
                format!("{}% land · {held} wonders", land.share / 10),
                palette::GOLD_BRIGHT,
            ),
            (PlayerStatus::Playing, Some(land), _) => match land.left {
                Some(left) => (
                    format!("Wins in {}", land_race::clock(left)),
                    palette::GOLD_BRIGHT,
                ),
                None => (
                    format!("{role} · {}% settled", land.share / 10),
                    if land.close() {
                        palette::GOLD_BRIGHT
                    } else {
                        palette::PARCHMENT
                    },
                ),
            },
            (PlayerStatus::Playing, None, Some(wonders)) => (
                format!("{role} · {wonders}/{} wonders", shared::WONDERS_TO_WIN),
                if wonders + 1 >= shared::WONDERS_TO_WIN {
                    palette::GOLD_BRIGHT
                } else {
                    palette::PARCHMENT
                },
            ),
            (PlayerStatus::Playing, None, None) => (role, palette::PARCHMENT),
        }
    }
}

impl Standing {
    /// The same without who plays, for a row with no room for both.
    fn short_note(&self) -> Option<String> {
        match (self.status, self.land, self.wonders) {
            (PlayerStatus::Playing, Some(land), Some(held)) => {
                Some(format!("{}% · {held} W", land.share / 10))
            }
            (PlayerStatus::Playing, Some(land), _) if land.left.is_none() => {
                Some(format!("{}% settled", land.share / 10))
            }
            (PlayerStatus::Playing, None, Some(wonders)) => {
                Some(format!("{wonders}/{} wonders", shared::WONDERS_TO_WIN))
            }
            _ => None,
        }
    }
}

/// A band of `colour` across `rect`, strongest at the right edge and fading
/// out to nothing at the left.
fn paint_band(painter: &egui::Painter, rect: Rect, colour: Color32) {
    let strong = colour.gamma_multiply(0.85);
    let faint = Color32::TRANSPARENT;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), faint);
    mesh.colored_vertex(rect.right_top(), strong);
    mesh.colored_vertex(rect.right_bottom(), strong);
    mesh.colored_vertex(rect.left_bottom(), faint);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
    // A darker wash under the text so a light team colour stays readable.
    let mut shade = Mesh::default();
    let dark = Color32::from_black_alpha(110);
    let label = Color32::from_rgba_unmultiplied(7, 16, 26, 186);
    shade.colored_vertex(rect.left_top(), label);
    shade.colored_vertex(rect.right_top(), dark);
    shade.colored_vertex(rect.right_bottom(), dark);
    shade.colored_vertex(rect.left_bottom(), label);
    shade.add_triangle(0, 1, 2);
    shade.add_triangle(0, 2, 3);
    painter.add(shade);
}

/// Text with a one-pixel shadow, laid out from `anchor` by `align`; returns
/// where it went.
fn shadowed(
    ui: &egui::Ui,
    galley: std::sync::Arc<egui::Galley>,
    anchor: egui::Pos2,
    align: Align2,
    colour: Color32,
) -> Rect {
    let rect = align.anchor_size(anchor, galley.size());
    let painter = ui.painter();
    painter.galley_with_override_text_color(
        rect.min + vec2(1.0, 1.0),
        galley.clone(),
        Color32::from_black_alpha(200),
    );
    painter.galley(rect.min, galley, colour);
    rect
}

fn seat_row(
    ui: &mut egui::Ui,
    seat: &Seat,
    (score, score_width): (Option<Score>, f32),
    age: u32,
    standing: &Standing,
    wonders: &[String],
    style: impl Fn() -> Strategy,
) {
    let size = vec2(ROW.x, ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let y = rect.center().y;
    let human = seat.kind == SeatKind::Human;
    let out = standing.status == PlayerStatus::Defeated;
    let team = theme::team_color(Some(seat.player));
    paint_band(
        ui.painter(),
        rect,
        if out { team.gamma_multiply(0.4) } else { team },
    );

    let score_text = score.map_or_else(|| "-".to_owned(), |score| score.total().to_string());
    let right = rect.right() - 8.0;
    let galley = theme::display_galley(ui, &score_text, 13.5, 1.0, palette::PARCHMENT);
    shadowed(
        ui,
        galley,
        pos2(right, y),
        Align2::RIGHT_CENTER,
        palette::PARCHMENT,
    );
    let age_galley = theme::display_galley(ui, &numeral(age), 12.5, 1.0, palette::GOLD);
    shadowed(
        ui,
        age_galley,
        pos2(right - score_width, y),
        Align2::RIGHT_CENTER,
        palette::GOLD,
    );
    // A pointer in the team colour between the name and the age.
    let pointer = pos2(right - score_width - AGE_WIDTH + 2.0, y);
    theme::paint_diamond(ui.painter(), pointer, 5.0, palette::INK_DEEP);
    theme::paint_diamond(ui.painter(), pointer, 3.5, team);

    let name_colour = match (human, out) {
        (_, true) => palette::PARCHMENT_DIM,
        (true, false) => palette::GOLD_BRIGHT,
        (false, false) => palette::PARCHMENT,
    };
    let name_galley = theme::display_galley(ui, &seat.empire, 13.5, 1.5, name_colour);
    let name = shadowed(
        ui,
        name_galley,
        pos2(pointer.x - 10.0, y),
        Align2::RIGHT_CENTER,
        name_colour,
    );
    if out {
        // Struck through.
        ui.painter().line_segment(
            [
                pos2(name.left() - 1.0, name.center().y),
                pos2(name.right() + 1.0, name.center().y),
            ],
            Stroke::new(1.0_f32, palette::PARCHMENT_DIM),
        );
    }
    let (note, note_colour) = standing.note(role(seat));
    let lay_out = |note: String| {
        let font = FontId::proportional(11.0);
        ui.painter().layout_no_wrap(note, font, note_colour)
    };
    let mut note_galley = lay_out(note);
    if note_galley.size().x > name.left() - 8.0 - rect.left() {
        if let Some(short) = standing.short_note() {
            note_galley = lay_out(short);
        }
    }
    shadowed(
        ui,
        note_galley,
        pos2(name.left() - 8.0, y + 1.0),
        Align2::RIGHT_CENTER,
        note_colour,
    );

    response.on_hover_ui(|ui| {
        super::tooltip::heading(ui, &seat.empire, None);
        if !seat.leader.is_empty() {
            super::tooltip::line(ui, &format!("Led by {}", seat.leader), palette::PARCHMENT);
        }
        ui.label(
            egui::RichText::new(whose(seat, style))
                .color(palette::PARCHMENT_DIM)
                .size(11.5),
        );
        if let Some(land) = standing
            .land
            .filter(|_| standing.status == PlayerStatus::Playing)
        {
            for line in land.needs() {
                super::tooltip::line(ui, &line, palette::GOLD);
            }
        }
        if let Some((clocks, tick, rate)) = standing.classic {
            if standing.status == PlayerStatus::Playing {
                let land = land_race::progress(clocks.land, tick, rate);
                let wonders = land_race::progress(clocks.wonders, tick, rate);
                super::tooltip::line(
                    ui,
                    &format!("Land · {land} · From minute 20"),
                    palette::GOLD,
                );
                super::tooltip::line(
                    ui,
                    &format!("Wonders · {wonders} · Lead by 3"),
                    palette::GOLD,
                );
            }
        }
        if !wonders.is_empty() {
            ui.label(
                egui::RichText::new(format!("Wonders: {}", wonders.join(", ")))
                    .color(palette::GOLD)
                    .size(12.0),
            );
        }
        if let Some(score) = score {
            ui.add_space(4.0);
            egui::Grid::new("score_parts")
                .num_columns(2)
                .spacing(vec2(16.0, 2.0))
                .show(ui, |ui| {
                    for (name, points) in score.parts() {
                        ui.label(
                            egui::RichText::new(name)
                                .color(palette::PARCHMENT)
                                .size(12.0),
                        );
                        ui.label(
                            egui::RichText::new(points.to_string())
                                .color(palette::PARCHMENT)
                                .size(12.0),
                        );
                        ui.end_row();
                    }
                    ui.label(
                        egui::RichText::new("Score")
                            .color(palette::GOLD_BRIGHT)
                            .strong(),
                    );
                    ui.label(
                        egui::RichText::new(score.total().to_string())
                            .color(palette::GOLD_BRIGHT)
                            .strong(),
                    );
                    ui.end_row();
                });
        }
        ui.allocate_space(vec2(0.0, 0.0));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplayer_standings_expand_again_when_a_tip_closes() {
        use crate::{
            settings::HudLayout,
            ui::{limits, top_bar},
        };
        use egui::{Event, MouseWheelUnit, TouchPhase};
        use shared::SkirmishSetup;

        let setup = SkirmishSetup {
            extra_humans: 1,
            ai_opponents: 6,
            difficulty: AiDifficulty::Hard,
            ..default()
        };
        let humans = [1, 2].map(|id| protocol::SeatInfo {
            player: PlayerId(id),
            name: format!("Player {id}"),
            choice: default(),
            connected: true,
        });
        let empires = sim::load_empire_data();
        let roster = MatchRoster::multiplayer(&humans, PlayerId(2), &setup, 7, &empires);
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.players = roster
            .seats
            .iter()
            .map(|s| crate::dev_capture::scene_player(s.player, "ancient_age"))
            .collect();
        let mut session = SimSession::default();
        session.remote = true;
        session.player = PlayerId(2);
        session.keyframe(snapshot);

        for hud_layout in [HudLayout::Crown, HudLayout::Classic] {
            let settings = Settings {
                hud_layout,
                ..default()
            };
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 450.));
            let hud = bar_layout(screen, &settings);
            let bottom = hud.minimap.top().min(hud.panel_top()) - MAP_GAP;
            let ctx = egui::Context::default();
            let frame = |tip, events| {
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..default()
                });
                limits::start_column(&ctx, top_bar::height(&ctx));
                if tip {
                    // The tip leaves room for exactly the two human seats.
                    limits::column_reaches(&ctx, bottom - 8. - 2. * MIN_ROW_HEIGHT);
                }
                show(&ctx, &session, &roster, &empires, &settings);
                let output = ctx.end_pass();
                let mut roles = vec![];
                for shape in &output.shapes {
                    if let egui::Shape::Text(t) = &shape.shape {
                        let bounds = t.galley.rect.translate(t.pos.to_vec2());
                        let text = t.galley.text();
                        if t.override_text_color.is_none()
                            && matches!(text, "You" | "Player 1" | "Hard AI")
                            && shape.clip_rect.contains_rect(bounds)
                        {
                            assert!(screen.contains_rect(bounds) && bounds.bottom() <= bottom);
                            roles.push(text.to_owned());
                        }
                    }
                }
                output.drop_without_applying_deltas();
                roles
            };

            frame(true, vec![]);
            assert_eq!(frame(true, vec![]), ["Player 1", "You"]);
            // Even while the tip is open the other seats are reachable.
            frame(
                true,
                vec![
                    Event::PointerMoved(pos2(screen.right() - 80., bottom - 10.)),
                    Event::MouseWheel {
                        unit: MouseWheelUnit::Point,
                        delta: vec2(0., -400.),
                        phase: TouchPhase::Move,
                        modifiers: default(),
                    },
                ],
            );
            for _ in 0..20 {
                frame(true, vec![]);
            }
            assert_eq!(frame(true, vec![]), ["Hard AI", "Hard AI"]);
            let all = frame(false, vec![]);
            assert_eq!(all.len(), 8);
            assert_eq!(all[..2], ["Player 1", "You"]);
            assert!(all[2..].iter().all(|role| role == "Hard AI"));
        }
    }

    /// Every empire, in the first age and in the longest-numbered, with few
    /// points and with many, and with everything there is to say beside it.
    #[test]
    fn nothing_in_a_row_runs_into_the_next() {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::fonts());
        let data = sim::load_empire_data();
        let points = |n| Score {
            buildings: n,
            ..default()
        };
        let standing = |land, wonders| Standing {
            classic: None,
            status: PlayerStatus::Playing,
            land,
            wonders,
        };
        let land = Claim {
            share: 588,
            cities: 9,
            left: None,
        };
        for empire in data.empires.values() {
            for (age, score) in [(1, 88), (8, 9_888), (8, 28_888), (8, 88_888)] {
                for race in [
                    standing(None, None),
                    standing(Some(land), None),
                    standing(None, Some(2)),
                ] {
                    let seat = Seat {
                        player: PlayerId(2),
                        kind: SeatKind::Computer(AiDifficulty::Medium),
                        name: String::new(),
                        empire: empire.name.clone(),
                        empire_id: None,
                        leader: String::new(),
                        culture: shared::Culture::default(),
                    };
                    let mut row = Rect::NOTHING;
                    let mut frame = || {
                        ctx.begin_pass(egui::RawInput::default());
                        egui::Area::new("row".into())
                            .fixed_pos(egui::Pos2::ZERO)
                            .show(&ctx, |ui| {
                                ui.set_width(ROW.x);
                                row = Rect::from_min_size(ui.cursor().min, ROW);
                                let score = points(score);
                                let width = score_width([score].into_iter());
                                let style = || Strategy::Balanced;
                                let score = (Some(score), width);
                                seat_row(ui, &seat, score, age, &race, &[], style);
                            });
                        ctx.end_pass()
                    };
                    // An area new to egui is only measured in its first pass.
                    frame().drop_without_applying_deltas();
                    let output = frame();
                    let mut texts: Vec<(Rect, String)> = (output.shapes.iter())
                        .filter_map(|shape| match &shape.shape {
                            egui::Shape::Text(t) if t.override_text_color.is_none() => {
                                let at = t.galley.rect.translate(t.pos.to_vec2());
                                Some((at, t.galley.text().to_owned()))
                            }
                            _ => None,
                        })
                        .collect();
                    output.drop_without_applying_deltas();
                    texts.sort_by(|a, b| a.0.left().total_cmp(&b.0.left()));
                    assert_eq!(texts.len(), 4, "{texts:?}");
                    assert!(texts[0].0.left() >= row.left(), "{texts:?}");
                    for pair in texts.windows(2) {
                        let gap = pair[1].0.left() - pair[0].0.right();
                        // The pointer is between the name and the age.
                        let least = if pair[1].1 == numeral(age) { 14. } else { 4. };
                        assert!(gap >= least, "{gap} in {pair:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_panel_says_the_style_the_sim_has_an_opponent_play() {
        use shared::SkirmishSetup;
        let empires = sim::load_empire_data();
        let mut up_to_the_seed = false;
        for (seed, level) in [
            (0, AiDifficulty::Hard),
            (4, AiDifficulty::Medium),
            (16, AiDifficulty::Hard),
            (25, AiDifficulty::Medium),
            (7, AiDifficulty::Easy),
        ] {
            let setup = SkirmishSetup::against_ai(6, level);
            let mut session = SimSession::default();
            session.start_skirmish(20, seed, &setup);
            let roster = MatchRoster::build(&setup, seed, &empires);
            let world = session.current.as_ref().expect("a snapshot");
            let sim = session.runtime.as_ref().expect("a sim");
            for seat in &roster.seats[1..] {
                let plays = sim.ai_profile(seat.player).expect("a computer").strategy;
                let style = |seed| style_of(seat, &roster, world, seed, &empires);
                assert_eq!(style(seed), plays, "player {}", seat.player.0);
                // Where styles can be shared out as well in another way,
                // only the match's own seed says which it is.
                up_to_the_seed |= style(seed + 1) != plays;
                let line = match level {
                    AiDifficulty::Easy => "Computer opponent, easy".to_owned(),
                    _ => format!("{} AI · {}", level.label(), plays.label()),
                };
                assert_eq!(whose(seat, || style(seed)), line);
            }
            let me = &roster.seats[0];
            assert_eq!(
                whose(me, || unreachable!("a human has none")),
                "Your empire"
            );
        }
        assert!(up_to_the_seed, "no match here where the seed decides");
    }

    #[test]
    fn roles_name_the_player_and_the_difficulty() {
        let mut seat = Seat {
            player: PlayerId::PLAYER_1,
            kind: SeatKind::Human,
            name: "Ada".to_owned(),
            empire: "Romans".to_owned(),
            empire_id: None,
            leader: String::new(),
            culture: shared::Culture::default(),
        };
        assert_eq!(role(&seat), "You");
        seat.kind = SeatKind::Other;
        assert_eq!(role(&seat), "Ada");
        seat.kind = SeatKind::Computer(AiDifficulty::Hard);
        assert_eq!(role(&seat), "Hard AI");
    }

    #[test]
    fn ages_are_numbered_in_numerals() {
        let numerals: Vec<String> = [1, 2, 3, 4, 5, 9, 14].into_iter().map(numeral).collect();
        assert_eq!(numerals, ["I", "II", "III", "IV", "V", "IX", "XIV"]);
        // An age without an order still reads as the first.
        assert_eq!(numeral(0), "I");
    }

    #[test]
    fn standing_shows_the_fallen_the_victor_and_the_land() {
        let claim = |share, cities, left| Claim {
            share,
            cities,
            left,
        };
        let playing = |land| Standing {
            classic: None,
            status: PlayerStatus::Playing,
            land,
            wonders: None,
        };
        assert_eq!(playing(None).note("You".into()).0, "You");
        let (note, colour) = playing(Some(claim(347, 2, None))).note("You".into());
        assert_eq!((&*note, colour), ("You · 34% settled", palette::PARCHMENT));
        let short = playing(Some(claim(347, 2, None))).short_note();
        assert_eq!(short.as_deref(), Some("34% settled"));
        assert_eq!(playing(None).short_note(), None);
        // Close to it, and then with the time running.
        let enough = shared::TERRITORY_CITIES;
        let (note, colour) = playing(Some(claim(588, enough, None))).note("Hard AI".into());
        assert_eq!(
            (&*note, colour),
            ("Hard AI · 58% settled", palette::GOLD_BRIGHT)
        );
        let (note, colour) = playing(Some(claim(612, enough, Some(161)))).note("Hard AI".into());
        assert_eq!((&*note, colour), ("Wins in 2:41", palette::GOLD_BRIGHT));
        let out = Standing {
            classic: None,
            status: PlayerStatus::Defeated,
            land: Some(claim(0, 0, None)),
            wonders: None,
        };
        assert_eq!(out.note("Hard AI".into()).0, "Defeated");
    }

    #[test]
    fn standing_counts_wonders_in_a_wonders_match() {
        let holding = |wonders, status| Standing {
            classic: None,
            status,
            land: None,
            wonders: Some(wonders),
        };
        let enough = shared::WONDERS_TO_WIN;
        let (note, colour) = holding(2, PlayerStatus::Playing).note("You".into());
        assert_eq!(note, format!("You · 2/{enough} wonders"));
        assert_eq!(colour, palette::PARCHMENT);
        let short = holding(2, PlayerStatus::Playing).short_note();
        assert_eq!(short, Some(format!("2/{enough} wonders")));
        // One short of the win stands out.
        let (note, colour) = holding(enough - 1, PlayerStatus::Playing).note("Hard AI".into());
        assert_eq!(note, format!("Hard AI · {}/{enough} wonders", enough - 1));
        assert_eq!(colour, palette::GOLD_BRIGHT);
        // The match over, how it stands says more than the count.
        assert_eq!(
            holding(enough, PlayerStatus::Won).note("You".into()).0,
            "Victor"
        );
        assert_eq!(
            holding(1, PlayerStatus::Defeated).note("You".into()).0,
            "Defeated"
        );
    }
}
