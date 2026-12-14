//! Rare resource sites on the map (`shared::rares`): drawn once a match
//! starts, like the resource nodes, each as its rare once the local player's
//! age reveals it and as an unmarked outcrop before. A tooltip tells what
//! the one under the pointer is and gives, and a right click on one with
//! merchants selected sends them to camp there (`input.rs`).
//!
//! Sites never move or change and no snapshot carries them
//! (`MatchInfo::rares`), so they are looked at again only when the fog has
//! changed, or the player's age has.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use shared::{EntityId, MapRare, PlayerId};

use crate::fog::FogOfWar;
use crate::input::{BuildingPlacementState, InputState, SelectionState};
use crate::iso::grid_to_screen;
use crate::render::ArtAssets;
use crate::session::{MatchInfo, SimSession};
use crate::ui::theme::{self, palette};

/// How far from a site's middle the pointer may be, along each axis, for it
/// to be the site under the pointer, in tiles: its square and a little.
const PICK_REACH: f32 = shared::SITE_SIZE as f32 / 2.0 + 0.25;

/// A site's sprite.
#[derive(Component)]
pub struct RareSiteVisual;

/// The sites as drawn.
#[derive(Resource, Default)]
pub struct RareVisuals {
    /// Each site's sprite, in the sites' order.
    roots: Vec<(EntityId, Entity)>,
    /// Those the player hasn't found yet, and where they are on the grid.
    /// Found once, a site stays in view.
    unseen: Vec<(Entity, Vec2)>,
    /// Whose fog they were last held against, and whether it was lifted.
    viewer: Option<(PlayerId, bool)>,
    /// The age they were drawn for: a site shows its rare from the age that
    /// reveals it.
    age: Option<String>,
}

/// The site under the point `grid`, if any: the nearest whose square (and a
/// little) it is in.
pub fn site_at(info: &MatchInfo, grid: Vec2) -> Option<&MapRare> {
    info.rares()
        .iter()
        .filter(|site| {
            let (x, z) = site.at();
            (x - grid.x).abs() <= PICK_REACH && (z - grid.y).abs() <= PICK_REACH
        })
        .min_by(|a, b| {
            let d = |site: &MapRare| {
                let (x, z) = site.at();
                (x - grid.x).powi(2) + (z - grid.y).powi(2)
            };
            d(a).total_cmp(&d(b))
        })
}

/// The art a site is drawn with for a player in `age`.
fn art_name(info: &MatchInfo, age: &str, site: &MapRare) -> &'static str {
    if info.rare_revealed(age, site.rare) {
        site.rare.art()
    } else {
        shared::HIDDEN_ART
    }
}

