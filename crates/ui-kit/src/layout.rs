//! Arranging controls: a header for the plugin's name, sections with a legend, rows and
//! columns.
//!
//! These are small helpers on top of egui's own layout (`ui.horizontal`, `ui.vertical`,
//! `egui::Grid`), which you can mix in freely. What they add is alignment: in a [`row`],
//! everything lines up on the labels of the controls, whatever the sizes of the controls and
//! however they are grouped.

use crate::theme::{Theme, mix, space, text};
use egui::{
    Align, Align2, Color32, FontId, Id, InnerResponse, Layout, Painter, Rangef, Sense, Ui, Vec2,
    pos2, vec2,
};

/// The faceplate everything sits on: fills the whole window with the theme's plate colour and
/// keeps a margin around the contents. Call it once, around everything else.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::{Knob, header, plate};
///
/// plate(ui, |ui| {
///     header(ui, "My plugin", "");
///     Knob::new(0.5).label("Mix").show(ui);
/// });
/// # });
/// ```
///
/// (In a plugin, `plugin_kit::editor` already does this for you.)
pub fn plate<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let theme = Theme::of(ui.ctx());
    egui::Frame::new()
        .fill(theme.plate)
        .inner_margin(space::EDGE)
        .show(ui, |ui| {
            // Cover the whole window, also when the contents are smaller.
            ui.set_min_size(ui.available_size());
            add_contents(ui)
        })
        .inner
}

/// The top of a plugin window: its name on the left, a quiet note (version, preset name) on
/// the right, and a line underneath.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// ui_kit::header(ui, "Starter Gain", "v0.1.0");
/// # });
/// ```
pub fn header(ui: &mut Ui, title: &str, note: &str) {
    let theme = Theme::of(ui.ctx());
    let size = vec2(ui.available_width(), text::TITLE + 12.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let middle = rect.center().y - 2.0;
        painter.text(
            pos2(rect.left(), middle),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(text::TITLE),
            theme.ink,
        );
        painter.text(
            pos2(rect.right(), middle + 1.0),
            Align2::RIGHT_CENTER,
            note,
            FontId::proportional(text::SMALL),
            theme.ink_soft,
        );
        engraved_line(painter, &theme, rect.x_range(), rect.bottom() - 1.0);
    }
    ui.add_space(space::GAP);
}

/// Controls side by side, lined up on their labels, whatever their sizes.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::{Knob, row};
///
/// row(ui, |ui| {
///     Knob::new(0.5).large().label("Cutoff").show(ui);
///     Knob::new(0.2).small().label("Resonance").show(ui); // its label is level with "Cutoff"
/// });
/// # });
/// ```
///
/// (`ui.horizontal` centres its contents instead, which puts the labels of a large and a small
/// knob at different heights.)
pub fn row<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    // To line things up at the bottom, the height of the row has to be known before it is
    // drawn. It is remembered from the previous frame; the very first frame is drawn twice.
    let id = ui.next_auto_id().with("row height");
    let known_height = ui.data(|data| data.get_temp::<f32>(id));
    let size = vec2(ui.available_width(), known_height.unwrap_or(0.0));
    let enclosing_row = ui.data(|data| data.get_temp::<RowInfo>(row_info_id()));

    let result = ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::BOTTOM), |ui| {
        // Sections in this row want to know where its top is: see `section`.
        let info = RowInfo { ui: ui.scope_id(), top: ui.max_rect().top() };
        ui.data_mut(|data| {
            data.insert_temp(row_info_id(), info);
            data.remove::<LegendLine>(legend_line_id());
        });
        // Where the row ends, noted now: contents that do not fit would push the edge out.
        let row_end = ui.max_rect().right();
        let inner = add_contents(ui);

        // If the row ends with a section, its legend line runs on to the end of the row.
        let last_line = ui
            .data(|data| data.get_temp::<LegendLine>(legend_line_id()))
            .filter(|line| line.row == ui.scope_id() && line.next == ui.cursor().left());
        if let Some(line) = last_line {
            run_line_on(ui, line.y, line.end, row_end);
        }
        inner
    });

    ui.data_mut(|data| match enclosing_row {
        Some(info) => {
            data.insert_temp(row_info_id(), info);
        }
        None => data.remove::<RowInfo>(row_info_id()),
    });
    let height = result.response.rect.height();
    if known_height != Some(height) {
        ui.data_mut(|data| data.insert_temp(id, height));
        ui.ctx().request_discard("ui-kit row measured its height");
    }
    result.inner
}

