//! # plugin-kit: where your code meets the plugin framework
//!
//! This is the only shared crate that knows about the plugin framework
//! ([nice-plug](https://crates.io/crates/nice-plug)). It keeps the framework at arm's length
//! from everything else:
//!
//! ```text
//!  host (DAW) ──► framework ──► plugin-kit ──► your DSP   (dsp-kit types only)
//!                                    └───────► your editor (ui-kit widgets)
//! ```
//!
//! Your DSP and your widgets never see a framework type. Should the framework ever have to be
//! replaced, this crate and the thin `lib.rs` of each plugin are all that changes.
//!
//! ## What is in here
//!
//! | For | Use |
//! |---|---|
//! | Running your DSP in a plugin | [`Engine`] |
//! | Declaring parameters | [`params`]: `db_param`, `freq_param`, `time_param`, ... |
//! | Channel layouts | [`layouts`]: `EFFECT`, `EFFECT_WITH_SIDECHAIN`, `INSTRUMENT` |
//! | The plugin window | [`EditorWindow`], [`Editor`] |
//! | Controls bound to parameters | [`widgets`]: `knob`, `slider`, `toggle`, `dropdown`, ... |
//! | A level meter for free | [`OutputLevel`] |
//! | Your name in every plugin | [`vendor`] |
//!
//! ## Features
//!
//! - `gui` (on by default): the window and the widgets. A plugin without a window of its own
//!   can leave it out and skip compiling the GUI stack.

mod bridge;
#[cfg(feature = "gui")]
pub mod editor;
mod engine;
pub mod layouts;
mod level;
pub mod params;
#[cfg(feature = "gui")]
pub mod presets;
pub mod vendor;
#[cfg(feature = "gui")]
pub mod widgets;

#[cfg(feature = "gui")]
pub use editor::{Editor, EditorWindow};
pub use engine::{DEV_SIGNAL_VARIABLE, Engine};
pub use level::{OutputLevel, Peaks};
#[cfg(feature = "gui")]
pub use presets::Presets;