pub fn sync_rare_sites(
    mut commands: Commands,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    art: Option<Res<ArtAssets>>,
    fog: Option<Res<FogOfWar>>,
    mut drawn: ResMut<RareVisuals>,
    mut sprites: Query<
        (&mut Sprite, &mut Visibility, &mut bevy::sprite::Anchor),
        With<RareSiteVisual>,
    >,
) {
    let (Some(info), Some(current)) = (session.info.as_ref(), session.current.as_ref()) else {
        return;
    };
    let Some(art) = art.as_deref() else {
        return;
    };
    let viewer = selection.active_player;
    let Some(age) = current
        .players
        .iter()
        .find(|p| p.id == viewer)
        .map(|p| p.current_age.0.clone())
    else {
        return;
    };
    let lifted = fog.as_deref().is_some_and(|fog| fog.revealed());
    let found = |at: Vec2| {
        fog.as_deref()
            .is_none_or(|fog| fog.shows(viewer, None, at.x, at.y))
    };
    let shown_if = |show: bool| {
        if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    let grid = |site: &MapRare| Vec2::new(site.position[0], site.position[2]);

    if drawn.roots.is_empty() {
        for site in info.rares() {
            let at = grid(site);
            let revealed = found(at);
            let position = grid_to_screen(at.x, at.y).extend(crate::presentation::depth(at));
            let (sprite, anchor) = match art.sprite(art_name(info, &age, site)) {
                Some(sprite) => (
                    Sprite {
                        image: sprite.layers.base.clone(),
                        custom_size: Some(sprite.size),
                        ..default()
                    },
                    sprite.anchor,
                ),
                None => (
                    Sprite {
                        color: Color::srgb(0.6, 0.6, 0.62),
                        custom_size: Some(Vec2::new(60.0, 30.0)),
                        ..default()
                    },
                    bevy::sprite::Anchor::CENTER,
                ),
            };
            let root = commands
                .spawn((
                    RareSiteVisual,
                    sprite,
                    anchor,
                    Transform::from_translation(position),
                    shown_if(revealed),
                ))
                .id();
            drawn.roots.push((site.id, root));
            if !revealed {
                drawn.unseen.push((root, at));
            }
        }
        drawn.viewer = Some((viewer, lifted));
        drawn.age = Some(age);
        return;
    }

    if drawn.viewer != Some((viewer, lifted)) {
        // Another player's fog, or the whole map shown or hidden again.
        let drawn = &mut *drawn;
        drawn.viewer = Some((viewer, lifted));
        drawn.unseen.clear();
        for (site, &(_, root)) in info.rares().iter().zip(&drawn.roots) {
            let at = grid(site);
            let revealed = found(at);
            if let Ok((_, mut visibility, _)) = sprites.get_mut(root) {
                visibility.set_if_neq(shown_if(revealed));
            }
            if !revealed {
                drawn.unseen.push((root, at));
            }
        }
    } else if !drawn.unseen.is_empty() && fog.as_ref().is_some_and(|fog| fog.is_changed()) {
        drawn.unseen.retain(|&(root, at)| {
            if !found(at) {
                return true;
            }
            if let Ok((_, mut visibility, _)) = sprites.get_mut(root) {
                visibility.set_if_neq(Visibility::Inherited);
            }
            false
        });
    }

    // A new age shows the rares it reveals (or another player's view, theirs).
    if drawn.age.as_deref() != Some(age.as_str()) {
        for (site, &(_, root)) in info.rares().iter().zip(&drawn.roots) {
            let (Ok((mut sprite, _, mut anchor)), Some(look)) = (
                sprites.get_mut(root),
                art.sprite(art_name(info, &age, site)),
            ) else {
                continue;
            };
            if sprite.image != look.layers.base {
                sprite.image = look.layers.base.clone();
                sprite.custom_size = Some(look.size);
                *anchor = look.anchor;
            }
        }
        drawn.age = Some(age);
    }
}

/// Forget the sites drawn, when a match ends.
pub fn teardown_rare_sites(
    mut commands: Commands,
    mut drawn: ResMut<RareVisuals>,
    sprites: Query<Entity, With<RareSiteVisual>>,
) {
    for entity in &sprites {
        commands.entity(entity).despawn();
    }
    *drawn = RareVisuals::default();
}

/// What the site under the pointer is, gives and needs, beside the pointer.
pub fn ui_rare_site_tooltip(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    input: Res<InputState>,
    placement: Res<BuildingPlacementState>,
    settings: Res<crate::settings::Settings>,
    art: Option<Res<ArtAssets>>,
    fog: Option<Res<FogOfWar>>,
) {
    let (Some(info), Some(current)) = (session.info.as_ref(), session.current.as_ref()) else {
        return;
    };
    if placement.placing.is_some() || input.hovered.is_some() || input.armed.is_some() {
        return;
    }
    let (Some(grid), Some(screen)) = (input.mouse_grid, input.mouse_screen) else {
        return;
    };
    let Some(site) = site_at(info, grid) else {
        return;
    };
    let me = selection.active_player;
    let (x, z) = site.at();
    if fog.as_deref().is_some_and(|fog| !fog.shows(me, None, x, z)) {
        return;
    }
    let Some(player) = current.players.iter().find(|p| p.id == me) else {
        return;
    };
    let Some(def) = info.rare_def(site.rare) else {
        return;
    };
    let portrait = art
        .as_deref()
        .and_then(|art| art.named_portrait(site.rare.art()));
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    if crate::ui::pointer_over_ui(ctx) {
        return;
    }
    let revealed = info.rare_revealed(&player.current_age.0, site.rare);
    let camped = |owner: Option<PlayerId>| {
        current
            .entities
            .iter()
            .filter(|e| e.owner == owner)
            .filter(|e| e.merchant.is_some_and(|m| m.site == site.id && m.deployed))
            .count()
    };
    let mine = camped(Some(me));
    let at = egui::pos2(screen.x, screen.y) / settings.ui_scale.max(0.1) + egui::vec2(18.0, 18.0);
    let portrait = portrait
        .filter(|_| revealed)
        .map(|image| contexts.add_image(bevy_egui::EguiTextureHandle::Strong(image)));
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    theme::map_label(("rare_site_tooltip", site.id.0))
        .order(egui::Order::Tooltip)
        .fixed_pos(at)
        .show(ctx, |ui| {
            theme::hud_frame().show(ui, |ui| {
                ui.set_max_width(280.0);
                ui.horizontal_top(|ui| {
                    if let Some(texture) = portrait {
                        ui.add(egui::Image::new((texture, egui::vec2(56.0, 56.0))));
                    }
                    ui.vertical(|ui| {
                        if !revealed {
                            title(ui, "Rare resource");
                            let age = info
                                .tech_tree()
                                .get_age(&def.revealed_in)
                                .map_or(def.revealed_in.as_str(), |age| age.name.as_str());
                            line(ui, &format!("What it is shows in the {age}."));
                            return;
                        }
                        title(ui, &def.name);
                        dim(ui, &def.description);
                        line(
                            ui,
                            &format!(
                                "Each merchant camped here: +{} {} a minute, more inside your borders",
                                def.per_minute,
                                def.resource.word()
                            ),
                        );
                        for effect in &def.effects {
                            if let Some(text) = effect.describe() {
                                line(ui, &format!("• {text}"));
                            }
                        }
                        if let Some(text) = hold_line(player.rares.contains(&site.rare), mine) {
                            good(ui, &text);
                        }
                        // How to camp here, while nobody of theirs has.
                        if mine == 0 {
                            dim(
                                ui,
                                &format!(
                                    "Right-click it with merchants to camp ({} places)",
                                    shared::MERCHANT_SPOTS
                                ),
                            );
                        }
                    });
                });
            });
        });
}

/// What a site's tooltip says of the player's hold on its rare, if they
/// hold it (`held`: a merchant of theirs is camped at some site of it):
/// with `mine` of their merchants camped at this site, or from another.
fn hold_line(held: bool, mine: usize) -> Option<String> {
    match (mine, held) {
        (0, false) => None,
        (0, true) => Some("You hold it, from another site".to_owned()),
        (1, _) => Some("You hold it: 1 of your merchants is camped here".to_owned()),
        (n, _) => Some(format!(
            "You hold it: {n} of your merchants are camped here"
        )),
    }
}

fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .color(palette::GOLD_BRIGHT)
            .strong(),
    );
}

