//! Keep the menu painting through the opening wait, and before that while a
//! town is built for the tutorial. A later art change (e.g. advancing an age)
//! gets just the progress strip over the map.
use bevy::{ecs::system::NonSend, prelude::*};
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{pos2, vec2, Color32, FontId, Rect, Stroke, Ui};
use shared::{EmpireDef, LeaderDef};

use super::{
    main_menu::Gallery,
    theme::{self, palette::*},
    top_bar::IVORY,
    tutorial::PendingTown,
    Tips,
};
use crate::{
    game_state::{GameSetupData, GameState},
    input::SelectionState,
    render::{ArtAssets, MatchArtLoading},
    session::SimSession,
};

#[derive(Resource, Default)]
pub(super) struct Backdrop(Option<Handle<Image>>);

pub(super) fn take_painting(mut gallery: ResMut<Gallery>, mut backdrop: ResMut<Backdrop>) {
    // Pause also returns through InGame, with nothing in the gallery.
    if let Some(image) = gallery.take_painting() {
        backdrop.0 = Some(image);
    }
}

pub(super) fn release_painting(
    mut backdrop: ResMut<Backdrop>,
    loading: Res<MatchArtLoading>,
    session: NonSend<SimSession>,
    state: Res<State<GameState>>,
) {
    // Leaving during a download also drops the handle, even though
    // reset_art_loading has already reset the progress for the next match.
    let active = matches!(
        state.get(),
        GameState::Preparing | GameState::InGame | GameState::Paused
    );
    if backdrop.0.is_some() && (!active || !loading.opening() || session.remote) {
        backdrop.0 = None;
    }
}

/// The area it is in.
const NOTE: &str = "loading_note";

/// What the note says.
struct Note<'a> {
    /// The empire the player leads, under which leader and in which age.
    ruler: Option<(&'a EmpireDef, &'a LeaderDef)>,
    age: Option<&'a str>,
    /// Over the menu's painting, not just a strip over the map.
    opening: bool,
    label: &'a str,
    progress: (usize, usize),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn ui_loading_note(
    contexts: EguiContexts,
    loading: Res<MatchArtLoading>,
    state: Res<State<GameState>>,
    tips: Res<Tips>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    empires: Res<sim::EmpireData>,
    art: Option<Res<ArtAssets>>,
    backdrop: Res<Backdrop>,
    images: Res<Assets<Image>>,
) {
    if !loading.waiting() || tips.holds() || session.remote || *state.get() != GameState::InGame {
        return;
    }
    let viewer = session.current.as_ref().and_then(|snapshot| {
        snapshot
            .players
            .iter()
            .find(|p| p.id == selection.active_player)
    });
    // Use the live match for restores and replays. The last chosen setup
    // may bear no relation to the current match.
    let ruler = viewer.and_then(|p| empires.get_leader(&p.ruler.as_ref()?.leader));
    let age = viewer.and_then(|p| session.info.as_ref()?.tech_tree().get_age(&p.current_age.0));
    let note = Note {
        ruler,
        age: age.map(|a| a.name.as_str()),
        opening: loading.opening(),
        label: if !loading.opening() {
            "Updating the map"
        } else if session.watching.is_some() {
            "Preparing the replay"
        } else {
            "Preparing the empires"
        },
        progress: loading.progress(),
    };
    show(&note, contexts, art.as_deref(), &backdrop, &images);
}

/// The same note before the match begins, while the town that a later part of
/// the tutorial starts from is built.
pub(super) fn ui_town_note(
    mut contexts: EguiContexts,
    town: NonSend<PendingTown>,
    setup: Res<GameSetupData>,
    empires: Res<sim::EmpireData>,
    art: Option<Res<ArtAssets>>,
    backdrop: Res<Backdrop>,
    images: Res<Assets<Image>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    if egui::AreaState::load(ctx, egui::Id::new(NOTE)).is_none() {
        // egui leaves a new area out of its first pass. Go over the frame
        // again, so that the note takes the menu's place at once.
        ctx.request_discard("the loading note is new");
    }
    let leader = setup.player_setup.as_ref().map(|setup| &setup.leader);
    let note = Note {
        ruler: leader.and_then(|leader| empires.get_leader(leader)),
        age: None,
        opening: true,
        label: "Building your town",
        progress: town.progress(),
    };
    show(&note, contexts, art.as_deref(), &backdrop, &images);
}

