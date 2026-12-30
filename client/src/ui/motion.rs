//! Short, paint-only transitions. The controls always use the live selection.
//! Keep one state per visible control, never one per unit or per click.

use bevy_egui::egui::{self, Context, Id, Ui};

#[derive(Clone, Copy, Default)]
struct Reduced(bool);

pub(crate) fn set_reduced(ctx: &Context, reduced: bool) {
    // A MediaQueryList stays live when the OS preference changes.
    #[cfg(target_arch = "wasm32")]
    let reduced = reduced || {
        thread_local! {
            static QUERY: Option<web_sys::MediaQueryList> = web_sys::window()
                .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten());
        }
        QUERY.with(|q| q.as_ref().is_some_and(web_sys::MediaQueryList::matches))
    };
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Reduced>(Id::NULL).0 = reduced);
}

pub(crate) fn enabled(ctx: &Context) -> bool {
    ctx.global_style().animation_time > 0.
        && !ctx.data(|d| d.get_temp::<Reduced>(Id::NULL).is_some_and(|r| r.0))
}

#[derive(Clone, Copy)]
struct Change<T> {
    from: T,
    to: T,
    start: f64,
    pass: u64,
}

/// Previous value and linear progress to the new one. Reverse a two-way
/// change in place. If a third picture arrives, keep the more visible one.
pub(crate) fn transition<T: Copy + PartialEq + Send + Sync + 'static>(
    ctx: &Context,
    id: Id,
    target: T,
    seconds: f32,
) -> (T, f32) {
    change(ctx, id, target, seconds, |from, to, t| {
        if target == from {
            (to, 1. - t)
        } else {
            (if t < 0.5 { from } else { to }, 0.)
        }
    })
}

fn change<T: Copy + PartialEq + Send + Sync + 'static>(
    ctx: &Context,
    id: Id,
    target: T,
    seconds: f32,
    redirect: impl FnOnce(T, T, f32) -> (T, f32),
) -> (T, f32) {
    let pass = ctx.cumulative_pass_nr();
    let now = ctx.input(|i| i.time);
    let active = seconds > 0. && enabled(ctx);
    let (from, t) = ctx.data_mut(|d| {
        let idle = Change {
            from: target,
            to: target,
            start: now,
            pass,
        };
        let state = d.get_temp_mut_or_insert_with(id, || idle);
        // No travel from a previous screen. Also snap when the same control
        // returns after deselection or when motion is disabled mid-flight.
        if !active || pass > state.pass + 1 {
            *state = idle;
        }
        state.pass = pass;
        let mut t = if state.from == state.to {
            1.
        } else {
            ((now - state.start) as f32 / seconds).clamp(0., 1.)
        };
        if state.to != target {
            (state.from, t) = redirect(state.from, state.to, t);
            state.start = now - f64::from(t * seconds);
            state.to = target;
        }
        if t >= 1. || state.from == target {
            *state = idle;
            return (target, 1.);
        }
        (state.from, t)
    });
    if t < 1. {
        ctx.request_repaint();
    }
    (from, t)
}

const GLIDE: f32 = 0.170;

fn ease(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// The menu rail uses design coordinates so resizing never moves the mark
/// away from its row. A second key press picks up exactly where it is.
pub(super) fn glide(ctx: &Context, id: Id, target: f32) -> f32 {
    let (from, t) = change(ctx, id, target, GLIDE, |a, b, t| {
        (egui::lerp(a..=b, ease(t)), 0.)
    });
    egui::lerp(from..=target, ease(t))
}

/// Only transform shapes produced after the modal backdrop. This leaves
/// the UI scope, widget ids, hit boxes and scroll offsets untouched.
pub(super) fn begin_panel(ui: &Ui) -> impl FnOnce(&Ui) {
    #[derive(Clone, Copy)]
    struct Entry {
        pass: u64,
        start: f64,
    }
    let ctx = ui.ctx();
    let layer = ui.layer_id();
    let pass = ctx.cumulative_pass_nr();
    let now = ctx.input(|i| i.time);
    let active = enabled(ctx);
    let t = ctx.data_mut(|d| {
        let entry = d.get_temp_mut_or_insert_with(layer.id, || Entry { pass, start: now });
        if pass > entry.pass + 1 {
            entry.start = now;
        }
        if !active {
            entry.start = f64::NEG_INFINITY;
        }
        entry.pass = pass;
        ((now - entry.start) as f32 / GLIDE).clamp(0., 1.)
    });
    let start = (t < 1.).then(|| {
        ctx.request_repaint();
        ctx.graphics_mut(|g| g.entry(layer).next_idx())
    });
    move |ui| {
        if let Some(start) = start {
            let dy = 4. * (1. - ease(t));
            let shift = egui::emath::TSTransform::from_translation(egui::vec2(0., dy));
            ui.ctx().graphics_mut(|g| {
                let shapes = g.entry(layer);
                shapes.transform_range(start, shapes.next_idx(), shift);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Color32, Rect, Sense};

    #[test]
    fn panel_rises_once_without_moving_the_backdrop_or_input() {
        let ctx = Context::default();
        let rect = Rect::from_min_size(pos2(20., 20.), vec2(60., 30.));
        let frame = |ms: u32, show| {
            let output = ctx.run_ui(
                egui::RawInput {
                    time: Some(f64::from(ms) / 1000.),
                    ..Default::default()
                },
                |ui| {
                    ui.painter().rect_filled(rect, 0., Color32::BLACK);
                    if show {
                        let rise = begin_panel(ui);
                        let button = ui.interact(rect, ui.id().with("button"), Sense::click());
                        ui.painter().rect_filled(button.rect, 0., Color32::WHITE);
                        rise(ui);
                        assert_eq!(ui.ctx().read_response(button.id).unwrap().rect, rect);
                    }
                },
            );
            let tops: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r) => Some(r.rect.top()),
                    _ => None,
                })
                .collect();
            output.drop_without_applying_deltas();
            tops
        };
        assert_eq!(frame(0, true), [20., 24.]);
        assert_eq!(frame(85, true), [20., 20.5]);
        assert_eq!(frame(170, true), [20., 20.]);
        frame(171, false);
        assert_eq!(frame(172, true), [20., 24.]);
        set_reduced(&ctx, true);
        assert_eq!(frame(175, true), [20., 20.]);
        set_reduced(&ctx, false);
        assert_eq!(frame(180, true), [20., 20.]);
    }
}
