//! Colours, type sizes and spacing: the look of every plugin, defined in one place.
//!
//! The idea behind the look: a plugin window is a **faceplate** with controls on it, like a
//! piece of studio hardware. Anything that shows a signal (meters, curves, waveforms) sits in a
//! dark **screen** set into the plate.
//!
//! To restyle all plugins at once, change [`Theme::default`] here. To restyle one plugin, pass
//! your own [`Theme`] when creating its editor.

use egui::{
    Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Id, Stroke, TextStyle, Vec2,
};
use std::sync::Arc;

/// The typeface of all labels: Barlow, a face in the tradition of the lettering engraved on
/// machines and road signs. See `assets/fonts/OFL.txt` for its licence.
const FONT_NAME: &str = "Barlow-Medium";
const FONT_FILE: &[u8] = include_bytes!("../assets/fonts/Barlow-Medium.ttf");

/// All colours used by the widgets in this crate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    // --- The faceplate ---
    /// The surface that controls sit on.
    pub plate: Color32,
    /// Engraved lines: dividers, outlines, the unlit part of a knob's ring.
    pub groove: Color32,
    /// Text and knob bodies.
    pub ink: Color32,
    /// Less important text, such as value readouts.
    pub ink_soft: Color32,

    // --- Screens ---
    /// Background of a display.
    pub screen: Color32,
    /// Grid lines and unlit meter segments on a display.
    pub screen_grid: Color32,
    /// The main line drawn on a display.
    pub trace: Color32,
    /// Text on a display.
    pub screen_text: Color32,

    // --- Colour coding, as on hardware where knob caps tell you what a control does ---
    /// Loudness: gain, threshold, output.
    pub level: Color32,
    /// Time and rhythm: delay time, attack, release, rate.
    pub time: Color32,
    /// Timbre: frequency, resonance, drive.
    pub tone: Color32,
    /// Movement: modulation depth, LFO amounts.
    pub motion: Color32,

    // --- Meters ---
    pub meter_safe: Color32,
    pub meter_hot: Color32,
    pub meter_clip: Color32,
}

impl Theme {
    /// Light aluminium with black knobs. The default.
    pub const fn aluminium() -> Self {
        Self {
            plate: Color32::from_rgb(0xD7, 0xD9, 0xDC),
            groove: Color32::from_rgb(0xA9, 0xAE, 0xB5),
            ink: Color32::from_rgb(0x17, 0x19, 0x1C),
            ink_soft: Color32::from_rgb(0x4F, 0x55, 0x5D),

            screen: Color32::from_rgb(0x0F, 0x12, 0x15),
            screen_grid: Color32::from_rgb(0x27, 0x2C, 0x33),
            trace: Color32::from_rgb(0xFF, 0xB5, 0x47),
            screen_text: Color32::from_rgb(0x9A, 0xA3, 0xAD),

            level: Color32::from_rgb(0xD9, 0x44, 0x2B),
            time: Color32::from_rgb(0x2F, 0x6F, 0xDB),
            tone: Color32::from_rgb(0xC9, 0x83, 0x00),
            motion: Color32::from_rgb(0x7A, 0x4F, 0xD3),

            meter_safe: Color32::from_rgb(0x46, 0xC0, 0x78),
            meter_hot: Color32::from_rgb(0xFF, 0xB5, 0x47),
            meter_clip: Color32::from_rgb(0xFF, 0x53, 0x40),
        }
    }