fn show(
    note: &Note,
    mut contexts: EguiContexts,
    art: Option<&ArtAssets>,
    backdrop: &Backdrop,
    images: &Assets<Image>,
) {
    let ruler = note.ruler;
    let portrait = ruler.and_then(|(_, leader)| art?.leader_portrait(&leader.id));
    let mut texture = |h: &Handle<Image>| {
        images
            .contains(h.id())
            .then(|| contexts.add_image(EguiTextureHandle::Weak(h.id())))
    };
    let painting = backdrop.0.as_ref().and_then(&mut texture);
    let portrait = portrait.as_ref().and_then(texture);
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let screen = ctx.viewport_rect();
    egui::Area::new(egui::Id::new(NOTE))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .constrain(false)
        // The menu's painting stays; faded in, it would start out dark.
        .fade_in(!note.opening)
        .show(ctx, |ui| {
            // Block map input throughout, including outside the strip.
            let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
            let s = (r.width() / 1200.).min(r.height() / 690.).clamp(0.65, 1.5);
            let p = ui.painter();
            let area = if note.opening {
                p.rect_filled(r, 0., INK_DEEP);
                if let Some(id) = painting {
                    let w = r.width().max(r.height() * 16. / 9.);
                    let cover = Rect::from_center_size(r.center(), vec2(w, w * 9. / 16.));
                    p.image(
                        id,
                        cover,
                        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
                let mut shade = egui::Mesh::default();
                for (f, alpha) in [(0., 12), (0.45, 30), (0.77, 214), (1., 255)] {
                    let y = r.top() + r.height() * f;
                    for x in [r.left(), r.right()] {
                        shade.colored_vertex(pos2(x, y), theme::with_alpha(INK_DEEP, alpha));
                    }
                }
                for i in [0, 2, 4] {
                    shade.add_triangle(i, i + 1, i + 2);
                    shade.add_triangle(i + 1, i + 2, i + 3);
                }
                p.add(egui::Shape::mesh(shade));
                let pad = r.width().min(r.height()) * 0.08;
                let strip = Rect::from_min_max(
                    pos2(r.left() + pad, r.bottom() - pad - 46. * s),
                    r.right_bottom() - vec2(pad, pad),
                );
                let center = strip.left_top() - vec2(0., 83. * s);
                let mut x = center.x;
                if r.width() >= 560. && r.height() >= 320. {
                    theme::paint_medallion(p, center + vec2(46. * s, 0.), 40. * s, portrait, false);
                    x += 116. * s;
                }
                let title = ruler.map_or("Rise of Empires", |(empire, _)| empire.name.as_str());
                let subtitle = [ruler.map(|(_, leader)| leader.name.as_str()), note.age]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join("   ·   ");
                let width = (strip.right() - x).max(1.);
                let name = theme::display_galley_within(ui, title, 36. * s, 1. * s, IVORY, width);
                p.galley(pos2(x, center.y - 35. * s), name, IVORY);
                let sub = theme::wrapped_galley(
                    ui,
                    &subtitle,
                    FontId::proportional(20. * s),
                    GOLD_BRIGHT,
                    width,
                    1,
                );
                p.galley(pos2(x, center.y + 12. * s), sub, GOLD_BRIGHT);
                strip
            } else {
                p.rect_filled(r, 0., Color32::from_black_alpha(90));
                let width = (r.width() - 56.).clamp(1., 400.);
                let strip = Rect::from_center_size(r.center(), vec2(width, 42.));
                p.rect(
                    strip.expand(16.),
                    4.,
                    HUD,
                    Stroke::new(1., GOLD_DIM),
                    egui::StrokeKind::Inside,
                );
                strip
            };
            progress(ui, area, note.label, note.progress);
        });
}

/// A count of settled image requests, not an estimate of bytes or time.
fn progress(ui: &Ui, r: Rect, label: &str, (done, total): (usize, usize)) {
    let p = ui.painter();
    let s = (r.height() / 46.).clamp(0.8, 1.4);
    let count = p.layout_no_wrap(
        format!("{done} / {total}"),
        FontId::proportional(17. * s),
        IVORY,
    );
    let title = theme::display_galley_within(
        ui,
        label,
        16. * s,
        0.6 * s,
        GOLD_BRIGHT,
        (r.width() - count.size().x - 14.).max(1.),
    );
    p.galley(r.min, title, GOLD_BRIGHT);
    p.galley(r.right_top() - vec2(count.size().x, 0.), count, IVORY);
    let y = r.bottom() - 4.;
    let end = r.left() + r.width() * (done as f32 / total.max(1) as f32);
    p.hline(r.x_range(), y, Stroke::new(2. * s, GOLD_DIM));
    p.hline(r.left()..=end, y, Stroke::new(3. * s, GOLD_BRIGHT));
    theme::paint_diamond(p, pos2(end, y), 5. * s, GOLD_BRIGHT);
}
