//! Match settings UI
//!
//! The last setup step: the map, how many computer opponents to face, and
//! how hard they play.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, FontId};
use std::collections::HashMap;

use shared::{AiDifficulty, Biome, GameMap, MapKind, Terrain, VictoryCondition, MAX_AI_OPPONENTS};

use super::theme::{self, palette};
use crate::game_state::{GameSetupData, GameState, SetupState};
use crate::render::{match_colors, TEAM_NAMES, TEAM_RGB};
use sim::EmpireData;

const CHIP_SIZE: egui::Vec2 = egui::vec2(54.0, 54.0);
const CHIP_GAP: f32 = 10.0;
const SWATCH_SIZE: egui::Vec2 = egui::vec2(46.0, 46.0);
const CARD_SIZE: egui::Vec2 = egui::vec2(210.0, 118.0);
const CARD_GAP: f32 = 20.0;
const MAP_CARD_SIZE: egui::Vec2 = egui::vec2(210.0, 196.0);
/// Side of a map preview's diamond, corner to corner, in points.
const PREVIEW_SIZE: f32 = 104.0;
/// Map tiles per preview texel.
const PREVIEW_STRIDE: i32 = 4;

/// A map's preview: its picture, its starts, and its half-extent in tiles.
type Preview = (egui::TextureHandle, Vec<(f32, f32)>, f32);
/// Previews by match seed, map and player count.
type Previews = HashMap<(u64, MapKind, u8), Preview>;
/// Width of the widest row (the difficulty cards), which sets the window's.
const CONTENT_WIDTH: f32 = 3.0 * CARD_SIZE.x + 2.0 * CARD_GAP;
/// Space between the victory cards: there are more of them than fit the
/// row at full width, so they are narrower and closer together.
const VICTORY_GAP: f32 = 14.0;
/// A card of the requirements switch: lower than a [`CARD_SIZE`] card, with
/// no pips to make room for.
const SWITCH_SIZE: egui::Vec2 = egui::vec2(CARD_SIZE.x, 86.0);
/// The requirements switch: the setting, its name and what it means.
const REQUIREMENTS: [(bool, &str, &str); 2] = [
    (
        true,
        "On",
        "Some wonders and buildings ask for others first, or an army",
    ),
    (
        false,
        "Off",
        "Nothing asks for more than its age, research and price",
    ),
];
/// The goals switch: the setting, its name and what it means.
const GOALS: [(bool, &str, &str); 2] = [
    (
        true,
        "On",
        "Reaching goals (three cities, a trade road) pays rewards",
    ),
    (false, "Off", "No goals and no rewards"),
];

/// The size of each of `count` cards sharing one row of the window with
/// `gap` between them: a full card where they fit, narrower where not.
fn row_card_size(count: usize, gap: f32) -> egui::Vec2 {
    let count = count.max(1) as f32;
    let width = (CONTENT_WIDTH - (count - 1.0) * gap) / count;
    vec2(width.min(CARD_SIZE.x), CARD_SIZE.y)
}

pub fn ui_match_settings(
    mut contexts: EguiContexts,
    mut next_game_state: ResMut<NextState<GameState>>,
    mut next_setup_state: ResMut<NextState<SetupState>>,
    mut setup_data: ResMut<GameSetupData>,
    empire_data: Res<EmpireData>,
    current_setup_state: Option<Res<State<SetupState>>>,
    mut previews: Local<Previews>,
) {
    // Only show in the MatchSettings sub-state.
    match &current_setup_state {
        Some(state) if *state.get() == SetupState::MatchSettings => {}
        _ => return,
    }

    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    theme::paint_atlas_backdrop(ctx);

    let empire = setup_data
        .selected_empire
        .as_ref()
        .and_then(|id| empire_data.get_empire(id))
        .map_or_else(
            || "your empire".to_owned(),
            |empire| format!("the {}", empire.name),
        );

    let screen_height = ctx.viewport_rect().height();
    let window = egui::Window::new("Choose Your Rivals")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .title_bar(false)
        .frame(theme::window_frame())
        .show(ctx, |ui| {
            ui.set_width(CONTENT_WIDTH);
            ui.vertical_centered(|ui| {
                theme::paint_heading(
                    ui,
                    "Choose Your Rivals",
                    &format!("Who stands against {empire}, and where?"),
                );
                ui.add_space(18.0);

                // The choices scroll when the window is short; the heading
                // and the buttons stay put.
                egui::ScrollArea::vertical()
                    .max_height((screen_height - 250.0).max(160.0))
                    .show(ui, |ui| {
                        ui.set_width(CONTENT_WIDTH);
                        choices(ui, &mut setup_data, &mut previews);
                    });

                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    if theme::atlas_button(ui, "Back", vec2(140.0, 42.0), true).clicked() {
                        next_setup_state.set(SetupState::LeaderSelect);
                    }
                    ui.add_space((ui.available_width() - 200.0).max(0.0));
                    let ready = setup_data.is_ready();
                    let start =
                        theme::atlas_button_primary(ui, "Start Game", vec2(200.0, 46.0), ready);
                    if start.clicked() {
                        next_game_state.set(GameState::InGame);
                    } else if !ready {
                        start.on_hover_text("Select an empire and a leader first");
                    }
                });
            });
        });

    if let Some(window) = window {
        theme::paint_plaque_ornaments(
            &ctx.layer_painter(window.response.layer_id),
            window.response.rect,
        );
    }
}

