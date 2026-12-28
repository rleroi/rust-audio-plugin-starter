//! A piano keyboard to click on.

use crate::theme::{Theme, mix};
use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::ops::RangeInclusive;

/// How wide and how long a black key is, compared to a white one.
const BLACK_WIDTH: f32 = 0.6;
const BLACK_LENGTH: f32 = 0.62;

/// A piano keyboard: shows which keys are sounding, and plays notes when clicked.
///
/// The widget does not make sound. It reports which key the mouse pressed and which it let
/// go; drag across the keys for a run of notes. What to do with that is up to you: an
/// instrument marks the keys in a `dsp_kit::keys::HeldKeys`, which its DSP plays.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::Keyboard;
///
/// let sounding = [60, 64, 67];
/// // Four octaves from C2 (MIDI key 36). Middle C is 60.
/// let keys = Keyboard::new(36..=84).lit(|key| sounding.contains(&key)).show(ui);
/// if let Some(key) = keys.released {
///     // stop the note
/// # let _ = key;
/// }
/// if let Some(key) = keys.pressed {
///     // start the note
/// # let _ = key;
/// }
/// # });
/// ```
#[must_use = "call `.show(ui)` to draw the keyboard"]
pub struct Keyboard<'a> {
    first: u8,
    last: u8,
    lit: Option<Box<dyn Fn(u8) -> bool + 'a>>,
    marked: Option<Box<dyn Fn(u8) -> bool + 'a>>,
    accent: Option<Color32>,
    height: f32,
    width: Option<f32>,
}

/// What the user did on a [`Keyboard`] during this frame. Keys are MIDI key numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyboardResponse {
    /// The key that went down. Handle `released` first: when the mouse slides from one key
    /// to the next, both are set.
    pub pressed: Option<u8>,
    /// The key that was let go.
    pub released: Option<u8>,
    /// The key the mouse is holding down.
    pub held: Option<u8>,
}

impl<'a> Keyboard<'a> {
    /// A keyboard with the given MIDI keys. Both ends are moved outwards to a white key.
    pub fn new(keys: RangeInclusive<u8>) -> Self {
        let mut first = (*keys.start()).min(127);
        let mut last = (*keys.end()).clamp(first, 127);
        if is_black(first) {
            first -= 1;
        }
        if is_black(last) {
            last += 1;
        }
        Self { first, last, lit: None, marked: None, accent: None, height: 64.0, width: None }
    }

    /// Which keys to light up: the ones that are sounding.
    pub fn lit(mut self, lit: impl Fn(u8) -> bool + 'a) -> Self {
        self.lit = Some(Box::new(lit));
        self
    }

    /// Which keys to mark with a dot: for a second kind of information, such as the keys
    /// that are held while other notes sound.
    pub fn marked(mut self, marked: impl Fn(u8) -> bool + 'a) -> Self {
        self.marked = Some(Box::new(marked));
        self
    }

    /// The colour of a lit key.
    pub fn accent(mut self, accent: Color32) -> Self {
        self.accent = Some(accent);
        self
    }

    /// Height in points.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Width in points. Without it the keyboard fills the available width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Draw the keyboard and report what the user did.
    pub fn show(self, ui: &mut Ui) -> KeyboardResponse {
        let theme = Theme::of(ui.ctx());
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, self.height), Sense::click_and_drag());
        let layout = Layout { rect, first: self.first, last: self.last };

        // Behaviour: the key under the pressed mouse is held. Remember it between frames
        // to tell what changed.
        let held = if response.is_pointer_button_down_on() {
            response.interact_pointer_pos().and_then(|position| layout.key_at(position))
        } else {
            None
        };
        let memory = response.id.with("held");
        let before: Option<u8> = ui.data(|data| data.get_temp(memory)).flatten();
        ui.data_mut(|data| data.insert_temp(memory, held));
        let changed = held != before;
        let result = KeyboardResponse {
            pressed: held.filter(|_| changed),
            released: before.filter(|_| changed),
            held,
        };

        // Looks: ivory and ebony on a dark bed, lit keys in the accent colour.
        if ui.is_rect_visible(rect) {
            let painter = ui.painter_at(rect);
            let accent = self.accent.unwrap_or(theme.trace);
            let (ivory, ebony) =
                (Color32::from_rgb(0xEE, 0xEB, 0xE3), Color32::from_rgb(0x1B, 0x1B, 0x1D));
            let is_lit =
                |key: u8| held == Some(key) || self.lit.as_ref().is_some_and(|lit| lit(key));
            painter.rect_filled(rect, 3.0, theme.screen);

            for black in [false, true] {
                for key in (self.first..=self.last).filter(|key| is_black(*key) == black) {
                    let Some(key_rect) = layout.key_rect(key) else { continue };
                    let base = if black { ebony } else { ivory };
                    let color = if is_lit(key) { mix(base, accent, 0.85) } else { base };
                    let shape = key_rect.shrink2(vec2(0.5, 0.0));
                    let corners = CornerRadius { nw: 0, ne: 0, sw: 2, se: 2 };
                    painter.rect_filled(shape, corners, color);
                    // Every C gets a small mark, to find your way.
                    if !black && key % 12 == 0 {
                        let mark = pos2(key_rect.center().x, key_rect.bottom() - 6.0);
                        painter.circle_filled(mark, 1.5, mix(color, ebony, 0.35));
                    }
                    if !is_lit(key) && self.marked.as_ref().is_some_and(|marked| marked(key)) {
                        let dot = pos2(key_rect.center().x, key_rect.bottom() - 15.0);
                        painter.circle_filled(dot, 3.5, accent);
                    }
                }
            }
            if response.has_focus() {
                painter.rect_stroke(rect, 3.0, theme.focus_stroke(), egui::StrokeKind::Inside);
            } else {
                let edge = Stroke::new(1.0, theme.shadow());
                painter.rect_stroke(rect, 3.0, edge, egui::StrokeKind::Inside);
            }
        }
        result
    }
}

