//! The plugin as an app of its own, without a DAW: `cargo xtask dev template-effect`.

use nice_plug::prelude::nice_export_standalone;

fn main() {
    nice_export_standalone::<template_effect::TemplateEffect>();
}
