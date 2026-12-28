//! Numbers that hold still.
//!
//! In most typefaces a `1` is narrower than an `8`, so a value that changes while you drag
//! would wobble from side to side. The functions here give every digit the same width.

use crate::theme::text;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, vec2};

/// Paint `value` (something like `"-6.2 dB"`) with `anchor` of the text at `position`.
/// Returns the rectangle the text covers.
pub fn paint(
    painter: &Painter,
    position: Pos2,
    anchor: Align2,
    value: &str,
    color: Color32,
) -> Rect {
    let font = font();
    let (digit_width, height) = painter.fonts_mut(|fonts| {
        let widest = ('0'..='9').map(|digit| fonts.glyph_width(&font, digit)).fold(0.0, f32::max);
        (widest, fonts.row_height(&font))
    });
    let advances: Vec<(char, f32, f32)> = value
        .chars()
        .map(|character| {
            let own_width = painter.fonts_mut(|fonts| fonts.glyph_width(&font, character));
            let cell = if character.is_ascii_digit() { digit_width } else { own_width };
            (character, cell, own_width)
        })
        .collect();
    let total: f32 = advances.iter().map(|(_, cell, _)| cell).sum();
    let rect = anchor.anchor_size(position, vec2(total, height));

    let mut x = rect.left();
    for (character, cell, own_width) in advances {
        if !character.is_whitespace() {
            // Every character is centred in its cell, so a narrow digit sits in the middle of
            // the space a wide one would fill.
            let at = Pos2::new(x + (cell - own_width) / 2.0, rect.top());
            painter.text(at, Align2::LEFT_TOP, character, font.clone(), color);
        }
        x += cell;
    }
    rect
}

/// How wide [`paint`] makes `value`.
pub fn width(painter: &Painter, value: &str) -> f32 {
    let font = font();
    painter.fonts_mut(|fonts| {
        let widest = ('0'..='9').map(|digit| fonts.glyph_width(&font, digit)).fold(0.0, f32::max);
        value
            .chars()
            .map(|character| {
                if character.is_ascii_digit() {
                    widest
                } else {
                    fonts.glyph_width(&font, character)
                }
            })
            .sum()
    })
}

/// The font of value readouts.
pub fn font() -> FontId {
    FontId::proportional(text::VALUE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use egui::Context;

    #[test]
    fn all_digits_take_the_same_room() {
        let ctx = Context::default();
        Theme::default().apply(&ctx);
        let mut widths = (0.0, 0.0, 0.0);
        let output = ctx.run_ui(Default::default(), |ui| {
            let painter = ui.painter();
            widths = (width(painter, "111.1"), width(painter, "888.8"), width(painter, "8"));
        });
        output.drop_without_applying_deltas();
        assert!(widths.2 > 3.0, "the font is installed");
        assert_eq!(widths.0, widths.1);
    }
}