/// Things stacked from top to bottom that a surrounding [`row`] treats as one item.
///
/// (`ui.vertical` does the stacking too, but always sticks to the top of the row.)
pub fn column<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    block(ui, add_contents).inner
}

/// A group of controls that belong together, under a small legend with a line.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::{Knob, row, section};
///
/// row(ui, |ui| {
///     section(ui, "Filter", |ui| {
///         row(ui, |ui| {
///             Knob::new(0.5).large().label("Cutoff").show(ui);
///             Knob::new(0.2).label("Resonance").show(ui);
///         });
///     });
///     section(ui, "Output", |ui| {
///         Knob::new(0.8).label("Level").show(ui);
///     });
/// });
/// # });
/// ```
///
/// A section is as wide as its contents. Sections that share a [`row`] have their legends at
/// the same height and their controls on the same line, even if one is taller than the other.
///
/// The line next to the legend runs on to the edge of whatever the section is in (the window,
/// a [`column()`]); in a row, the line of the last section does. That way a window full of
/// sections still ends on one clean edge, without any measuring.
pub fn section<R>(ui: &mut Ui, legend: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let theme = Theme::of(ui.ctx());
    // Directly inside a row, the legend goes to the top of the row, while the section itself
    // (like everything in a row) sits at the bottom.
    let row_top = ui
        .data(|data| data.get_temp::<RowInfo>(row_info_id()))
        .filter(|row| row.ui == ui.scope_id())
        .map(|row| row.top);

    let result = block(ui, |ui| {
        let font = FontId::proportional(text::SMALL);
        let galley = ui.painter().layout_no_wrap(legend.to_owned(), font, theme.ink_soft);
        let legend_size = vec2(galley.size().x, text::SMALL + 6.0);
        let (reserved, _) = ui.allocate_exact_size(legend_size, Sense::hover());

        let inner = add_contents(ui);

        // Only now is it known how wide the section is, and so how long its line must be.
        let legend_rect =
            reserved.translate(vec2(0.0, row_top.map_or(0.0, |top| top - reserved.top())));
        let right = ui.min_rect().right();
        let painter = ui.painter();
        painter.galley(legend_rect.left_top(), galley, theme.ink_soft);
        let line_from = legend_rect.right() + 6.0;
        let line_y = legend_rect.center().y + 0.5;
        if right > line_from {
            engraved_line(painter, &theme, Rangef::new(line_from, right), line_y);
        }
        (inner, line_y, right.max(line_from))
    });
    let (inner, line_y, line_end) = result.inner;
    // Room before whatever comes next: to the right in a row, below in a column.
    ui.add_space(space::SECTION - space::GAP);

    if row_top.is_some() {
        // Only the last section of a row runs its line on, and only the row knows which one
        // that is: leave a note for it.
        let line =
            LegendLine { row: ui.scope_id(), y: line_y, end: line_end, next: ui.cursor().left() };
        ui.data_mut(|data| data.insert_temp(legend_line_id(), line));
    } else if ui.layout().is_vertical() {
        run_line_on(ui, line_y, line_end, ui.max_rect().right());
    }
    inner
}

/// Continue the legend line of a section from `from` to `to`.
fn run_line_on(ui: &Ui, y: f32, from: f32, to: f32) {
    if to > from {
        engraved_line(ui.painter(), &Theme::of(ui.ctx()), Rangef::new(from, to), y);
    }
}

/// A line that looks cut into the plate: a dark edge with a light edge below it.
pub fn engraved_line(painter: &Painter, theme: &Theme, x: impl Into<Rangef>, y: f32) {
    let x = x.into();
    let y = y.round() + 0.5;
    let light = if theme.is_dark() { 0.07 } else { 0.55 };
    painter.hline(x, y, (1.0, theme.groove));
    painter.hline(x, y + 1.0, (1.0, mix(theme.plate, Color32::WHITE, light)));
}

/// What a [`row`] tells the things directly inside it.
#[derive(Debug, Clone, Copy)]
struct RowInfo {
    /// The `Ui` of the row, to recognise its direct children.
    ui: Id,
    top: f32,
}

fn row_info_id() -> Id {
    Id::unique("ui-kit-enclosing-row")
}

/// What a [`section`] tells the [`row`] it is directly inside: where its legend line stopped.
#[derive(Debug, Clone, Copy)]
struct LegendLine {
    /// The `Ui` of the row.
    row: Id,
    y: f32,
    end: f32,
    /// Where the next thing in the row would go. If that is still the same when the row is
    /// done, nothing came after the section.
    next: f32,
}