/// Everything to choose: colour, map, opponents, difficulty, victory,
/// whether wonders have requirements and whether the match has goals.
fn choices(ui: &mut egui::Ui, setup_data: &mut GameSetupData, previews: &mut Previews) {
    ui.vertical_centered(|ui| {
        section_label(ui, "Your Colour");
        ui.add_space(10.0);
        let swatches = TEAM_RGB.len() as f32;
        centred_row(
            ui,
            swatches * SWATCH_SIZE.x + (swatches - 1.0) * CHIP_GAP,
            CHIP_GAP,
            |ui| {
                for color in 0..TEAM_RGB.len() as u8 {
                    if color_swatch(ui, color, setup_data.color == color).clicked() {
                        setup_data.color = color;
                    }
                }
            },
        );
        ui.add_space(22.0);

        section_label(ui, "Map");
        ui.add_space(12.0);
        let players = setup_data.ai_opponents.min(MAX_AI_OPPONENTS) + 1;
        let colors = match_colors(setup_data.color);
        centred_row(ui, CONTENT_WIDTH, CARD_GAP, |ui| {
            for kind in MapKind::CHOICES {
                let preview = preview_texture(ui.ctx(), previews, setup_data.seed, kind, players);
                let selected = setup_data.map == kind;
                if map_card(ui, kind, &preview, &colors, selected).clicked() {
                    setup_data.map = kind;
                }
            }
        });
        ui.add_space(22.0);

        section_label(ui, "Computer Opponents");
        ui.add_space(12.0);
        let chips = f32::from(MAX_AI_OPPONENTS + 1);
        centred_row(
            ui,
            chips * CHIP_SIZE.x + (chips - 1.0) * CHIP_GAP,
            CHIP_GAP,
            |ui| {
                for count in 0..=MAX_AI_OPPONENTS {
                    let selected = setup_data.ai_opponents == count;
                    if count_chip(ui, count, selected).clicked() {
                        setup_data.ai_opponents = count;
                    }
                }
            },
        );
        ui.add_space(10.0);
        caption(ui, &opponents_caption(setup_data.ai_opponents));
        ui.add_space(22.0);

        section_label(ui, "Difficulty");
        ui.add_space(12.0);
        let has_opponents = setup_data.ai_opponents > 0;
        centred_row(ui, CONTENT_WIDTH, CARD_GAP, |ui| {
            for difficulty in AiDifficulty::ALL {
                let selected = setup_data.difficulty == difficulty;
                if difficulty_card(ui, difficulty, selected, has_opponents).clicked() {
                    setup_data.difficulty = difficulty;
                }
            }
        });
        ui.add_space(10.0);
        caption(
            ui,
            if has_opponents {
                "Every opponent plays at this level, by the same rules as you"
            } else {
                "Difficulty applies once there is an opponent to face"
            },
        );
        ui.add_space(22.0);

        section_label(ui, "Victory");
        ui.add_space(12.0);
        let ways = VictoryCondition::ALL.len();
        let card = row_card_size(ways, VICTORY_GAP);
        let row = ways as f32 * card.x + (ways as f32 - 1.0) * VICTORY_GAP;
        centred_row(ui, row, VICTORY_GAP, |ui| {
            for victory in VictoryCondition::ALL {
                if victory_card(ui, victory, card, setup_data.victory == victory).clicked() {
                    setup_data.victory = victory;
                }
            }
        });
        ui.add_space(10.0);
        caption(
            ui,
            "A city brought to nothing is taken, and settles in for a minute: \
             until then its owner can take it back",
        );
        ui.add_space(22.0);

        section_label(ui, "Building Requirements");
        ui.add_space(12.0);
        centred_row(ui, 2.0 * SWITCH_SIZE.x + CARD_GAP, CARD_GAP, |ui| {
            for (on, label, describe) in REQUIREMENTS {
                let selected = setup_data.requirements == on;
                if choice_card(ui, SWITCH_SIZE, label, describe, None, selected, true).clicked() {
                    setup_data.requirements = on;
                }
            }
        });
        ui.add_space(10.0);
        caption(
            ui,
            "A building's tile on the build menu lists what it asks for, and how far along you are",
        );
        ui.add_space(22.0);

        section_label(ui, "Goals");
        ui.add_space(12.0);
        centred_row(ui, 2.0 * SWITCH_SIZE.x + CARD_GAP, CARD_GAP, |ui| {
            for (on, label, describe) in GOALS {
                let selected = setup_data.goals == on;
                if choice_card(ui, SWITCH_SIZE, label, describe, None, selected, true).clicked() {
                    setup_data.goals = on;
                }
            }
        });
        ui.add_space(10.0);
        caption(
            ui,
            "Some goals go only to the first to reach them. The Goals panel (G) lists them all",
        );
        ui.add_space(6.0);
    });
}

