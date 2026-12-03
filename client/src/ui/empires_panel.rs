//! The empires in the match: a compact list at the top right, each in its
//! team colour with who plays it and its score.
//!
//! Opponents often start across the sea, out of sight; this is where the
//! player sees that they are there and how they are doing.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, Color32, FontId, Stroke};
use shared::PlayerStatus;

use super::score::Score;
use super::theme::{self, palette};
use crate::session::{MatchRoster, Seat, SeatKind, SimSession};

const ROW: egui::Vec2 = egui::vec2(252.0, 22.0);
/// Right edge of the "who plays it" column, measured from the row's right.
const SCORE_COLUMN: f32 = 40.0;

pub fn ui_empires_panel(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    roster: Res<MatchRoster>,
    settings: Res<crate::settings::Settings>,
) {
    // Alone on the map there is nothing to compare.
    if roster.seats.len() < 2 {
        return;
    }
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    egui::Area::new(egui::Id::new("empires_panel"))
        // Top right; below the debug window's title bar when that is shown.
        .anchor(
            Align2::RIGHT_TOP,
            [-10.0, if settings.show_debug { 46.0 } else { 10.0 }],
        )
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                header(ui);
                let territory = session
                    .info
                    .as_ref()
                    .is_some_and(|info| info.victory() == shared::VictoryCondition::Territory);
                for seat in &roster.seats {
                    let player = snapshot
                        .players
                        .iter()
                        .find(|player| player.id == seat.player);
                    let standing = Standing {
                        status: player.map_or(PlayerStatus::Playing, |p| p.status),
                        land: territory.then(|| player.map_or(0, |p| p.land_share)),
                    };
                    let score = player.map(|player| {
                        let info = session.info.as_ref();
                        let age = info
                            .and_then(|r| r.tech_tree().get_age(&player.current_age.0))
                            .map_or(1, |age| age.order);
                        Score::of(
                            player,
                            &snapshot.entities,
                            |building| Some(info?.building_def(building)?.cost),
                            age,
                        )
                    });
                    seat_row(ui, seat, score, standing);
                }
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
        });
}

fn header(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(ROW, egui::Sense::hover());
    let title = theme::display_galley(ui, "Empires", 13.0, 1.5, palette::GOLD);
    let painter = ui.painter();
    painter.galley(
        pos2(rect.left(), rect.center().y - title.size().y / 2.0),
        title,
        palette::GOLD,
    );
    painter.text(
        pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        "Score",
        FontId::proportional(11.0),
        palette::PARCHMENT_DIM,
    );
}

/// Who plays a seat, in a word or two.
fn role(seat: &Seat) -> String {
    match seat.kind {
        SeatKind::Human => "You".to_owned(),
        SeatKind::Other => seat.name.clone(),
        SeatKind::Computer(difficulty) => format!("{} AI", difficulty.label()),
    }
}

/// How a player stands in the match.
struct Standing {
    status: PlayerStatus,
    /// Their share of the land, in thousandths, in a territory match.
    land: Option<u32>,
}

impl Standing {
    /// What goes in the role column besides who plays: out of the match,
    /// the winner, or (in a territory match) the share of the land held.
    fn note(&self, role: String) -> (String, Color32) {
        match (self.status, self.land) {
            (PlayerStatus::Defeated, _) => ("Defeated".to_owned(), palette::DANGER),
            (PlayerStatus::Won, _) => ("Victor".to_owned(), palette::GOLD_BRIGHT),
            (PlayerStatus::Playing, Some(land)) => (
                format!("{role} · {}% land", land / 10),
                palette::PARCHMENT_DIM,
            ),
            (PlayerStatus::Playing, None) => (role, palette::PARCHMENT_DIM),
        }
    }
}

fn seat_row(ui: &mut egui::Ui, seat: &Seat, score: Option<Score>, standing: Standing) {
    let (rect, response) = ui.allocate_exact_size(ROW, egui::Sense::hover());
    let painter = ui.painter();
    let y = rect.center().y;
    let human = seat.kind == SeatKind::Human;
    let out = standing.status == PlayerStatus::Defeated;

    let swatch = pos2(rect.left() + 6.0, y);
    theme::paint_diamond(painter, swatch, 6.0, palette::INK_DEEP);
    theme::paint_diamond(painter, swatch, 4.5, theme::team_color(Some(seat.player)));

    let name_colour = match (human, out) {
        (_, true) => palette::PARCHMENT_DIM,
        (true, false) => palette::GOLD_BRIGHT,
        (false, false) => palette::PARCHMENT,
    };
    let name = painter.text(
        pos2(rect.left() + 20.0, y),
        Align2::LEFT_CENTER,
        &seat.empire,
        FontId::proportional(13.0),
        name_colour,
    );
    if out {
        // Struck through.
        painter.line_segment(
            [
                pos2(name.left() - 1.0, name.center().y),
                pos2(name.right() + 1.0, name.center().y),
            ],
            Stroke::new(1.0, palette::PARCHMENT_DIM),
        );
    }
    let (note, note_colour) = standing.note(role(seat));
    painter.text(
        pos2(rect.right() - SCORE_COLUMN, y),
        Align2::RIGHT_CENTER,
        note,
        FontId::proportional(11.0),
        note_colour,
    );
    painter.text(
        pos2(rect.right(), y),
        Align2::RIGHT_CENTER,
        score.map_or_else(|| "-".to_owned(), |score| score.total().to_string()),
        FontId::proportional(13.0),
        palette::PARCHMENT,
    );

    response.on_hover_ui(|ui| {
        ui.label(
            egui::RichText::new(&seat.empire)
                .color(palette::GOLD_BRIGHT)
                .strong(),
        );
        if !seat.leader.is_empty() {
            ui.label(
                egui::RichText::new(format!("Led by {}", seat.leader)).color(palette::PARCHMENT),
            );
        }
        let who = match seat.kind {
            SeatKind::Human => "Your empire".to_owned(),
            SeatKind::Other => format!("{}'s empire", seat.name),
            SeatKind::Computer(difficulty) => {
                format!("Computer opponent, {}", difficulty.label().to_lowercase())
            }
        };
        ui.label(
            egui::RichText::new(who)
                .color(palette::PARCHMENT_DIM)
                .size(11.5),
        );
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
    use shared::{AiDifficulty, PlayerId};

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
    fn standing_shows_the_fallen_the_victor_and_the_land() {
        let playing = |land| Standing {
            status: PlayerStatus::Playing,
            land,
        };
        assert_eq!(playing(None).note("You".into()).0, "You");
        assert_eq!(playing(Some(347)).note("You".into()).0, "You · 34% land");
        let out = Standing {
            status: PlayerStatus::Defeated,
            land: Some(0),
        };
        assert_eq!(out.note("Hard AI".into()).0, "Defeated");
    }
}