fn legend_line_id() -> Id {
    Id::unique("ui-kit-legend-line")
}

/// Lay out `add_contents` from top to bottom as one block whose size is remembered from the
/// previous frame. Knowing its size in advance is what lets a surrounding layout align it like
/// a single widget.
fn block<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let id = ui.next_auto_id().with("block size");
    let known_size = ui.data(|data| data.get_temp::<Vec2>(id));
    // Not known yet: offer all the room there is, as `ui.vertical` would.
    let size = known_size.unwrap_or_else(|| vec2(ui.available_width(), 0.0));
    let result = ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), add_contents);
    let new_size = result.response.rect.size();
    if known_size != Some(new_size) {
        ui.data_mut(|data| data.insert_temp(id, new_size));
        ui.ctx().request_discard("ui-kit block measured its size");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;
    use crate::{Knob, Toggle};
    use egui::Rect;

    #[test]
    fn a_row_lines_controls_up_at_the_bottom() {
        let mut stage = Stage::new();
        let mut bottoms = (0.0, 0.0);
        for _ in 0..3 {
            stage.frame(|ui| {
                row(ui, |ui| {
                    let small = Knob::new(0.5).small().show(ui);
                    let large = Knob::new(0.5).large().show(ui);
                    bottoms = (small.response.rect.bottom(), large.response.rect.bottom());
                });
            });
        }
        assert_eq!(bottoms.0, bottoms.1, "both knobs sit on the same line");
    }

    #[test]
    fn a_row_shrinks_again_when_its_contents_do() {
        let mut stage = Stage::new();
        let mut heights = Vec::new();
        for large in [true, true, false, false] {
            // egui may run a frame twice (that is what `request_discard` asks for), so only
            // the height at the end of each frame counts.
            let mut height = 0.0;
            stage.frame(|ui| {
                let top = ui.cursor().top();
                row(ui, |ui| {
                    let knob = Knob::new(0.5);
                    if large {
                        knob.large().show(ui)
                    } else {
                        knob.small().show(ui)
                    };
                });
                height = ui.cursor().top() - top;
            });
            heights.push(height);
        }
        assert_eq!(heights[0], heights[1], "right from the first frame: {heights:?}");
        assert!(heights[2] < heights[1] - 20.0, "smaller at once: {heights:?}");
        assert_eq!(heights[2], heights[3]);
    }

    #[test]
    fn a_section_is_as_wide_as_its_contents() {
        let mut stage = Stage::new();
        let (mut section_width, mut knob_width) = (0.0, 0.0);
        for _ in 0..3 {
            stage.frame(|ui| {
                ui.horizontal(|ui| {
                    let before = ui.min_rect().width();
                    section(ui, "Filter", |ui| {
                        knob_width = Knob::new(0.5).show(ui).response.rect.width();
                    });
                    section_width = ui.min_rect().width() - before;
                });
            });
        }
        assert!(section_width >= knob_width && section_width < 110.0, "width: {section_width}");
    }

    /// A section with one knob in it. Returns the area the section takes up.
    fn knob_in_section(ui: &mut Ui) -> Rect {
        Knob::new(0.5).show(ui);
        ui.min_rect()
    }

    /// Where the legend line ends of the section that takes up `area`.
    fn legend_line_end(shapes: &[egui::Shape], area: Rect) -> f32 {
        // The horizontal lines at the height of the legend, as (left, right).
        let height_of_legend = area.top()..area.top() + 20.0;
        let lines: Vec<(f32, f32)> = shapes
            .iter()
            .filter_map(|shape| match shape {
                egui::Shape::LineSegment { points: [a, b], .. }
                    if a.y == b.y && height_of_legend.contains(&a.y) =>
                {
                    Some((a.x.min(b.x), a.x.max(b.x)))
                }
                _ => None,
            })
            .collect();
        // The line starts inside the section, and may be continued by a second piece.
        let mut end = area.left();
        for _ in 0..lines.len() {
            for (left, right) in &lines {
                let continues = if end == area.left() { *left >= end } else { *left <= end };
                if continues && *left < area.right().max(end + 0.5) && *right > end {
                    end = *right;
                }
            }
        }
        end
    }

    #[test]
    fn the_last_section_of_a_row_runs_its_line_to_the_end_of_the_row() {
        let mut stage = Stage::new();
        let (mut first, mut second, mut row_end) = (Rect::NOTHING, Rect::NOTHING, 0.0);
        let mut shapes = Vec::new();
        for _ in 0..4 {
            shapes = stage.frame_shapes(|ui| {
                row_end = ui.max_rect().right();
                row(ui, |ui| {
                    first = section(ui, "First", knob_in_section);
                    second = section(ui, "Second", knob_in_section);
                });
            });
        }
        // The first line stops where its section does, and leaves a gap before the second.
        let first_line = legend_line_end(&shapes, first);
        assert_eq!(first_line, first.right());
        assert!(second.left() > first.right(), "the sections do not touch");
        // The second one goes all the way.
        let second_line = legend_line_end(&shapes, second);
        assert!(row_end > second.right() + 100.0, "there is room to run on");
        assert_eq!(second_line, row_end);
    }

    #[test]
    fn a_section_that_is_not_last_in_its_row_keeps_its_line_short() {
        let mut stage = Stage::new();
        let (mut only, mut row_end) = (Rect::NOTHING, 0.0);
        let mut shapes = Vec::new();
        for _ in 0..4 {
            shapes = stage.frame_shapes(|ui| {
                row_end = ui.max_rect().right();
                row(ui, |ui| {
                    only = section(ui, "Section", knob_in_section);
                    Knob::new(0.5).show(ui); // something after the section
                });
            });
        }
        assert_eq!(legend_line_end(&shapes, only), only.right());
        assert!(row_end > only.right() + 200.0, "although there was room to run on");
    }

    #[test]
    fn a_row_that_is_too_full_does_not_draw_lines_out_of_the_window() {
        let mut stage = Stage::new();
        let mut last = Rect::NOTHING;
        let mut shapes = Vec::new();
        for _ in 0..4 {
            shapes = stage.frame_shapes(|ui| {
                // Room for two knobs, and three sections to fit in.
                ui.set_max_width(150.0);
                row(ui, |ui| {
                    section(ui, "One", knob_in_section);
                    section(ui, "Two", knob_in_section);
                    last = section(ui, "Three", knob_in_section);
                });
            });
        }
        assert!(last.right() > 150.0, "the last section sticks out");
        assert_eq!(legend_line_end(&shapes, last), last.right());
    }

    #[test]
    fn stacked_sections_get_lines_of_the_same_length() {
        let mut stage = Stage::new();
        let (mut wide, mut narrow) = (Rect::NOTHING, Rect::NOTHING);
        let mut shapes = Vec::new();
        for _ in 0..4 {
            shapes = stage.frame_shapes(|ui| {
                row(ui, |ui| {
                    column(ui, |ui| {
                        wide = section(ui, "Wide", |ui| {
                            row(ui, |ui| {
                                Knob::new(0.5).show(ui);
                                Knob::new(0.5).show(ui);
                            });
                            ui.min_rect()
                        });
                        narrow = section(ui, "Narrow", knob_in_section);
                    });
                    Knob::new(0.5).show(ui);
                });
            });
        }
        assert!(narrow.right() < wide.right() - 50.0, "one is narrower than the other");
        assert_eq!(legend_line_end(&shapes, wide), wide.right(), "the column, not the window");
        assert_eq!(legend_line_end(&shapes, narrow), wide.right());
    }

    #[test]
    fn sections_in_a_row_share_a_label_line_and_stay_put_when_stacked() {
        let mut stage = Stage::new();
        let mut bottoms = (0.0, 0.0);
        let mut stacked = (0.0, 0.0);
        for _ in 0..4 {
            stage.frame(|ui| {
                // A tall section next to a short one: the controls end on the same line.
                row(ui, |ui| {
                    section(ui, "Tall", |ui| {
                        bottoms.0 = Knob::new(0.5).large().show(ui).response.rect.bottom();
                    });
                    section(ui, "Short", |ui| {
                        bottoms.1 = Toggle::new(true).inline().show(ui).response.rect.bottom();
                    });
                    // Sections stacked inside a column are not children of the row: each
                    // keeps its own place.
                    column(ui, |ui| {
                        section(ui, "Upper", |ui| {
                            stacked.0 = Knob::new(0.5).small().show(ui).response.rect.bottom();
                        });
                        section(ui, "Lower", |ui| {
                            stacked.1 = Knob::new(0.5).small().show(ui).response.rect.top();
                        });
                    });
                });
            });
        }
        assert!((bottoms.0 - bottoms.1).abs() > 30.0, "an inline switch has no label below it");
        assert!(stacked.1 > stacked.0 + 40.0, "the lower section is below the upper one");
    }
}
