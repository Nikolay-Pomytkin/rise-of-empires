use super::*;

#[derive(Clone, Copy)]
pub(in crate::ui) struct Canvas {
    pub origin: egui::Pos2,
    pub scale: f32,
}

impl Canvas {
    pub fn at(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(
            self.origin + vec2(x, y) * self.scale,
            vec2(w, h) * self.scale,
        )
    }
    pub fn offset(self, x: f32, y: f32) -> Self {
        Self {
            origin: self.origin + vec2(x, y) * self.scale,
            ..self
        }
    }
}

pub(crate) fn button(ui: &Ui, r: Rect, name: &str) -> Response {
    let response = ui
        .interact(r, ui.id().with(name), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    if response.has_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::Tab)) {
            response.scroll_to_me(None);
        }
        ui.painter()
            .rect_stroke(r.expand(1.), 2., Stroke::new(1., PALE), StrokeKind::Outside);
    }
    response
}

pub(crate) fn title(ui: &Ui, r: Rect, text: &str, pt: f32, ink: Color32, center: bool) {
    let g = theme::display_galley_within(ui, text, pt, pt * 0.022, ink, r.width());
    let x = if center {
        r.center().x - g.size().x / 2.
    } else {
        r.left()
    };
    ui.painter()
        .galley(pos2(x, r.center().y - g.size().y / 2.), g, ink);
}

pub(crate) fn notice(ui: &Ui, r: Rect, text: &str, pt: f32) {
    let mut job =
        egui::text::LayoutJob::simple(text.into(), FontId::proportional(pt), MUTED, r.width());
    job.halign = egui::Align::Center;
    let g = ui.painter().layout_job(job);
    ui.painter()
        .galley(r.center() - vec2(0., g.size().y / 2.), g, MUTED);
}

pub(crate) fn heading(ui: &Ui, r: Rect, name: &str, s: f32, center: bool) {
    let g = theme::display_galley(ui, name, 17. * s, 1.65 * s, GOLD);
    let at = if center {
        r.center() - g.size() / 2.
    } else {
        r.left_center() - vec2(0., g.size().y / 2.)
    };
    let rule = Stroke::new(1., GOLD.gamma_multiply(0.36));
    if center {
        ui.painter()
            .hline(r.left()..=at.x - 12. * s, r.center().y, rule);
    }
    ui.painter()
        .hline(at.x + g.size().x + 12. * s..=r.right(), r.center().y, rule);
    ui.painter().galley(at, g, GOLD);
}

pub(super) fn colors(ui: &Ui, r: Rect, chosen: &mut u8) {
    available_colors(ui, r, chosen, |_| true);
}

pub(in crate::ui) fn available_colors(
    ui: &Ui,
    r: Rect,
    chosen: &mut u8,
    available: impl Fn(u8) -> bool,
) {
    let p = ui.painter();
    let step = r.width() / TEAM_RGB.len() as f32;
    for (i, [red, green, blue]) in TEAM_RGB.into_iter().enumerate() {
        let at = pos2(r.left() + (i as f32 + 0.5) * step, r.center().y);
        let cell = Rect::from_center_size(at, vec2(step, r.height()));
        let enabled = available(i as u8);
        let response = if enabled {
            button(ui, cell, TEAM_NAMES[i]).on_hover_text(TEAM_NAMES[i])
        } else {
            ui.interact(cell, ui.id().with(TEAM_NAMES[i]), Sense::hover())
                .on_hover_text(format!("{} is taken", TEAM_NAMES[i]))
        };
        if enabled && response.clicked() {
            *chosen = i as u8;
        }
        let radius = step * 0.36;
        p.circle(
            at,
            radius,
            Color32::from_rgb(red, green, blue).gamma_multiply(if enabled { 1. } else { 0.25 }),
            Stroke::new(1., theme::palette::INK_DEEP),
        );
        if i as u8 == *chosen {
            p.circle_stroke(at, step * 0.44, Stroke::new(1.6_f32, PALE));
            let line = Stroke::new(2., theme::palette::INK_DEEP);
            let mid = at + vec2(-0.12, 0.29) * radius;
            p.line_segment([at - vec2(0.42, 0.04) * radius, mid], line);
            p.line_segment([mid, at + vec2(0.46, -0.36) * radius], line);
        } else if enabled && response.hovered() {
            p.circle_stroke(at, radius, Stroke::new(1.5_f32, PALE));
        }
    }
}