fn line(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .color(palette::PARCHMENT)
            .size(12.0),
    );
}

fn dim(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .color(palette::PARCHMENT_DIM)
            .size(12.0),
    );
}

fn good(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(palette::BONUS).size(12.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sites_tooltip_tells_a_camp_here_from_a_hold_from_elsewhere() {
        assert_eq!(hold_line(false, 0), None);
        // Held through another site: no merchants are counted here.
        let elsewhere = hold_line(true, 0).unwrap();
        assert!(elsewhere.contains("another site"), "{elsewhere}");
        assert!(!elsewhere.contains('0'), "{elsewhere}");
        assert!(hold_line(true, 1)
            .unwrap()
            .contains("1 of your merchants is"));
        assert!(hold_line(true, 3)
            .unwrap()
            .contains("3 of your merchants are"));
    }

    #[test]
    fn the_site_under_the_pointer_is_found_by_its_square() {
        let mut session = SimSession::default();
        let setup = shared::SkirmishSetup::against_ai(1, shared::AiDifficulty::Easy);
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            crate::session::DEFAULT_SEED,
            &setup,
        );
        let info = session.info.as_ref().unwrap();
        let site = info.rares()[0];
        let (x, z) = site.at();
        assert_eq!(
            site_at(info, Vec2::new(x + 0.9, z - 0.9)).map(|s| s.id),
            Some(site.id)
        );
        assert_eq!(site_at(info, Vec2::new(x + 2.0, z)), None);
    }
}
