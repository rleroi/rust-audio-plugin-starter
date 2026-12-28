//! Who makes these plugins: the contents of `vendor.toml` in the workspace root, as constants.
//!
//! Edit `vendor.toml` once and every plugin in the workspace shows your name:
//!
//! ```
//! # struct MyPlugin;
//! # impl MyPlugin {
//! const VENDOR: &'static str = plugin_kit::vendor::NAME;
//! const URL: &'static str = plugin_kit::vendor::URL;
//! const EMAIL: &'static str = plugin_kit::vendor::EMAIL;
//! # }
//! ```
//!
//! (The plugin *ids* are deliberately not derived from it. An id must never change once a
//! plugin has shipped, or projects that use the plugin can no longer find it.)

include!(concat!(env!("OUT_DIR"), "/vendor.rs"));