/// A swatch of one team colour; the chosen one is ringed in gold.
fn color_swatch(ui: &mut egui::Ui, color: u8, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(SWATCH_SIZE, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        theme::paint_card(painter, rect, response.hovered(), selected);
        let [r, g, b] = TEAM_RGB[usize::from(color)];
        let fill = egui::Color32::from_rgb(r, g, b);
        let swatch = rect.shrink(9.0);
        painter.rect_filled(swatch, 3.0, fill);
        painter.rect_stroke(
            swatch,
            3.0,
            egui::Stroke::new(1.0_f32, palette::INK_DEEP),
            egui::StrokeKind::Outside,
        );
    }
    response
        .on_hover_text(TEAM_NAMES[usize::from(color)])
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What the chosen number of opponents means, in a sentence.
fn opponents_caption(count: u8) -> String {
    match count {
        0 => "No rivals: the map is yours alone".to_owned(),
        1 => "You will face 1 rival empire".to_owned(),
        n => format!("You will face {n} rival empires"),
    }
}

/// Lay out a row of fixed-size widgets centred in the available width.
fn centred_row(ui: &mut egui::Ui, row_width: f32, gap: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        // The leading space is an item too, so take its gap back off.
        let lead = (ui.available_width() - row_width) / 2.0 - gap;
        if lead > 0.0 {
            ui.add_space(lead);
        }
        add(ui);
    });
}

fn section_label(ui: &mut egui::Ui, text: &str) {
    let galley = theme::display_galley(ui, text, 17.0, 2.0, palette::GOLD);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, palette::GOLD);
}

fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(13.0)
            .color(palette::PARCHMENT_DIM),
    );
}

/// A square button showing a number of opponents.
fn count_chip(ui: &mut egui::Ui, count: u8, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(CHIP_SIZE, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        theme::paint_card(ui.painter(), rect, response.hovered(), selected);
        let color = if selected {
            palette::GOLD_BRIGHT
        } else {
            palette::PARCHMENT
        };
        let galley = theme::display_galley(ui, &count.to_string(), 24.0, 0.0, color);
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, color);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(opponents_caption(count))
}

/// The map the match will be played on, as a small picture: the same seed
/// and player count the sim will use, so it is the real map. Made once per
/// seed, map and player count; previews of earlier matches' maps are
/// dropped.
fn preview_texture(
    ctx: &egui::Context,
    previews: &mut Previews,
    seed: u64,
    kind: MapKind,
    players: u8,
) -> Preview {
    previews.retain(|(made_for, ..), _| *made_for == seed);
    previews
        .entry((seed, kind, players))
        .or_insert_with(|| {
            let map = GameMap::generate_for_players(
                kind,
                seed,
                sim::WORLD_HALF_EXTENT as i32,
                usize::from(players),
            );
            let texture = ctx.load_texture(
                format!("map_preview_{seed}_{kind:?}_{players}"),
                preview_image(&map),
                egui::TextureOptions::LINEAR,
            );
            // A solo map still has a second start (for later); mark only
            // the players'.
            let starts = map
                .starts()
                .iter()
                .take(usize::from(players))
                .copied()
                .collect();
            (texture, starts, map.half() as f32)
        })
        .clone()
}