/// Is this MIDI key a black key?
fn is_black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

/// How many white keys lie below this key, counted from MIDI key 0.
fn whites_below(key: u8) -> u32 {
    const IN_OCTAVE: [u32; 12] = [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6];
    u32::from(key / 12) * 7 + IN_OCTAVE[usize::from(key % 12)]
}

/// Where the keys are: plain geometry, shared by drawing and clicking.
#[derive(Debug, Clone, Copy)]
struct Layout {
    rect: Rect,
    /// The lowest and the highest key, both white.
    first: u8,
    last: u8,
}

impl Layout {
    fn white_width(&self) -> f32 {
        let whites = whites_below(self.last) - whites_below(self.first) + 1;
        self.rect.width() / whites as f32
    }

    fn key_rect(&self, key: u8) -> Option<Rect> {
        if !(self.first..=self.last).contains(&key) {
            return None;
        }
        let white = self.white_width();
        let left = self.rect.left() + (whites_below(key) - whites_below(self.first)) as f32 * white;
        Some(if is_black(key) {
            // A black key sits on the line between two white ones.
            let size = vec2(white * BLACK_WIDTH, self.rect.height() * BLACK_LENGTH);
            Rect::from_min_size(pos2(left - size.x / 2.0, self.rect.top()), size)
        } else {
            Rect::from_min_size(pos2(left, self.rect.top()), vec2(white, self.rect.height()))
        })
    }

    /// The key at a position. Black keys lie on top of the white ones.
    fn key_at(&self, position: Pos2) -> Option<u8> {
        let hit = |key: &u8| self.key_rect(*key).is_some_and(|rect| rect.contains(position));
        let keys = self.first..=self.last;
        keys.clone()
            .filter(|key| is_black(*key))
            .find(hit)
            .or_else(|| keys.filter(|key| !is_black(*key)).find(hit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;

    fn layout() -> Layout {
        // One octave and a C: 8 white keys of 20 points.
        Layout { rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(160.0, 60.0)), first: 60, last: 72 }
    }

    #[test]
    fn white_keys_share_the_width_and_black_keys_sit_between_them() {
        let layout = layout();
        assert_eq!(layout.key_at(pos2(10.0, 50.0)), Some(60));
        assert_eq!(layout.key_at(pos2(30.0, 50.0)), Some(62));
        assert_eq!(layout.key_at(pos2(150.0, 50.0)), Some(72));
        // On the line between C and D, in the upper part: C sharp. Lower down: a white key.
        assert_eq!(layout.key_at(pos2(20.0, 10.0)), Some(61));
        assert_eq!(layout.key_at(pos2(21.0, 50.0)), Some(62));
        // No black key between E and F.
        assert_eq!(layout.key_at(pos2(59.0, 10.0)), Some(64));
        assert_eq!(layout.key_at(pos2(61.0, 10.0)), Some(65));
        assert_eq!(layout.key_at(pos2(200.0, 10.0)), None);
        assert_eq!(layout.key_rect(59), None);
    }

    #[test]
    fn a_keyboard_starts_and_ends_on_a_white_key() {
        let keyboard = Keyboard::new(61..=70);
        assert_eq!((keyboard.first, keyboard.last), (60, 71));
        let keyboard = Keyboard::new(120..=200);
        assert_eq!((keyboard.first, keyboard.last), (120, 127));
    }

    #[test]
    fn pressing_sliding_and_letting_go_report_each_key_once() {
        let mut stage = Stage::new();
        let mut seen = Vec::new();
        let mut rect = Rect::NOTHING;
        let mut frame = |stage: &mut Stage, seen: &mut Vec<KeyboardResponse>| {
            stage.frame(|ui| {
                let before = ui.cursor().min;
                let keys = Keyboard::new(60..=72).width(160.0).height(60.0).show(ui);
                rect = Rect::from_min_size(before, vec2(160.0, 60.0));
                seen.push(keys);
            });
            rect
        };
        let rect = frame(&mut stage, &mut seen);
        let at = |x: f32| rect.min + vec2(x, 50.0);

        stage.press(at(10.0));
        frame(&mut stage, &mut seen);
        frame(&mut stage, &mut seen);
        stage.move_to(at(30.0));
        frame(&mut stage, &mut seen);
        stage.release(at(30.0));
        frame(&mut stage, &mut seen);
        frame(&mut stage, &mut seen);

        let pressed: Vec<u8> = seen.iter().filter_map(|keys| keys.pressed).collect();
        let released: Vec<u8> = seen.iter().filter_map(|keys| keys.released).collect();
        assert_eq!(pressed, [60, 62]);
        assert_eq!(released, [60, 62]);
        assert_eq!(seen.last().map(|keys| keys.held), Some(None));
    }
}
