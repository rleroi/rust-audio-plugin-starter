//! A stage for trying out widgets in tests: no window, a scripted mouse and keyboard.

use egui::{
    Context, Event, FontDefinitions, Key, Modifiers, MouseWheelSource, MouseWheelUnit,
    PointerButton, Pos2, RawInput, Rect, TouchPhase, Ui, vec2,
};

/// An egui context that runs one frame at a time, at 60 frames per second.
///
/// Queue up what the user does (`move_to`, `press`, `scroll`, ...), then call
/// [`frame`](Self::frame) with the user interface. Widgets only know where they are after their
/// first frame, so run one frame before interacting.
pub struct Stage {
    ctx: Context,
    events: Vec<Event>,
    time: f64,
    /// The modifier keys that are held down from now on.
    pub modifiers: Modifiers,
}

impl Stage {
    pub fn new() -> Self {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty()); // tests do not look at text, so skip the fonts
        Self { ctx, events: Vec::new(), time: 0.0, modifiers: Modifiers::NONE }
    }

    pub fn ctx(&self) -> &Context {
        &self.ctx
    }

    pub fn move_to(&mut self, position: Pos2) {
        self.events.push(Event::PointerMoved(position));
    }

    pub fn press(&mut self, position: Pos2) {
        self.move_to(position);
        self.button(position, true);
    }

    pub fn release(&mut self, position: Pos2) {
        self.move_to(position);
        self.button(position, false);
    }

    pub fn click(&mut self, position: Pos2) {
        self.press(position);
        self.button(position, false);
    }

    /// Turn the mouse wheel. Positive is away from the user ("up").
    pub fn scroll(&mut self, points: f32) {
        self.events.push(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, points),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: self.modifiers,
        });
    }

    /// Press and release a key.
    pub fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: self.modifiers,
            });
        }
    }

    /// Run one frame of the user interface.
    pub fn frame(&mut self, add_contents: impl FnMut(&mut Ui)) {
        self.frame_shapes(add_contents);
    }

    /// Run one frame, and return everything it painted.
    pub fn frame_shapes(&mut self, mut add_contents: impl FnMut(&mut Ui)) -> Vec<egui::Shape> {
        self.time += 1.0 / 60.0;
        let mut events = vec![Event::ModifiersChanged(self.modifiers)];
        events.append(&mut self.events);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            time: Some(self.time),
            predicted_dt: 1.0 / 60.0,
            events,
            focused: true,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| add_contents(ui));
        let shapes = std::mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        shapes.into_iter().map(|clipped| clipped.shape).collect()
    }

    fn button(&mut self, position: Pos2, pressed: bool) {
        self.events.push(Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed,
            modifiers: self.modifiers,
        });
    }
}