    /// Dark graphite with light knobs, for those who prefer a dark plugin window.
    pub const fn graphite() -> Self {
        Self {
            plate: Color32::from_rgb(0x26, 0x29, 0x2E),
            groove: Color32::from_rgb(0x40, 0x45, 0x4D),
            ink: Color32::from_rgb(0xE8, 0xEA, 0xED),
            ink_soft: Color32::from_rgb(0x9A, 0xA1, 0xAB),

            screen: Color32::from_rgb(0x0F, 0x12, 0x15),
            screen_grid: Color32::from_rgb(0x27, 0x2C, 0x33),
            trace: Color32::from_rgb(0xFF, 0xB5, 0x47),
            screen_text: Color32::from_rgb(0x9A, 0xA3, 0xAD),

            level: Color32::from_rgb(0xF0, 0x5A, 0x3F),
            time: Color32::from_rgb(0x4D, 0x8D, 0xF5),
            tone: Color32::from_rgb(0xF0, 0xA8, 0x1E),
            motion: Color32::from_rgb(0x9B, 0x75, 0xF0),

            meter_safe: Color32::from_rgb(0x46, 0xC0, 0x78),
            meter_hot: Color32::from_rgb(0xFF, 0xB5, 0x47),
            meter_clip: Color32::from_rgb(0xFF, 0x53, 0x40),
        }
    }

    /// The theme that was [applied](Self::apply) to this egui context.
    pub fn of(ctx: &Context) -> Self {
        ctx.data(|data| data.get_temp(theme_id())).unwrap_or_default()
    }

    /// Is the faceplate dark?
    pub fn is_dark(&self) -> bool {
        let [red, green, blue, _] = self.plate.to_array();
        u32::from(red) + u32::from(green) + u32::from(blue) < 3 * 128
    }

    /// The soft shadow under things that stand on the plate, such as knobs.
    pub fn shadow(&self) -> Color32 {
        Color32::from_black_alpha(if self.is_dark() { 96 } else { 56 })
    }

    /// The outline of the control that has keyboard focus.
    pub fn focus_stroke(&self) -> Stroke {
        Stroke::new(1.5, self.time)
    }

    /// Make egui use this theme: for the widgets in this crate *and* for egui's own widgets, so
    /// a plain `ui.button(..)` or `ui.label(..)` fits in.
    ///
    /// Call once, when the editor is created.
    pub fn apply(&self, ctx: &Context) {
        let theme = *self;
        let first_time = ctx.data(|data| data.get_temp::<Self>(theme_id())).is_none();
        ctx.data_mut(|data| data.insert_temp(theme_id(), theme));
        if first_time {
            ctx.set_fonts(fonts());
        }

        // Without this, egui would switch to its own colours when the operating system changes
        // between light and dark mode.
        let egui_theme = if theme.is_dark() { egui::Theme::Dark } else { egui::Theme::Light };
        ctx.set_theme(egui_theme);

        ctx.all_styles_mut(|style| {
            style.text_styles = [
                (TextStyle::Heading, FontId::new(text::TITLE, FontFamily::Proportional)),
                (TextStyle::Body, FontId::new(text::LABEL, FontFamily::Proportional)),
                (TextStyle::Button, FontId::new(text::LABEL, FontFamily::Proportional)),
                (TextStyle::Small, FontId::new(text::SMALL, FontFamily::Proportional)),
                (TextStyle::Monospace, FontId::new(text::VALUE, FontFamily::Monospace)),
            ]
            .into();
            style.spacing.item_spacing = Vec2::new(space::GAP, space::GAP);
            style.spacing.button_padding = Vec2::new(10.0, 4.0);

            let visuals = &mut style.visuals;
            visuals.dark_mode = theme.is_dark();
            visuals.override_text_color = Some(theme.ink);
            visuals.panel_fill = theme.plate;
            visuals.window_fill = theme.plate;
            visuals.extreme_bg_color = mix(theme.plate, theme.ink, -0.6);
            visuals.faint_bg_color = mix(theme.plate, theme.ink, 0.04);
            visuals.selection.bg_fill = theme.time.gamma_multiply(0.35);
            visuals.selection.stroke = Stroke::new(1.0, theme.time);

            let widgets = &mut visuals.widgets;
            widgets.noninteractive.bg_stroke = Stroke::new(1.0, theme.groove);
            widgets.noninteractive.fg_stroke = Stroke::new(1.0, theme.ink);
            for (state, amount) in [
                (&mut widgets.inactive, 0.06),
                (&mut widgets.hovered, 0.12),
                (&mut widgets.active, 0.20),
                (&mut widgets.open, 0.12),
            ] {
                state.bg_fill = mix(theme.plate, theme.ink, amount);
                state.weak_bg_fill = mix(theme.plate, theme.ink, amount);
                state.bg_stroke = Stroke::new(1.0, theme.groove);
                state.fg_stroke = Stroke::new(1.0, theme.ink);
            }
        });
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::aluminium()
    }
}

