//! A short, disposable view of a completed order. Neither drawing nor
//! skipping a turn touches the saved campaign, including a pending defense.
use super::*;
use crate::conquest::routes::friendly_paths;
use sim::conquest::{Action, Campaign, TurnEvent};

struct Beat {
    event: TurnEvent,
    path: Vec<String>,
    seconds: f32,
    local: bool,
}

pub(in crate::conquest) struct Playback {
    beats: Vec<Beat>,
    start: Option<f64>,
    origin: View,
    pub(in crate::conquest) turn: u32,
    pub(in crate::conquest) era: u8,
}

pub(in crate::conquest) struct Frame<'a> {
    beat: &'a Beat,
    prior: Option<&'a Beat>,
    next: Option<&'a TurnEvent>,
    campaign: &'a Campaign,
    origin: View,
    pub(in crate::conquest) index: usize,
    pub(in crate::conquest) count: usize,
    pub(in crate::conquest) phase: f32,
}

impl Playback {
    pub(in crate::conquest) fn new(
        board: &Board,
        events: Vec<TurnEvent>,
        camera: [f32; 3],
        turn: u32,
        era: u8,
        human: &EmpireId,
    ) -> Self {
        let beats = events
            .into_iter()
            .map(|event| {
                let local = [&event.from, &event.to]
                    .into_iter()
                    .any(|at| event.before.owner(at) == Some(human));
                let path = if event.action == Action::March {
                    friendly_paths(board, &event.before, &event.from)
                        .remove(&event.to)
                        .expect("a redeployment crosses connected friendly territory")
                } else {
                    vec![event.from.clone(), event.to.clone()]
                };
                let seconds = if local {
                    1.45
                } else if event.action == Action::March {
                    0.48
                } else {
                    0.75
                } + 0.24 * (path.len() - 2).min(4) as f32;
                Beat {
                    event,
                    path,
                    seconds,
                    local,
                }
            })
            .collect();
        Self {
            beats,
            start: None,
            origin: View {
                center: pos2(camera[0], camera[1]),
                zoom: camera[2],
            },
            turn,
            era,
        }
    }

    pub(in crate::conquest) fn frame<'a>(
        &'a mut self,
        now: f64,
        campaign: &'a Campaign,
    ) -> Option<Frame<'a>> {
        let mut elapsed = (now - *self.start.get_or_insert(now)).max(0.) as f32;
        for (index, beat) in self.beats.iter().enumerate() {
            let last = index + 1 == self.beats.len();
            let seconds = beat.seconds + if last { 0.36 } else { 0. };
            if elapsed < seconds {
                return Some(Frame {
                    beat,
                    prior: index.checked_sub(1).map(|i| &self.beats[i]),
                    next: self.beats.get(index + 1).map(|b| &b.event),
                    campaign,
                    origin: self.origin,
                    index,
                    count: self.beats.len(),
                    phase: elapsed / beat.seconds,
                });
            }
            elapsed -= seconds;
        }
        None
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn pin(id: &str) -> Pos2 {
    region(id).expect("a pin for every province").pin
}

impl Beat {
    fn view(&self, rect: Rect) -> View {
        // Distant AI actions share one world view. Follow the player's
        // engagements close up, including the full route of long marches.
        if !self.local {
            return View::default();
        }
        let mut bounds = Rect::NOTHING;
        for id in &self.path {
            bounds.extend_with(pin(id));
        }
        let fit = View::default().projection(rect).scale;
        let scale = (rect.size() * 0.68 / (bounds.size() + vec2(28., 42.))).min_elem();
        let mut view = View {
            center: bounds.center(),
            zoom: (scale / fit).clamp(1., 5.3),
        };
        view.constrain(rect);
        view
    }
}