/// Preview colours of the sea, a coast and inland in a biome.
fn preview_colors(biome: Biome) -> [egui::Color32; 3] {
    let rgb = egui::Color32::from_rgb;
    match biome {
        Biome::Temperate => [rgb(26, 52, 84), rgb(196, 178, 124), rgb(104, 140, 70)],
        Biome::Winter => [rgb(20, 38, 64), rgb(170, 170, 166), rgb(160, 174, 154)],
        Biome::Desert => [rgb(18, 76, 96), rgb(228, 206, 152), rgb(204, 160, 92)],
    }
}

/// One texel per [`PREVIEW_STRIDE`] tiles: grass, a sandy coast, sea, each
/// in the colours of its biome (snow, dunes, a cold or turquoise sea).
fn preview_image(map: &GameMap) -> egui::ColorImage {
    let half = map.half();
    let side = (2 * half / PREVIEW_STRIDE + 1) as usize;
    let at = |i: usize| -half + i as i32 * PREVIEW_STRIDE;
    let land = |x: i32, z: i32| map.terrain(x, z) == Terrain::Land;
    let mut pixels = Vec::with_capacity(side * side);
    for row in 0..side {
        for col in 0..side {
            let (x, z) = (at(col), at(row));
            let [sea, coast, inland] = preview_colors(map.biome(x, z));
            let color = if !land(x, z) {
                sea
            } else if [
                (PREVIEW_STRIDE, 0),
                (-PREVIEW_STRIDE, 0),
                (0, PREVIEW_STRIDE),
                (0, -PREVIEW_STRIDE),
            ]
            .iter()
            .any(|(dx, dz)| !land(x + dx, z + dz))
            {
                coast
            } else {
                inland
            };
            pixels.push(color);
        }
    }
    egui::ColorImage::new([side, side], pixels)
}

