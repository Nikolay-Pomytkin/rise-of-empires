//! Seeded map previews for custom games, and map controls for the multiplayer lobby.

use super::theme;
use crate::game_state::GameSetupData;
use bevy_egui::egui;
use shared::{Biome, GameMap, MapKind, Opening, Terrain, MAX_AI_OPPONENTS};
use std::collections::HashMap;

const CHIP_GAP: f32 = 10.;
const MAP_CHIP: egui::Vec2 = egui::vec2(136.0, 36.0);
const MAP_ROW: f32 = 3.0 * MAP_CHIP.x + 2.0 * CHIP_GAP;
/// Two tiles per texel to keep narrow tributaries visible in the preview.
const PREVIEW_STRIDE: i32 = 2;

/// The selected landscape and the starting cities in player order.
type Preview = (egui::TextureHandle, Vec<(f32, f32)>);
/// At most one texture per layout for the current seed, player count and opening.
pub(super) type Previews = HashMap<(u64, MapKind, u8, Opening), Preview>;
/// What the chosen number of opponents means, in a sentence.
pub(super) fn opponents_caption(count: u8) -> String {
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

/// Use the same controls in a hosted match. Guests can read the descriptions.
pub(super) fn map_choices(ui: &mut egui::Ui, selected: &mut MapKind, enabled: bool) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = CHIP_GAP;
        for row in MapKind::CHOICES.chunks(3) {
            centred_row(ui, MAP_ROW, CHIP_GAP, |ui| {
                for &map in row {
                    if theme::text_chip(ui, map.label(), *selected == map, enabled, MAP_CHIP)
                        .on_hover_text(map.describe())
                        .clicked()
                    {
                        *selected = map;
                    }
                }
            });
        }
    });
}

pub(super) fn opening_choices(ui: &mut egui::Ui, selected: &mut Opening, enabled: bool) {
    centred_row(ui, MAP_ROW, CHIP_GAP, |ui| {
        for opening in Opening::ALL {
            if theme::text_chip(ui, opening.label(), *selected == opening, enabled, MAP_CHIP)
                .on_hover_text(opening.describe())
                .clicked()
            {
                *selected = opening;
            }
        }
    });
}

/// Generate only the selected map. Random resolves once for the whole match,
/// so toggling to that same explicit opening can reuse its texture and starts.
pub(super) fn preview_texture<'a>(
    ctx: &egui::Context,
    previews: &'a mut Previews,
    setup: &GameSetupData,
    kind: MapKind,
) -> &'a Preview {
    let seed = setup.match_seed();
    let players = setup.ai_opponents.min(MAX_AI_OPPONENTS) + 1;
    let opening = setup.opening.resolve(seed);
    previews.retain(|&(s, _, p, o), _| (s, p, o) == (seed, players, opening));
    previews
        .entry((seed, kind, players, opening))
        .or_insert_with(|| {
            let map = GameMap::generate_with_opening(
                kind,
                seed,
                sim::WORLD_HALF_EXTENT as i32,
                usize::from(players),
                opening,
            );
            let texture = ctx.load_texture(
                format!("map_preview_{seed}_{kind:?}_{players}_{opening:?}"),
                preview_image(&map),
                egui::TextureOptions::LINEAR,
            );
            // A solo map still has a spare start. Only mark actual players.
            let starts = map
                .starts()
                .iter()
                .take(usize::from(players))
                .copied()
                .collect();
            (texture, starts)
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_counts_rivals() {
        assert!(opponents_caption(0).starts_with("No rivals"));
        assert_eq!(opponents_caption(1), "You will face 1 rival empire");
        assert_eq!(opponents_caption(7), "You will face 7 rival empires");
    }

    #[test]
    fn preview_marks_the_real_starts_and_reuses_only_matching_maps() {
        let ctx = egui::Context::default();
        let mut previews = Previews::default();
        let mut data = GameSetupData {
            seed: 43,
            map: MapKind::Riverlands,
            ai_opponents: 3,
            ..Default::default()
        };
        let (runtime, _) =
            sim::SimRuntime::start_skirmish(20, data.match_seed(), &data.skirmish_setup());
        let (texture, starts) = preview_texture(&ctx, &mut previews, &data, data.map);
        assert_eq!(starts, runtime.map().starts());
        let id = texture.id();
        data.opening = data.opening.resolve(data.seed);
        assert_eq!(
            preview_texture(&ctx, &mut previews, &data, data.map).0.id(),
            id
        );
        data.opening = if data.opening == Opening::Inland {
            Opening::Waterside
        } else {
            Opening::Inland
        };
        assert_ne!(
            preview_texture(&ctx, &mut previews, &data, data.map).1,
            runtime.map().starts()
        );
        assert_eq!(previews.len(), 1);
        data.ai_opponents = 0;
        assert_eq!(
            preview_texture(&ctx, &mut previews, &data, data.map)
                .1
                .len(),
            1
        );
        assert_eq!(previews.len(), 1);
    }
}