impl Frame<'_> {
    pub(in crate::conquest) fn event(&self) -> &TurnEvent {
        &self.beat.event
    }

    fn transition(&self) -> f32 {
        ease((self.phase - 0.65) / 0.25)
    }

    pub(in crate::conquest) fn position(&self) -> &Position {
        if self.transition() < 0.5 {
            &self.event().before
        } else {
            self.next.map_or(&self.campaign.position, |e| &e.before)
        }
    }

    pub(in crate::conquest) fn fortified(&self, id: &str) -> bool {
        if self.transition() < 0.5 {
            self.event().forts.contains(id)
        } else {
            self.next
                .map_or_else(|| self.campaign.fortified(id), |e| e.forts.contains(id))
        }
    }

    pub(super) fn view(&self, end: View, rect: Rect) -> View {
        let focus = self.beat.view(rect);
        let (from, to, f) = if self.phase > 1. {
            (
                focus,
                end,
                ease((self.phase - 1.) * self.beat.seconds / 0.36),
            )
        } else {
            (
                self.prior.map_or(self.origin, |b| b.view(rect)),
                focus,
                ease(self.phase / 0.3),
            )
        };
        let mut view = View {
            center: from.center.lerp(to.center, f),
            zoom: from.zoom + (to.zoom - from.zoom) * f,
        };
        view.constrain(rect);
        view
    }

    // Blend the actual fills, including their opacity. A free claim starts
    // on lightly highlighted terrain and an annexation changes every province.
    pub(super) fn tint(
        &self,
        id: &str,
        pigment: impl Fn(Option<Color32>) -> Color32,
    ) -> Option<Color32> {
        let before = &self.event().before;
        let after = self.next.map_or(&self.campaign.position, |e| &e.before);
        let t = self.transition();
        if t > 0. && t < 1. && before.owner(id) != after.owner(id) {
            let old = pigment(before.owner(id).map(color));
            let new = pigment(after.owner(id).map(color));
            return Some(old.lerp_to_gamma(new, t));
        }
        None
    }

    pub(super) fn marching(&self, id: &str) -> bool {
        let e = self.event();
        self.transition() < 0.5
            && id == e.from
            && !matches!(e.action, Action::Draw | Action::Invasion)
    }

    pub(super) fn route(&self, p: &egui::Painter, proj: Projection, board: &Board) {
        let e = self.event();
        let line = if e.action == Action::March {
            chart::Line::March
        } else if e.before.owner(&e.from) == Some(&self.campaign.human) {
            chart::Line::Attack
        } else {
            chart::Line::Invasion
        };
        for pair in self.beat.path.windows(2) {
            chart::route(
                p,
                proj,
                chart::Leg::new(board, &pair[0], &pair[1]),
                line,
                true,
                None,
            );
        }
    }

    pub(super) fn piece(
        &self,
        p: &egui::Painter,
        proj: Projection,
        board: &Board,
        sheet: Option<egui::TextureId>,
        era: u8,
    ) {
        let e = self.event();
        let team = color(e.before.owner(&e.from).unwrap());
        let path = &self.beat.path;
        let t = ease((self.phase - 0.16) / 0.61);
        let progress = t * (path.len() - 1) as f32;
        let i = (progress as usize).min(path.len() - 2);
        let leg = chart::Leg::new(board, &path[i], &path[i + 1]);
        let wrap = leg.wrap;
        let point = leg.at(progress - i as f32);
        let s = (proj.scale / 4.6).clamp(0.94, 1.24);
        if self.transition() < 0.5 && !matches!(e.action, Action::Invasion | Action::Draw) {
            for shift in [0., wrap].into_iter().take(if wrap == 0. { 1 } else { 2 }) {
                let base = proj.project(point + vec2(shift, 0.))
                    + vec2(23., 12.) * s * (1. - 4. * t * (1. - t));
                p.circle_filled(base, 13. * s, team);
                p.circle_stroke(base, 13. * s, (1.8, GOLD_BRIGHT));
                if let Some(sheet) = sheet {
                    let (slot, size, rise) = if leg.sea {
                        (7, 47., 9.)
                    } else {
                        (11 + usize::from(era), 53., 20.)
                    };
                    let bob = (t * 15.).sin().abs() * 3.;
                    symbols::piece(p, sheet, slot, base - vec2(0., rise + bob) * s, size * s);
                }
            }
        }
        let impact = ((self.phase - 0.62) / 0.38).clamp(0., 1.);
        if impact > 0. && impact < 1. {
            let ink = if matches!(e.action, Action::Repelled | Action::Invasion) {
                DANGER
            } else {
                GOLD_BRIGHT
            };
            p.circle_stroke(
                proj.project(pin(&e.to)),
                (16. + impact * 54.) * s,
                (3., ink.gamma_multiply(1. - impact)),
            );
        }
    }
}
