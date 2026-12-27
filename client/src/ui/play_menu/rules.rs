//! The same second panel in single player and in the lobby. Guests can
//! open it, but only see the values the host chose.
use super::frame::{action_button, Canvas};
use super::*;
use shared::{MatchRules, Peace, StartingStock, AGE_NAMES};

pub(in crate::ui) fn victory_option(
    mode: VictoryCondition,
) -> (VictoryCondition, &'static str, &'static str) {
    let hint = match mode {
        VictoryCondition::Classic => "Last capital standing wins. Take yours back within a minute. Hold 60% of settled land with four cities, or lead by three finished wonders, for three minutes total. Each clock pauses when you lose the lead. Land can win from minute 20. Requires Medieval or later.",
        VictoryCondition::Wonders => "Hold six finished wonders to win. Requires Enlightenment or later.",
        VictoryCondition::Territory => "Hold 60% of settled land with four cities for three minutes straight. Requires Medieval or later.",
        _ => mode.describe(),
    };
    (mode, mode.label(), hint)
}

pub(in crate::ui) fn toggle_rect(c: Canvas, y: f32, i: usize) -> Rect {
    if i == 0 {
        c.at(0., y, 312., 44.)
    } else {
        c.at(342., y, 182., 44.)
    }
}

pub(in crate::ui) fn allow_victory(rules: &mut MatchRules, victory: VictoryCondition) {
    rules.final_age = rules
        .final_age
        .max(victory.minimum_final_age())
        .max(rules.start_age);
}

pub(in crate::ui) fn open(ui: &Ui, c: Canvas, rules: MatchRules, shown: &mut bool) {
    if action_button(
        ui,
        c.at(0., 0., 155., 40.),
        "Match rules",
        None,
        false,
        true,
    ) {
        *shown = true;
    }
    let summary = if rules == MatchRules::default() {
        "All ages · Standard stock and pace · No peace".to_owned()
    } else {
        let pace = if rules.fast_economy { "Fast" } else { "Normal" };
        format!(
            "Ages {}–{} · {:?} · {} min peace · {pace}",
            rules.start_age,
            rules.final_age,
            rules.stock,
            rules.peace.ticks(1) / 60
        )
    };
    notice(ui, c.at(164., 0., 360., 40.), &summary, 15. * c.scale);
}

fn age(ui: &Ui, c: Canvas, label: &str, value: &mut u8, min: u8, editable: bool) {
    let s = c.scale;
    ui.painter().text(
        c.at(0., 0., 170., 39.).left_center(),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(18. * s),
        TEXT,
    );
    if editable {
        for (x, up, verb) in [(178., false, "Earlier"), (481., true, "Later")] {
            let enabled = if up {
                usize::from(*value) < AGE_NAMES.len()
            } else {
                *value > min
            };
            let name = format!("{verb} {}", label.to_lowercase());
            let rect = c.at(x, 0., 43., 39.);
            let response = if enabled {
                button(ui, rect, &name).on_hover_text(&name)
            } else {
                ui.interact(rect, ui.id().with(&name), Sense::hover())
                    .on_hover_text("Limit for this match")
            };
            if enabled && response.clicked() {
                if up {
                    *value += 1;
                } else {
                    *value -= 1;
                }
            }
            let ink = if !enabled {
                LINE
            } else if response.hovered() {
                PALE
            } else {
                GOLD
            };
            let dx = if up { 5. } else { -5. };
            let tip = rect.center() + vec2(dx * 0.5, 0.) * s;
            for dy in [-8., 8.] {
                ui.painter()
                    .line_segment([tip, tip + vec2(-dx, dy) * s], Stroke::new(2., ink));
            }
        }
    }
    let word = format!("{} · {}", value, AGE_NAMES[usize::from(*value) - 1]);
    title(ui, c.at(222., 0., 258., 39.), &word, 19. * s, PALE, true);
}

pub(in crate::ui) fn panel(
    ui: &Ui,
    c: Canvas,
    rules: &mut MatchRules,
    victory: VictoryCondition,
    editable: bool,
    shown: &mut bool,
) {
    let s = c.scale;
    heading(ui, c.at(0., 0., 524., 30.), "Match rules", s, false);
    age(
        ui,
        c.offset(0., 39.),
        "Starting age",
        &mut rules.start_age,
        1,
        editable,
    );
    allow_victory(rules, victory);
    let min = victory.minimum_final_age().max(rules.start_age);
    age(
        ui,
        c.offset(0., 85.),
        "Final age",
        &mut rules.final_age,
        min,
        editable,
    );
    let floor = AGE_NAMES[usize::from(min) - 1];
    let mode = victory.label();
    let hint = format!(
        "Earlier discoveries are granted. For this start and {mode} victory, the final age must be {floor} or later."
    );
    notice(ui, c.at(0., 127., 524., 40.), &hint, 15. * s);
    fn row<T: Copy + Eq>(
        ui: &Ui,
        c: Canvas,
        label: &str,
        value: &mut T,
        choices: &[(T, &str, &str)],
        editable: bool,
    ) {
        ui.painter().text(
            c.at(0., 0., 172., 38.).left_center(),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(18. * c.scale),
            TEXT,
        );
        let cell = c.at(178., 0., 346., 38.);
        if editable {
            segments(ui, cell, choices, value, true);
        }
        let (_, name, hint) = choices.iter().find(|(v, _, _)| *v == *value).unwrap();
        if !editable {
            title(ui, cell, name, 18. * c.scale, PALE, true);
        }
        notice(ui, c.at(0., 39., 524., 32.), hint, 15. * c.scale);
    }
    row(
        ui,
        c.offset(0., 181.),
        "Starting stock",
        &mut rules.stock,
        &[
            (
                StartingStock::Standard,
                "Standard",
                "200 food, 300 wood and your empire’s usual bonus.",
            ),
            (
                StartingStock::Stocked,
                "Stocked",
                "Add 250 of each resource to the usual start.",
            ),
            (
                StartingStock::Rich,
                "Rich",
                "Add 500 of each resource to the usual start.",
            ),
        ],
        editable,
    );
    row(
        ui,
        c.offset(0., 263.),
        "Initial peace",
        &mut rules.peace,
        &[
            (Peace::Off, "None", "Fighting can start immediately."),
            (
                Peace::FiveMinutes,
                "5 min",
                "Build and move for five minutes without attacks, missile launches or captures.",
            ),
            (
                Peace::TenMinutes,
                "10 min",
                "Build and move for ten minutes without attacks, missile launches or captures.",
            ),
        ],
        editable,
    );
    row(
        ui,
        c.offset(0., 345.),
        "Economy",
        &mut rules.fast_economy,
        &[
            (false, "Normal", "Usual income and research time."),
            (
                true,
                "Fast",
                "Double income and research speed. Units move at the usual pace.",
            ),
        ],
        editable,
    );
    if action_button(
        ui,
        c.at(0., 435., 200., 42.),
        "Match setup",
        None,
        false,
        true,
    ) {
        *shown = false;
    }
    if editable
        && action_button(
            ui,
            c.at(320., 435., 204., 42.),
            "Reset rules",
            None,
            false,
            *rules != MatchRules::default(),
        )
    {
        *rules = MatchRules::default();
    }
}