pub(crate) fn action_button(
    ui: &Ui,
    r: Rect,
    name: &str,
    frame: Option<TextureId>,
    primary: bool,
    active: bool,
) -> bool {
    let response = active.then(|| button(ui, r, name));
    let hot = response
        .as_ref()
        .is_some_and(|b| b.hovered() || b.has_focus());
    paint_action(ui, r, name, frame, primary, active, hot);
    response.is_some_and(|r| r.clicked())
}

/// Same buttons inside flowing layouts, including tooltips on disabled options.
pub(in crate::ui) fn flow_button(
    ui: &mut Ui,
    name: &str,
    size: egui::Vec2,
    primary: bool,
    active: bool,
) -> Response {
    let (_, r) = ui.allocate_space(size);
    let response = if active {
        button(ui, r, name)
    } else {
        ui.interact(r, ui.id().with(name), Sense::hover())
    };
    let hot = active && (response.hovered() || response.has_focus());
    paint_action(ui, r, name, None, primary, active, hot);
    response
}

pub(in crate::ui) fn paint_action(
    ui: &Ui,
    r: Rect,
    name: &str,
    frame: Option<TextureId>,
    primary: bool,
    active: bool,
    hot: bool,
) {
    let p = ui.painter();
    let ink = if primary && active {
        theme::crown_primary(p, r, frame, hot)
    } else {
        p.rect(
            r,
            3.,
            if hot {
                GOLD.gamma_multiply(0.13)
            } else {
                theme::palette::BUTTON
            },
            Stroke::new(1., GOLD.gamma_multiply(0.6)),
            StrokeKind::Inside,
        );
        if active {
            PALE
        } else {
            MUTED
        }
    };
    title(
        ui,
        r.shrink2(vec2(6., 0.)),
        name,
        r.height() * 20. / 46.,
        ink,
        true,
    );
}

struct Layout {
    frame: Rect,
    body: Rect,
    s: f32,
    slim: bool,
}
impl Layout {
    fn new(screen: Rect) -> Self {
        let w = (screen.width() - 20.).max(1.);
        let h = (screen.height() - 26.).max(1.);
        let slim = w < 666.;
        let width = if slim { 550. } else { 994. };
        let min_scale = if slim { 0.82 } else { 0.65 };
        let s = (w / width)
            .min((h / 690.).clamp(min_scale, 1.))
            .min(h / 330.);
        let frame = Rect::from_center_size(screen.center(), vec2(width * s, h.min(690. * s)));
        let mut body = frame.shrink(2. * s);
        body.min.y += 96. * s;
        body.max.y -= 76. * s;
        Self {
            frame,
            body,
            s,
            slim,
        }
    }
}