/// A card for one map: its name, a picture of the real map as a diamond
/// (as the minimap shows it) with every start marked, and a line about it.
fn map_card(
    ui: &mut egui::Ui,
    kind: MapKind,
    (texture, starts, half): &Preview,
    colors: &[u8; 8],
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(MAP_CARD_SIZE, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        theme::paint_card(painter, rect, response.hovered(), selected);
        let inner = rect.shrink(12.0);
        let name_color = if selected {
            palette::GOLD_BRIGHT
        } else {
            palette::PARCHMENT
        };
        let name = theme::display_galley(ui, kind.label(), 18.0, 1.2, name_color);
        let name_height = name.size().y;
        painter.galley(
            pos2(inner.center().x - name.size().x / 2.0, inner.top()),
            name,
            name_color,
        );

        // Grid x - z runs east on screen, x + z north; the map is a diamond.
        let radius = PREVIEW_SIZE / 2.0;
        let centre = pos2(inner.center().x, inner.top() + name_height + 8.0 + radius);
        let corners = [
            centre + vec2(0.0, radius),  // grid (-, -)
            centre + vec2(radius, 0.0),  // grid (+, -)
            centre + vec2(0.0, -radius), // grid (+, +)
            centre + vec2(-radius, 0.0), // grid (-, +)
        ];
        let uvs = [
            pos2(0.0, 0.0),
            pos2(1.0, 0.0),
            pos2(1.0, 1.0),
            pos2(0.0, 1.0),
        ];
        let mut mesh = egui::epaint::Mesh::with_texture(texture.id());
        for (pos, uv) in corners.into_iter().zip(uvs) {
            mesh.vertices.push(egui::epaint::Vertex {
                pos,
                uv,
                color: egui::Color32::WHITE,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
        painter.add(egui::Shape::closed_line(
            corners.to_vec(),
            egui::Stroke::new(1.0_f32, palette::GOLD_DIM),
        ));
        // Starts, in the colours the players will wear: you are player 1.
        let scale = radius / (2.0 * half);
        for (i, (x, z)) in starts.iter().enumerate() {
            let at = centre + vec2((x - z) * scale, -(x + z) * scale);
            let [r, g, b] = TEAM_RGB[usize::from(colors[i.min(colors.len() - 1)])];
            theme::paint_diamond(painter, at, 4.5, palette::INK_DEEP);
            theme::paint_diamond(painter, at, 3.2, egui::Color32::from_rgb(r, g, b));
        }

        let text_color = palette::PARCHMENT_DIM;
        let mut job = egui::text::LayoutJob::single_section(
            kind.describe().to_owned(),
            egui::TextFormat {
                font_id: FontId::proportional(12.0),
                color: text_color,
                ..Default::default()
            },
        );
        job.wrap.max_width = inner.width();
        job.wrap.max_rows = 2;
        job.halign = egui::Align::Center;
        let description = painter.layout_job(job);
        painter.galley(
            pos2(inner.center().x, inner.bottom() - description.size().y),
            description,
            text_color,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A card for one difficulty level. Dimmed while there is nobody to face.
fn difficulty_card(
    ui: &mut egui::Ui,
    difficulty: AiDifficulty,
    selected: bool,
    lit: bool,
) -> egui::Response {
    // Pips: one for easy, three for hard.
    let pips = (difficulty as usize + 1, AiDifficulty::ALL.len());
    choice_card(
        ui,
        CARD_SIZE,
        difficulty.label(),
        difficulty.describe(),
        Some(pips),
        selected,
        lit,
    )
}

fn victory_card(
    ui: &mut egui::Ui,
    victory: VictoryCondition,
    size: egui::Vec2,
    selected: bool,
) -> egui::Response {
    choice_card(
        ui,
        size,
        victory.label(),
        victory.describe(),
        None,
        selected,
        true,
    )
}

/// A card to choose one of a few options: its name, a row of `pips` (lit,
/// of all) if given, and a line or two describing it. A card not `lit` is
/// shown faded, as not applying. One narrower than [`CARD_SIZE`] has a
/// smaller name and may take a third line.
fn choice_card(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    label: &str,
    describe: &str,
    pips: Option<(usize, usize)>,
    selected: bool,
    lit: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        theme::paint_card(painter, rect, response.hovered(), selected && lit);
        let fade = if lit { 1.0 } else { 0.45 };
        let narrow = size.x < CARD_SIZE.x;
        let inner = rect.shrink2(vec2(if narrow { 10.0 } else { 14.0 }, 14.0));

        let name_color = if selected {
            palette::GOLD_BRIGHT
        } else {
            palette::PARCHMENT
        }
        .gamma_multiply(fade);
        let name_size = if narrow { 18.0 } else { 22.0 };
        let name = theme::display_galley(ui, label, name_size, 1.5, name_color);
        let name_height = name.size().y;
        painter.galley(
            pos2(inner.center().x - name.size().x / 2.0, inner.top()),
            name,
            name_color,
        );

        if let Some((lit_pips, all)) = pips {
            let y = inner.top() + name_height + 10.0;
            let middle = (all as f32 - 1.0) / 2.0;
            for pip in 0..all {
                let x = inner.center().x + (pip as f32 - middle) * 14.0;
                let color = if pip < lit_pips {
                    palette::GOLD
                } else {
                    palette::GOLD_DIM.gamma_multiply(0.5)
                };
                theme::paint_diamond(painter, pos2(x, y), 4.0, color.gamma_multiply(fade));
            }
        }

        // Two centred lines along the bottom edge (three on a narrow card).
        let text_color = palette::PARCHMENT_DIM.gamma_multiply(fade);
        let mut job = egui::text::LayoutJob::single_section(
            describe.to_owned(),
            egui::TextFormat {
                font_id: FontId::proportional(12.5),
                color: text_color,
                ..Default::default()
            },
        );
        job.wrap.max_width = inner.width();
        job.wrap.max_rows = if narrow { 3 } else { 2 };
        job.halign = egui::Align::Center;
        let description = painter.layout_job(job);
        painter.galley(
            pos2(inner.center().x, inner.bottom() - description.size().y),
            description,
            text_color,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_counts_rivals() {
        assert!(opponents_caption(0).starts_with("No rivals"));
        assert_eq!(opponents_caption(1), "You will face 1 rival empire");
        assert_eq!(opponents_caption(7), "You will face 7 rival empires");
    }
}
