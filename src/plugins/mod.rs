//! Built-ins are registered once. Order determines the home panels and link menu.
use crate::runtime::{Runtime, Shared, SnapshotRequest};
use crate::ui::prelude::{AccordionRow, Context, Desktop, Window};
use anyhow::Result;
use serde_json::{Value as V, json};

pub mod audio;
mod constant;
pub mod intiface;
pub mod links;
mod registry;
pub use registry::{ALL, CompiledOutputs, Inputs, OutputState, PluginSettings, Views};
pub mod vrchat;

pub fn find(id: &str) -> Option<&'static dyn Plugin> {
    ALL.iter().copied().find(|p| p.id() == id)
}

pub fn outputs() -> impl Iterator<Item = &'static dyn OutputPlugin> {
    ALL.iter().filter_map(|plugin| plugin.output())
}

/// Built-in plugins own their settings, optional services and home UI.
/// Link behavior is defined by links::InputPlugin for each supported kind.
pub trait Plugin: Sync {
    fn id(&self) -> &'static str;
    fn locale(&self, japanese: bool) -> &'static str;

    fn register(&self, _services: &mut crate::runtime::Services) {}

    /// Interrupt pending I/O on shutdown. Called while holding the runtime
    /// lock, so worker cleanup and joins must happen elsewhere.
    fn cancel_io(&self, _state: &mut Runtime) {}

    /// Queue feedback without doing I/O under the runtime lock. None marks
    /// a change of devices or settings that invalidates outstanding samples.
    fn output_level(&self, _state: &mut Runtime, _level: Option<f64>) {}

    fn view_changed(&self, _state: &Runtime, _request: SnapshotRequest, _views: &Views) -> bool {
        false
    }

    fn snapshot(&self, _state: &Runtime, _request: SnapshotRequest, _views: &mut Views) {}

    fn version(&self) -> u64 {
        1
    }

    fn defaults(&self) -> V {
        json!({"version":self.version()})
    }

    fn migrate(&self, _raw: &mut V, _settings: &mut V, _version: u64) {}

    fn configure(
        &self,
        _settings: &mut V,
        _loading: bool,
        _compiled: &mut PluginSettings,
    ) -> Result<()> {
        Ok(())
    }

    fn links(&self) -> &'static [links::LinkKind] {
        &[]
    }

    fn output(&self) -> Option<&dyn OutputPlugin> {
        None
    }

    fn home_panel(
        &self,
        _app: &mut Desktop,
        _config: &V,
        _window: &mut Window,
        _cx: &mut Context<Desktop>,
    ) -> Option<AccordionRow> {
        None
    }
}

/// Output workers keep running until their connected devices have stopped.
pub trait OutputPlugin: Plugin {
    fn run(&self, state: Shared);
    fn connected(&self, state: &Runtime) -> bool;
    fn max_level(&self, state: &Runtime) -> f64;
    fn uses_input(&self, state: &Runtime, plugin: &str) -> bool;

    /// The previous routes are available only when this device's links are unchanged.
    fn compile_output(
        &self,
        output: &crate::config::Output,
        raw: &mut V,
        reuse_routes: Option<&CompiledOutputs>,
        compiled: &mut CompiledOutputs,
    ) -> Result<()>;
    fn refresh_levels(&self, state: &Runtime, views: &mut Views) -> bool;

    fn validate_selection(&self, selection: &V) -> Result<()>;
    fn rows(
        &self,
        app: &mut Desktop,
        config: &V,
        indices: &[usize],
        window: &mut Window,
        cx: &mut Context<Desktop>,
    ) -> Vec<crate::ui::outputs::OutputRow>;
}

// Keep the on-disk ID and the embedded translation filenames in sync.
macro_rules! plugin_id {
    ($id:literal) => {
        fn id(&self) -> &'static str {
            $id
        }

        fn locale(&self, japanese: bool) -> &'static str {
            if japanese {
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/assets/locales/ja/",
                    $id,
                    ".json"
                ))
            } else {
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/assets/locales/en/",
                    $id,
                    ".json"
                ))
            }
        }
    };
}
pub(super) use plugin_id;

#[cfg(test)]
mod tests;