impl Setup {
    pub(super) fn draw(
        &mut self,
        ctx: &egui::Context,
        empires: &EmpireData,
        art: &Art,
    ) -> Option<Action> {
        let screen = ctx.content_rect();
        let layout = Layout::new(screen);
        let id = egui::Id::new("play_setup");
        let Layout {
            frame,
            body,
            s,
            slim,
        } = layout;
        let (label, next) = match self.page {
            Page::Match => ("Match Setup", "Start Game"),
            Page::Maps(_) => ("Choose a Map", "Use Map"),
            Page::Empire => ("Empire & Leader", "Continue"),
            Page::Change(_) => ("Empire & Leader", "Apply"),
        };
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
                    .constrain(false)
                    .fade_in(false),
            )
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_black_alpha(83))
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                let rise = crate::ui::motion::begin_panel(ui);
                theme::crown_window(ui, frame, s, art.frame, label);
                let p = ui.painter().clone();
                let rule = Stroke::new(1., GOLD.gamma_multiply(0.35));
                for y in [body.top(), body.bottom()] {
                    p.hline(body.x_range(), y, rule);
                }
                let mut action = None;
                if !matches!(self.page, Page::Maps(_)) {
                    let center = frame.right_top()
                        + vec2(
                            if slim { -82. } else { -110. },
                            if slim { 28. } else { 49. },
                        ) * s;
                    let rect = Rect::from_center_size(center, vec2(149., 39.) * s);
                    let response = button(ui, rect, "Load Game");
                    let ink = if response.hovered() { PALE } else { GOLD };
                    title(ui, rect, "Load Game", 17. * s, ink, true);
                    if response.clicked() {
                        action = Some(Action::Load)
                    }
                }
                let mut child =
                    ui.new_child(egui::UiBuilder::new().id_salt((label, slim)).max_rect(body));
                child.set_clip_rect(body);
                child.spacing_mut().item_spacing = egui::Vec2::ZERO;
                child.spacing_mut().scroll.dormant_handle_opacity = 0.72;
                let inside =
                    egui::ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(&mut child, |ui| {
                            let c = Canvas {
                                origin: ui.cursor().min,
                                scale: s,
                            };
                            let height = match self.page {
                                Page::Empire | Page::Change(_) => {
                                    art.rulers(ui, c, slim, empires, &mut self.draft, true)
                                }
                                Page::Match => {
                                    if let Some(pick) = self.overview(ui, c, slim, empires, art) {
                                        action = Some(pick)
                                    }
                                    if slim {
                                        1028.
                                    } else {
                                        514.
                                    }
                                }
                                Page::Maps(_) => self.maps(ui, c, slim),
                            };
                            ui.set_min_height(height * s);
                        });
                if inside.content_size.y > body.height() + 1.
                    && inside.state.offset.y + body.height() + 1. < inside.content_size.y
                {
                    ui.painter()
                        .hline(body.x_range(), body.bottom() - 1., Stroke::new(1., LINE));
                }
                let y = frame.bottom() - 39. * s;
                let back = if matches!(self.page, Page::Change(_)) {
                    "Cancel"
                } else {
                    "Back"
                };
                for (primary, name, command) in
                    [(false, back, Action::Back), (true, next, Action::Next)]
                {
                    let w = if slim { 154. } else { 185. } * s;
                    let offset = w / 2. + if slim { 14. } else { 27. } * s;
                    let x = if primary {
                        frame.right() - offset
                    } else {
                        frame.left() + offset
                    };
                    let r = Rect::from_center_size(pos2(x, y), vec2(w, 46. * s));
                    let active = !primary || self.draft.is_ready();
                    if action_button(ui, r, name, art.frame, primary, active) {
                        action = Some(command)
                    }
                }
                if !slim {
                    let mid =
                        Rect::from_center_size(pos2(frame.center().x, y), vec2(500., 46.) * s);
                    match self.page {
                        Page::Empire | Page::Change(_) => {
                            p.text(
                                mid.left_center() + vec2(32. * s, 0.),
                                Align2::LEFT_CENTER,
                                "Your colour",
                                FontId::proportional(17. * s),
                                MUTED,
                            );
                            colors(
                                ui,
                                Rect::from_min_max(mid.min + vec2(145. * s, 0.), mid.max),
                                &mut self.draft.color,
                            );
                        }
                        Page::Match => {
                            let n = self.draft.ai_opponents;
                            let caption = match n {
                                0 => "Solo".into(),
                                1 => "You  ·  1 computer opponent".into(),
                                _ => format!("You  ·  {n} computer opponents"),
                            };
                            let [r, g, b] = TEAM_RGB[self.draft.color as usize];
                            let t = p.text(
                                mid.center(),
                                Align2::CENTER_CENTER,
                                caption,
                                FontId::proportional(17. * s),
                                MUTED,
                            );
                            theme::paint_diamond(
                                &p,
                                t.left_center() - vec2(15. * s, 0.),
                                6. * s,
                                Color32::from_rgb(r, g, b),
                            );
                        }
                        Page::Maps(_) => {
                            let players = self.draft.ai_opponents + 1;
                            let count = if players == 1 { "player" } else { "players" };
                            notice(
                                ui,
                                mid,
                                &format!("{}  ·  {players} {count}", self.draft.opening.label()),
                                16. * s,
                            );
                        }
                    }
                }
                rise(ui);
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    return Some(Action::Back);
                }
                action
            })
            .inner
    }
}
