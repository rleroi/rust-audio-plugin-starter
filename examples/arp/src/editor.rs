//! The window: the pattern as it will be played, the controls, and a keyboard.

use crate::dsp::{key_at, steps_in_round};
use crate::params::ArpParams;
use dsp_kit::Readout;
use dsp_kit::keys::HeldKeys;
use egui::{Align2, Ui};
use plugin_kit::widgets::{knob, selector};
use ui_kit::{Keyboard, Pen, Screen, Theme, header, row, section};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (600, 420);

/// What the window needs from the DSP. All of it is shared without locks.
pub struct View {
    /// The keys this window holds down: the DSP takes them as part of the chord.
    keyboard: HeldKeys,
    /// The keys of the chord, from wherever they are held.
    held: HeldKeys,
    /// The note that is going out.
    sounding: HeldKeys,
    /// The number of the step that was played last.
    step: Readout,
}

impl View {
    pub fn new(keyboard: HeldKeys, held: HeldKeys, sounding: HeldKeys, step: Readout) -> Self {
        Self { keyboard, held, sounding, step }
    }

    pub fn draw(&mut self, ui: &mut Ui, params: &ArpParams) {
        let theme = Theme::of(ui.ctx());
        let settings = params.settings();

        header(ui, "Starter Arp", concat!("v", env!("CARGO_PKG_VERSION")));

        // One round of the pattern, drawn with the function that plays it: a bar per step,
        // as high as its key and as long as the note sounds.
        let chord: Vec<u8> = (0..=127).filter(|key| self.held.is_down(*key)).collect();
        let steps = steps_in_round(settings.pattern, chord.len(), settings.octaves);
        let now = self.step.get() as usize;
        let by_chance = settings.pattern == crate::dsp::Pattern::Random;
        let keys: Vec<Option<u8>> = (0..steps)
            .map(|step| key_at(settings.pattern, &chord, settings.octaves, step, 0))
            .collect();
        let lowest = chord.first().copied().unwrap_or(60);
        let highest = lowest.max(*chord.last().unwrap_or(&60)) + 12 * (settings.octaves - 1);

        Screen::new()
            .x_range(0.0, steps.max(1) as f32)
            .y_range(f32::from(lowest) - 1.5, f32::from(highest) + 1.5)
            .height(130.0)
            .show(ui, |canvas| {
                if chord.is_empty() {
                    let middle = (0.5, f32::from(lowest));
                    canvas.text(middle.0, middle.1, Align2::CENTER_CENTER, "Hold a chord");
                    return;
                }
                canvas.animate();
                let trace = canvas.theme().trace;
                for (step, key) in keys.iter().enumerate() {
                    // What chance will bring cannot be drawn ahead: show the note that is
                    // sounding instead, in the place of its step.
                    let key = if by_chance {
                        (step == now)
                            .then(|| (0..=127).find(|key| self.sounding.is_down(*key)))
                            .flatten()
                    } else {
                        *key
                    };
                    let Some(key) = key.map(f32::from) else { continue };
                    let from = step as f32 + 0.06;
                    let to = from + 0.88 * settings.gate;
                    let color = if step == now { trace } else { trace.gamma_multiply(0.35) };
                    canvas.bar((from, key - 0.4), (to, key + 0.4), color);
                }
                if by_chance {
                    for key in (lowest..=highest)
                        .filter(|key| chord.contains(&(lowest + (key - lowest) % 12)))
                    {
                        canvas.hline(f32::from(key), Pen::ghost());
                    }
                }
            });

        row(ui, |ui| {
            section(ui, "Pattern", |ui| {
                row(ui, |ui| {
                    selector(&params.pattern).show(ui);
                    knob(&params.octaves).accent(theme.tone).show(ui);
                });
            });
            section(ui, "Time", |ui| {
                row(ui, |ui| {
                    knob(&params.rate).large().accent(theme.time).show(ui);
                    knob(&params.gate).accent(theme.time).show(ui);
                });
            });
        });

        // Five octaves from C2. Dots mark the chord, the lit key is the note going out.
        let (held, sounding) = (&self.held, &self.sounding);
        let keys = Keyboard::new(36..=96)
            .lit(|key| sounding.is_down(key))
            .marked(|key| held.is_down(key))
            .height(64.0)
            .show(ui);
        if let Some(key) = keys.released {
            self.keyboard.set(key, false);
        }
        if let Some(key) = keys.pressed {
            self.keyboard.set(key, true);
        }
    }
}
