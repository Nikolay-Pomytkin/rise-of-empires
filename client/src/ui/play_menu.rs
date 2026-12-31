//! Single-player setup. Keep the draft (including its seed) while browsing
//! rulers, maps and saves. Only Start Game publishes it to the session.

pub(crate) mod frame;
mod rulers;
pub(crate) use rulers::card_surface;
pub(super) mod rules;
mod world;
pub(crate) use world::{segments, toggle};

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{
    pos2, vec2, Align2, Color32, FontId, Rect, Response, Sense, Stroke, StrokeKind, TextureId, Ui,
};
use shared::{
    AiDifficulty, Culture, EmpireDef, LeaderId, MapKind, Opening, VictoryCondition,
    MAX_AI_OPPONENTS,
};
use sim::EmpireData;

use super::{
    main_menu::{Gallery, Scene},
    match_settings, theme, PauseMenuState, SavesMenu,
};
use crate::game_state::{GameSetupData, GameState};
use crate::render::{ArtAssets, TEAM_NAMES, TEAM_RGB};
use crate::settings::{LastMatch, Settings};
use frame::{button, colors, heading, notice, title};

pub(super) const GOLD: Color32 = Color32::from_rgb(227, 182, 104);
pub(super) const PALE: Color32 = Color32::from_rgb(255, 225, 166);
pub(super) const TEXT: Color32 = Color32::from_rgb(246, 235, 215);
pub(super) const MUTED: Color32 = Color32::from_rgb(189, 202, 211);
pub(super) const LINE: Color32 = Color32::from_rgba_premultiplied(57, 46, 30, 68);

enum Page {
    Empire,
    Match,
    // These two pickers can be cancelled without losing any other edits.
    Change(GameSetupData),
    Maps(MapKind),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Back,
    Next,
    Load,
    Change,
    Maps,
}

#[derive(Resource)]
pub(super) struct Setup {
    draft: GameSetupData,
    page: Page,
    returning: bool,
    show_rules: bool,
    previews: match_settings::Previews,
    banner: Option<(Scene, Handle<Image>)>,
}

impl Setup {
    fn new(empires: &EmpireData, last: Option<&LastMatch>) -> Self {
        let mut draft = GameSetupData::default();
        let mut returning = false;
        if let Some(last) = last {
            let saved = &last.setup;
            let ruler = match saved.rulers.as_slice() {
                [Some(r)] => Some(r),
                _ => None,
            };
            if let Some(ruler) = ruler.filter(|r| {
                saved.extra_humans == 0
                    && saved.rules.validate(saved.victory).is_ok()
                    && empires.is_ruler(r)
                    && MapKind::CHOICES.contains(&saved.map)
                    && AiDifficulty::ALL.contains(&saved.difficulty)
                    && saved.ai_opponents <= MAX_AI_OPPONENTS
                    && usize::from(last.color) < TEAM_RGB.len()
            }) {
                draft.select_empire(ruler.empire.clone());
                draft.select_leader(ruler.leader.clone());
                draft.color = last.color;
                draft.map = saved.map;
                draft.opening = saved.opening;
                draft.ai_opponents = saved.ai_opponents;
                draft.difficulty = saved.difficulty;
                draft.victory = saved.victory;
                draft.rules = saved.rules;
                draft.requirements = saved.requirements;
                draft.goals = saved.goals;
                returning = true;
            }
        }
        if !returning {
            if let Some(empire) = empires
                .all_empires()
                .into_iter()
                .find(|e| !e.leaders.is_empty())
            {
                rulers::choose(&mut draft, empire);
            }
        }
        Self {
            draft,
            returning,
            show_rules: false,
            page: if returning { Page::Match } else { Page::Empire },
            previews: default(),
            banner: None,
        }
    }

    /// Navigate inside setup, returning only actions which leave the panel.
    fn navigate(&mut self, action: Action) -> Option<Action> {
        match (&self.page, action) {
            (_, Action::Load) => return Some(Action::Load),
            (Page::Match, Action::Change) => self.page = Page::Change(self.draft.clone()),
            (Page::Match, Action::Maps) => self.page = Page::Maps(self.draft.map),
            (Page::Maps(before), Action::Back) => {
                self.draft.map = *before;
                self.page = Page::Match;
            }
            (Page::Change(before), Action::Back) => {
                self.draft = before.clone();
                self.page = Page::Match;
            }
            (Page::Match, Action::Back) if self.show_rules => self.show_rules = false,
            (Page::Match, Action::Back) if !self.returning => self.page = Page::Empire,
            (_, Action::Back) => return Some(Action::Back),
            (_, Action::Next) if !self.draft.is_ready() => {}
            (Page::Match, Action::Next) => return Some(Action::Next),
            (_, Action::Next) => self.page = Page::Match,
            _ => {}
        }
        None
    }
}