/// egui's fonts with ours in front, so that egui's still fill in for characters ours lacks.
///
/// To use another typeface in all your plugins, replace the file in `assets/fonts` and the two
/// constants at the top of this file.
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(FONT_NAME.to_owned(), Arc::new(FontData::from_static(FONT_FILE)));
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, FONT_NAME.to_owned());
    fonts
}

fn theme_id() -> Id {
    Id::unique("ui-kit-theme")
}

/// Blend `amount` of `other` into `base`. A negative amount moves *away* from `other`, which
/// makes a light colour lighter and a dark colour darker.
pub fn mix(base: Color32, other: Color32, amount: f32) -> Color32 {
    let blend = |from: u8, to: u8| {
        let (from, to) = (f32::from(from), f32::from(to));
        (from + (to - from) * amount).round().clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(
        blend(base.r(), other.r()),
        blend(base.g(), other.g()),
        blend(base.b(), other.b()),
    )
}

/// Text sizes, in points.
pub mod text {
    /// The plugin name in the header.
    pub const TITLE: f32 = 16.0;
    /// Control labels.
    pub const LABEL: f32 = 12.5;
    /// Value readouts.
    pub const VALUE: f32 = 11.0;
    /// Section legends and axis labels.
    pub const SMALL: f32 = 10.5;
}

/// Distances, in points.
pub mod space {
    /// Between the window edge and the content.
    pub const EDGE: f32 = 16.0;
    /// Between neighbouring controls.
    pub const GAP: f32 = 8.0;
    /// Between groups of controls.
    pub const SECTION: f32 = 20.0;
    /// Corner radius of screens and buttons.
    pub const RADIUS: f32 = 4.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_blends_towards_and_away() {
        let (black, white) = (Color32::BLACK, Color32::WHITE);
        assert_eq!(mix(black, white, 0.0), black);
        assert_eq!(mix(black, white, 1.0), white);
        assert_eq!(mix(black, white, 0.5), Color32::from_rgb(128, 128, 128));
        // Away from black makes a light grey lighter.
        let grey = Color32::from_rgb(200, 200, 200);
        assert_eq!(mix(grey, black, -0.1), Color32::from_rgb(220, 220, 220));
    }

    #[test]
    fn built_in_themes_know_whether_they_are_dark() {
        assert!(!Theme::aluminium().is_dark());
        assert!(Theme::graphite().is_dark());
    }

    #[test]
    fn applied_theme_can_be_read_back() {
        let ctx = Context::default();
        assert_eq!(Theme::of(&ctx), Theme::default());
        Theme::graphite().apply(&ctx);
        assert_eq!(Theme::of(&ctx), Theme::graphite());
    }

    #[test]
    fn text_is_readable_on_the_plate() {
        // WCAG contrast ratio, which should be at least 4.5 for body text.
        fn luminance(color: Color32) -> f32 {
            let channel = |value: u8| {
                let value = f32::from(value) / 255.0;
                if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
        }
        fn contrast(a: Color32, b: Color32) -> f32 {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        }

        for theme in [Theme::aluminium(), Theme::graphite()] {
            assert!(contrast(theme.ink, theme.plate) >= 7.0);
            assert!(contrast(theme.ink_soft, theme.plate) >= 4.5);
            assert!(contrast(theme.screen_text, theme.screen) >= 4.5);
            assert!(contrast(theme.trace, theme.screen) >= 7.0);
        }
    }
}
