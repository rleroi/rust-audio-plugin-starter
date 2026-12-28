//! # ui-kit: the look and feel of your plugins
//!
//! Widgets for plugin windows, drawn with [egui](https://docs.rs/egui). This crate knows
//! nothing about plugins, parameters or audio: it turns numbers into pictures and mouse
//! movements into numbers. `plugin-kit` connects it to your parameters.
//!
//! ## What is in the box
//!
//! | For | Use |
//! |---|---|
//! | A continuous value | [`Knob`], [`Slider`] (horizontal or vertical) |
//! | On or off | [`Toggle`] |
//! | One of several options | [`Dropdown`], [`Selector`] |
//! | Two values at once | [`XyPad`] |
//! | Showing levels | [`LevelMeter`] (also for gain reduction) |
//! | Showing shapes | [`EnvelopeView`], [`ShapeView`], [`WaveformView`] |
//! | Arranging things | [`plate`], [`header`], [`section`], [`row`], [`column()`] |
//!
//! [`Gallery`] shows all of them on one page.
//!
//! ## Making your own
//!
//! The widgets above are built from two bases that are yours to use as well:
//!
//! - [`control`]: the *behaviour* of a control (drag, fine adjustment, reset, mouse wheel,
//!   keys). You supply the looks. A new kind of fader or switch is a dozen lines.
//! - [`screen`]: a display that takes your values (seconds, Hz, dB) and draws glowing lines,
//!   fills, grids and draggable handles in the house style. An envelope, a filter curve, a step
//!   sequencer: all the same few calls.
//!
//! Colours, type sizes and spacing come from the [`Theme`], so your own widgets match the
//! built-in ones as long as you take your colours from it.
//!
//! ## The idea behind the look
//!
//! A plugin window is a **faceplate** with controls on it, like a piece of studio hardware.
//! Anything that shows a signal sits in a dark **screen** set into the plate. Controls are
//! colour-coded by what they do ([`Theme::level`], [`Theme::time`], [`Theme::tone`],
//! [`Theme::motion`]), the way knob caps are on a mixing desk.

mod cell;
mod choice;
pub mod control;
mod displays;
mod gallery;
mod keyboard;
mod knob;
mod layout;
mod meter;
pub mod screen;
mod slider;
#[cfg(test)]
mod testing;
pub mod theme;
mod toggle;
pub mod value_text;
mod xy_pad;

pub use choice::{Dropdown, Selector};
pub use control::{Control, ControlResponse, Direction, Edit};
pub use displays::{EnvelopeResponse, EnvelopeView, ShapeView, SpectrumView, WaveformView};
pub use gallery::Gallery;
pub use keyboard::{Keyboard, KeyboardResponse};
pub use knob::Knob;
pub use layout::{column, engraved_line, header, plate, row, section};
pub use meter::LevelMeter;
pub use screen::{Axis, Canvas, Movement, Pen, PositionResponse, Scale, Screen, sample_ranges};
pub use slider::Slider;
pub use theme::Theme;
pub use toggle::Toggle;
pub use xy_pad::XyPad;