pub(super) fn prepare(mut commands: Commands, empires: Res<EmpireData>, settings: Res<Settings>) {
    commands.insert_resource(Setup::new(&empires, settings.last_match.as_ref()));
}

pub(super) fn release(mut commands: Commands) {
    commands.remove_resource::<Setup>();
}

#[derive(Default)]
pub(crate) struct Art {
    pub(crate) frame: Option<TextureId>,
    banner: Option<TextureId>,
    pub(crate) portraits: Vec<(LeaderId, TextureId)>,
}

impl Art {
    pub(crate) fn load_empire(
        &mut self,
        empire: &EmpireDef,
        banner: &mut Option<(Scene, Handle<Image>)>,
        server: &AssetServer,
        images: &Assets<Image>,
        contexts: &mut EguiContexts,
        sprites: Option<&ArtAssets>,
    ) {
        let scene = match empire.culture {
            Culture::European => Scene::Harbor,
            Culture::Mediterranean => Scene::Rome,
            Culture::Asian => Scene::Lantern,
        };
        if banner.as_ref().is_none_or(|(old, _)| *old != scene) {
            *banner = Some((scene, server.load(scene.path(1080))));
        }
        self.banner = banner
            .as_ref()
            .filter(|(_, handle)| images.contains(handle.id()))
            .map(|(_, handle)| contexts.add_image(EguiTextureHandle::Weak(handle.id())));
        self.load_portraits(empire, images, contexts, sprites);
    }

    pub(crate) fn load_portraits(
        &mut self,
        empire: &EmpireDef,
        images: &Assets<Image>,
        contexts: &mut EguiContexts,
        sprites: Option<&ArtAssets>,
    ) {
        let mut texture = |handle: &Handle<Image>| {
            images
                .contains(handle.id())
                .then(|| contexts.add_image(EguiTextureHandle::Weak(handle.id())))
        };
        for leader in &empire.leaders {
            if let Some(id) = sprites
                .as_ref()
                .and_then(|s| s.leader_portrait(&leader.id))
                .as_ref()
                .and_then(&mut texture)
            {
                self.portraits.push((leader.id.clone(), id));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show(
    mut contexts: EguiContexts,
    mut panel: ResMut<Setup>,
    mut gallery: ResMut<Gallery>,
    frame: Res<PauseMenuState>,
    server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    sprites: Option<Res<ArtAssets>>,
    empires: Res<EmpireData>,
    mut settings: ResMut<Settings>,
    mut setup: ResMut<GameSetupData>,
    mut saves: ResMut<SavesMenu>,
    mut next: ResMut<NextState<GameState>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let ctx = ctx.clone();
    // Hold the title painting in place, including any fade underway.
    gallery.paint(&ctx, &mut contexts, &server, &images, 0.);
    let mut art = Art {
        frame: frame.texture(&mut contexts, &images),
        ..default()
    };
    if let Some(empire) = panel
        .draft
        .selected_empire
        .as_ref()
        .and_then(|id| empires.get_empire(id))
    {
        art.load_empire(
            empire,
            &mut panel.banner,
            &server,
            &images,
            &mut contexts,
            sprites.as_deref(),
        );
    }
    let Some(action) = panel.draw(&ctx, &empires, &art) else {
        return;
    };
    match panel.navigate(action) {
        Some(Action::Back) => next.set(GameState::MainMenu),
        Some(Action::Load) => saves.open_to_load(),
        Some(Action::Next) => {
            settings.last_match = Some(LastMatch {
                setup: panel.draft.skirmish_setup(),
                color: panel.draft.color,
            });
            *setup = panel.draft.clone();
            next.set(GameState::InGame);
        }
        _ => ctx.request_repaint(),
    }
}

#[cfg(test)]
mod tests;
