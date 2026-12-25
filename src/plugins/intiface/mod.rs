mod client;
pub mod config;
pub mod devices;
mod discovery;
pub mod outputs;
mod scan;
mod state;
mod transport;
mod ui;
#[cfg(any(test, feature = "preview"))]
pub(crate) use state::OutputSnapshot;
pub use state::{State, Status};

use super::{CompiledOutputs, OutputPlugin, Plugin, Views};
use crate::{
    runtime::{Browser, Probe, Runtime, Services, Shared, SnapshotRequest},
    ui::prelude::*,
};
use anyhow::Result;

pub struct Intiface;

impl Plugin for Intiface {
    super::plugin_id!("intiface");

    fn register(&self, services: &mut Services) {
        services.browsers.push(Browser {
            service_type: discovery::SERVICE,
            resolve: discovery::targets,
            publish: |state, urls| state.outputs.intiface.servers = urls.unwrap_or_default(),
        });
        services.probes.push(Probe::new(
            |a, b| a.intiface == b.intiface,
            |settings| discovery::off_subnet(&settings.intiface),
            |state, remote| state.outputs.intiface.off_subnet = remote,
        ));
    }

    fn view_changed(&self, state: &Runtime, request: SnapshotRequest, views: &Views) -> bool {
        request == SnapshotRequest::Home && state.outputs.intiface.changed(&views.intiface)
    }

    fn snapshot(&self, state: &Runtime, request: SnapshotRequest, views: &mut Views) {
        if request == SnapshotRequest::Home {
            views.intiface = state.outputs.intiface.snapshot();
        }
    }

    fn defaults(&self) -> V {
        json!({"version":self.version(),"useIntifaceMdns":true})
    }

    fn configure(
        &self,
        settings: &mut V,
        _loading: bool,
        compiled: &mut super::PluginSettings,
    ) -> Result<()> {
        compiled.intiface = config::configure(settings)?;
        Ok(())
    }

    fn migrate(&self, raw: &mut V, settings: &mut V, version: u64) {
        config::migrate(raw, settings, version)
    }

    fn output(&self) -> Option<&dyn OutputPlugin> {
        Some(self)
    }

    fn home_panel(
        &self,
        app: &mut Desktop,
        config: &V,
        window: &mut Window,
        cx: &mut Context<Desktop>,
    ) -> Option<AccordionRow> {
        Some(app.intiface(config, window, cx))
    }
}

impl OutputPlugin for Intiface {
    fn run(&self, state: Shared) {
        client::run(state)
    }

    fn connected(&self, state: &Runtime) -> bool {
        state.outputs.intiface.uri.is_some()
    }

    fn max_level(&self, state: &Runtime) -> f64 {
        state
            .outputs
            .intiface
            .devices
            .iter()
            .map(|device| device.level)
            .fold(0., f64::max)
    }

    fn uses_input(&self, state: &Runtime, plugin: &str) -> bool {
        state.outputs.intiface.devices.iter().any(|device| {
            let output = state.config.outputs.intiface.get(&device.id);
            output.enabled && output.route.uses(plugin)
        })
    }

    fn compile_output(
        &self,
        output: &crate::config::Output,
        raw: &mut V,
        reuse_routes: Option<&CompiledOutputs>,
        compiled: &mut CompiledOutputs,
    ) -> Result<()> {
        compiled
            .intiface
            .insert(output, raw, reuse_routes.map(|old| &old.intiface))
    }

    fn refresh_levels(&self, state: &Runtime, views: &mut Views) -> bool {
        state.outputs.intiface.refresh_levels(&mut views.intiface)
    }

    fn validate_selection(&self, selection: &V) -> Result<()> {
        devices::validate_selection(selection)
    }

    fn rows(
        &self,
        app: &mut Desktop,
        config: &V,
        indices: &[usize],
        window: &mut Window,
        cx: &mut Context<Desktop>,
    ) -> Vec<OutputRow> {
        app.intiface_rows(config, indices, window, cx)
    }
}

#[cfg(test)]
mod tests;
