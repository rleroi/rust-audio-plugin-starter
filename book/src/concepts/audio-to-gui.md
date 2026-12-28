# From the audio thread to the window

The window wants to show what the DSP is doing: a level, the position of an LFO, a
waveform. The two run on different threads, and the audio thread must never wait
([the rules](realtime.md)). So no `Mutex`. Instead, the DSP hands out *handles*: small
objects that can be cloned, one copy for each side, that pass values without locking.

## The handles

| Handle | Passes | Example |
|---|---|---|
| `dsp_kit::Meter` | The highest level since the window last looked | Level and gain-reduction meters |
| `dsp_kit::Readout` | The latest value of something | LFO phase, playhead, current step |
| `dsp_kit::Scope` | The most recent samples | Oscilloscope, spectrum |
| `dsp_kit::keys::HeldKeys` | 128 on/off switches | Keys of an on-screen keyboard |
| `dsp_kit::handoff` | A whole object, when a new one is ready | A loaded sample |

## The pattern

In `dsp.rs`, the processor owns the handle and offers a copy:

```rust
pub struct Tremolo {
    phase: Readout,
    // ...
}

impl Tremolo {
    /// A handle for the editor: where in its round the LFO is.
    pub fn phase(&self) -> Readout {
        self.phase.clone()
    }
}

// at the end of `process`:
self.phase.set(self.lfo.phase());
```

In `lib.rs`, the copy goes to the window when it is created:

```rust
fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
    let params = self.params.clone();
    let phase = self.engine.processor().phase();
    self.window.editor(move |ui| editor::draw(ui, &params, &phase))
}
```

And `editor.rs` reads it: `phase.get()`.

The output level meter works the same way, and comes with the engine:
`self.engine.output_level()`.

## Which one?

**`Meter` or `Readout`?** A window draws 60 times per second, the DSP runs hundreds of
blocks in that time. `Readout` shows the last value; a short peak between two frames is
lost. `Meter` keeps the highest value until the window takes it. Use `Meter` for levels,
`Readout` for positions.

**Samples: `Scope`.** The DSP writes samples, the window reads the latest N. Do the
expensive part (the FFT of a spectrum display) in the window, not in `process`:
`examples/analyzer` does. If the display costs anything on the audio side, skip it while
the window is closed (`EditorWindow::is_open`).

**Whole objects: `handoff`.** For data that is made elsewhere and then used by the DSP,
like a sample decoded from a file. The sender puts a new object in; the audio thread
picks it up at the start of a block and gives the old one back, so that the memory is
freed on the sender's thread and not on the audio thread.

## From the window to the DSP

Almost always: through a parameter. The host then knows about the change, can automate it
and saves it.

For the few things that are not parameters:

- keys of the on-screen keyboard: `HeldKeys`;
- a file to load: a background task, then `handoff` (`examples/sampler`).

## Background work

Anything slow (reading and decoding a file, a large computation) belongs on neither the
audio thread nor the window's thread, or one clicks and the other freezes. The framework
has background tasks for it: `lib.rs` declares a task type and what to do for each task,
and the window starts one. `examples/sampler/src/lib.rs` shows the full path: button,
file dialog, decoding, hand-off to the DSP, and remembering the path in the project.
