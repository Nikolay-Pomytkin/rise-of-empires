//! How a match in the player's history went, as four charts: population,
//! army, land held and income. One line per player in the colour they had,
//! the values at the time under the pointer, and each player's age
//! advances marked along the bottom (`shared::figures::Timeline`).

use bevy_egui::egui;
use egui::{pos2, vec2, Color32, Pos2, Rect, Stroke};
use shared::figures::Timeline;

use super::theme::palette;

/// The charts, in the order the timeline's values hold them.
pub const CHARTS: [&str; 4] = ["Population", "Army", "Land held", "Income a minute"];
/// Which of [`CHARTS`] is land, kept in thousandths of the map.
const LAND: usize = 2;

const TITLE_HEIGHT: f32 = 20.0;
const LEFT: f32 = 44.0;
const BOTTOM: f32 = 30.0;
/// How near the pointer must be to an age mark, in points, to name it.
const MARK_REACH: f32 = 6.0;

/// A player's line.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub player: u8,
    pub name: String,
    pub colour: Color32,
}

/// A value as a chart reads it: land as a share of the map.
pub fn shown(chart: usize, value: u32) -> String {
    if chart == LAND {
        format!("{:.1}%", value as f32 / 10.0)
    } else {
        grouped(value)
    }
}

/// 12,345.
pub fn grouped(value: u32) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Minutes and seconds of match time: 34:05, or 1:02:09.
pub fn clock(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The top of a chart's scale: the next round number at or over `most`.
pub fn ceiling(most: u32) -> u32 {
    if most == 0 {
        return 10;
    }
    let mut step = 1u64;
    while step * 10 <= u64::from(most) {
        step *= 10;
    }
    let most = u64::from(most);
    let top = [1, 2, 5, 10]
        .into_iter()
        .map(|times| step * times)
        .find(|top| *top >= most)
        .unwrap_or(step * 10);
    top.min(u64::from(u32::MAX)) as u32
}

/// The largest value `chart` reaches.
fn most(timeline: &Timeline, chart: usize) -> u32 {
    timeline
        .samples
        .iter()
        .flat_map(|sample| sample.values.iter().map(move |values| values[chart]))
        .max()
        .unwrap_or(0)
}

/// Draw one chart, `size` big. `age_name` names an age by its place.
pub fn chart(
    ui: &mut egui::Ui,
    timeline: &Timeline,
    chart: usize,
    lines: &[Line],
    age_name: &dyn Fn(u8) -> String,
    size: egui::Vec2,
) {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_black_alpha(70));
    painter.text(
        rect.min + vec2(8.0, 4.0),
        egui::Align2::LEFT_TOP,
        CHARTS[chart],
        egui::FontId::proportional(13.0),
        palette::GOLD,
    );
    let plot = Rect::from_min_max(
        pos2(rect.left() + LEFT, rect.top() + TITLE_HEIGHT + 4.0),
        pos2(rect.right() - 10.0, rect.bottom() - BOTTOM),
    );
    let Some(last) = timeline.samples.last() else {
        painter.text(
            plot.center(),
            egui::Align2::CENTER_CENTER,
            "Nothing to show yet",
            egui::FontId::proportional(12.0),
            palette::PARCHMENT_DIM,
        );
        return;
    };
    let span = last.at.max(1) as f32;
    let top = ceiling(most(timeline, chart)) as f32;
    let x = |at: u32| plot.left() + plot.width() * (at as f32 / span);
    let y = |value: u32| plot.bottom() - plot.height() * (value as f32 / top).min(1.0);

    // The scale: nought, half and the top.
    let faint = Stroke::new(1.0_f32, Color32::from_white_alpha(18));
    for share in [0.0_f32, 0.5, 1.0] {
        let at = plot.bottom() - plot.height() * share;
        painter.line_segment([pos2(plot.left(), at), pos2(plot.right(), at)], faint);
        painter.text(
            pos2(plot.left() - 6.0, at),
            egui::Align2::RIGHT_CENTER,
            shown(chart, (top * share) as u32),
            egui::FontId::proportional(10.5),
            palette::PARCHMENT_DIM,
        );
    }
    // Minutes along the bottom.
    for quarter in 0..=4u32 {
        let at = (span as u32) * quarter / 4;
        // The last one ends at the chart's edge, which would cut it.
        let (shift, align) = if quarter == 4 {
            (8.0, egui::Align2::RIGHT_TOP)
        } else {
            (0.0, egui::Align2::CENTER_TOP)
        };
        painter.text(
            pos2(x(at) + shift, plot.bottom() + 3.0),
            align,
            clock(at),
            egui::FontId::proportional(10.0),
            palette::PARCHMENT_DIM,
        );
    }

    for (index, player) in timeline.players.iter().enumerate() {
        let Some(line) = lines.iter().find(|line| line.player == *player) else {
            continue;
        };
        let points: Vec<Pos2> = timeline
            .samples
            .iter()
            .filter_map(|sample| Some(pos2(x(sample.at), y(sample.values.get(index)?[chart]))))
            .collect();
        if points.len() == 1 {
            painter.circle_filled(points[0], 2.5, line.colour);
        } else {
            painter.add(egui::Shape::line(points, Stroke::new(2.0_f32, line.colour)));
        }
    }

    // Each age reached, a mark along the bottom in the player's colour.
    let marks: Vec<(Pos2, &Line, u8, u32)> = timeline
        .ages
        .iter()
        .filter_map(|mark| {
            let line = lines.iter().find(|line| line.player == mark.player)?;
            Some((
                pos2(x(mark.at), plot.bottom() + 20.0),
                line,
                mark.age,
                mark.at,
            ))
        })
        .collect();
    for (at, line, _, _) in &marks {
        let tip = [
            *at + vec2(0.0, -4.0),
            *at + vec2(-3.5, 3.0),
            *at + vec2(3.5, 3.0),
        ];
        painter.add(egui::Shape::convex_polygon(
            tip.to_vec(),
            line.colour,
            Stroke::new(1.0_f32, Color32::from_black_alpha(160)),
        ));
    }

    let Some(pointer) = response.hover_pos() else {
        return;
    };
    // An age mark under the pointer names itself.
    if let Some((_, line, age, at)) = marks
        .iter()
        .find(|(mark, ..)| mark.distance(pointer) <= MARK_REACH)
    {
        response.on_hover_text(format!(
            "{} reached the {} at {}",
            line.name,
            age_name(*age),
            clock(*at)
        ));
        return;
    }
    if !plot.expand2(vec2(0.0, 4.0)).contains(pointer) {
        return;
    }
    // Otherwise the values at the sample nearest the pointer.
    let seconds = ((pointer.x - plot.left()) / plot.width()).clamp(0.0, 1.0) * span;
    let Some(sample) = timeline
        .samples
        .iter()
        .min_by_key(|sample| ((sample.at as f32 - seconds).abs() * 10.0) as u64)
    else {
        return;
    };
    painter.line_segment(
        [
            pos2(x(sample.at), plot.top()),
            pos2(x(sample.at), plot.bottom()),
        ],
        Stroke::new(1.0_f32, Color32::from_white_alpha(60)),
    );
    let mut rows: Vec<(&Line, u32)> = timeline
        .players
        .iter()
        .enumerate()
        .filter_map(|(index, player)| {
            let line = lines.iter().find(|line| line.player == *player)?;
            Some((line, sample.values.get(index)?[chart]))
        })
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    response.on_hover_ui_at_pointer(|ui| {
        ui.label(
            egui::RichText::new(format!("{} at {}", CHARTS[chart], clock(sample.at)))
                .color(palette::GOLD),
        );
        for (line, value) in rows {
            ui.horizontal(|ui| {
                let (swatch, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().rect_filled(swatch, 2.0, line.colour);
                ui.label(format!("{}: {}", line.name, shown(chart, value)));
            });
        }
    });
}

/// The names beside their colours, once for all four charts.
pub fn legend(ui: &mut egui::Ui, lines: &[Line]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        for line in lines {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (swatch, _) = ui.allocate_exact_size(vec2(14.0, 4.0), egui::Sense::hover());
                ui.painter().rect_filled(swatch, 1.0, line.colour);
                ui.label(
                    egui::RichText::new(&line.name)
                        .size(13.0)
                        .color(palette::PARCHMENT),
                );
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scale_tops_out_at_a_round_number() {
        assert_eq!(ceiling(0), 10);
        assert_eq!(ceiling(7), 10);
        assert_eq!(ceiling(10), 10);
        assert_eq!(ceiling(11), 20);
        assert_eq!(ceiling(48), 50);
        assert_eq!(ceiling(51), 100);
        assert_eq!(ceiling(180), 200);
        assert_eq!(ceiling(4_100), 5_000);
        assert_eq!(ceiling(u32::MAX), u32::MAX);
    }

    #[test]
    fn values_read_as_a_player_would_say_them() {
        assert_eq!(shown(0, 1_234_567), "1,234,567");
        assert_eq!(shown(0, 999), "999");
        assert_eq!(shown(LAND, 123), "12.3%");
        assert_eq!(clock(65), "1:05");
        assert_eq!(clock(3_729), "1:02:09");
        assert_eq!(clock(0), "0:00");
    }
}
