mod avatar;
pub mod config;
mod contacts;
mod diagnostics;
mod logs;
mod osc;
mod oscquery;
mod proxy;
mod session;
mod status;
#[cfg(test)]
mod tests;
mod ui;

pub use avatar::Avatar;
use avatar::Source;
pub use session::{OscSession, OscStatus, QueryStatus};
pub use status::{ParameterSnapshot, Status};
pub(crate) use ui::DebuggerState;

use super::{
    Plugin, Views,
    links::{InputPlugin, LinkKind},
};
use crate::{
    runtime::{Browser, Probe, Runtime, Services, SnapshotRequest},
    ui::prelude::*,
};
use anyhow::Result;

pub struct Vrchat;

impl Plugin for Vrchat {
    super::plugin_id!("vrchat");

    fn register(&self, services: &mut Services) {
        use diagnostics::Scanner;
        services.background.push(osc::run);
        services.background.push(oscquery::discover);
        services.background.push(oscquery::parameters);
        services.browsers.push(Browser {
            service_type: oscquery::SERVICE,
            resolve: oscquery::targets,
            publish: |state, urls| {
                state.inputs.osc.scan_failed = urls.is_err();
                state.inputs.osc.candidates = urls.unwrap_or_default();
            },
        });
        let mut scanner = Scanner::default();
        services.probes.push(Probe::new(
            |a, b| a.vrchat.vrc_config_dir == b.vrchat.vrc_config_dir,
            move |settings| scanner.scan(&settings.vrchat.vrc_config_dir),
            |state, diagnostics| state.inputs.osc.diagnostics = diagnostics.into(),
        ));
    }

    fn cancel_io(&self, state: &mut Runtime) {
        state.inputs.osc.queries.shutdown();
    }

    fn output_level(&self, state: &mut Runtime, level: Option<f64>) {
        let enabled =
            state.outputs_enabled() && !state.config.plugins.vrchat.max_level_param.is_empty();
        let osc = &mut state.inputs.osc;
        let Some(level) = level.filter(|_| enabled && osc.endpoint.is_some()) else {
            osc.levels.clear();
            return;
        };
        // Four ticks cover a brief socket stall. Prefer recent feedback
        // over replaying a long backlog when the listener catches up.
        if osc.levels.len() == 4 {
            osc.levels.pop_front();
        }
        osc.levels.push_back(level as f32);
    }

    fn view_changed(&self, state: &Runtime, request: SnapshotRequest, views: &Views) -> bool {
        let session = &state.inputs.osc;
        match request {
            SnapshotRequest::Home => session.changed(&views.vrchat),
            SnapshotRequest::Parameters => views.debugger.changed(session),
            SnapshotRequest::Logs => false,
        }
    }

    fn snapshot(&self, state: &Runtime, request: SnapshotRequest, views: &mut Views) {
        let session = &state.inputs.osc;
        match request {
            SnapshotRequest::Home => views.vrchat = session.snapshot(),
            SnapshotRequest::Parameters => views.debugger = ParameterSnapshot::new(session),
            SnapshotRequest::Logs => {}
        }
    }

    fn defaults(&self) -> V {
        json!({"version":self.version(),"useOscQuery":true,"oscProxy":[]})
    }

    fn configure(
        &self,
        settings: &mut V,
        loading: bool,
        compiled: &mut super::PluginSettings,
    ) -> Result<()> {
        compiled.vrchat = config::configure(settings, loading)?;
        Ok(())
    }

    fn migrate(&self, raw: &mut V, settings: &mut V, version: u64) {
        config::migrate(raw, settings, version)
    }

    fn links(&self) -> &'static [LinkKind] {
        &config::LINKS
    }

    fn home_panel(
        &self,
        app: &mut Desktop,
        config: &V,
        window: &mut Window,
        cx: &mut Context<Desktop>,
    ) -> Option<AccordionRow> {
        Some(app.vrchat(config, window, cx))
    }
}

impl InputPlugin for Vrchat {
    fn init_link(&self, kind: &str, link: &mut V) {
        config::init_link(link, kind)
    }

    fn migrate_link(&self, kind: &str, link: &mut V, version: u64) -> Result<()> {
        config::migrate_link(kind, link, version)
    }

    fn compile(&self, kind: &'static str, link: &V) -> Result<crate::routing::Source> {
        let source = Source::new(kind, link)?;
        Ok(Box::new(move |inputs, linear| {
            inputs.osc.samples(&source, linear)
        }))
    }

    fn summary(&self, app: &Desktop, link: &V) -> Option<Div> {
        Some(app.vrchat_summary(link))
    }

    fn editor(
        &self,
        app: &mut Desktop,
        config: &V,
        path: &str,
        linear: bool,
        window: &mut Window,
        cx: &mut Context<Desktop>,
    ) -> Div {
        app.vrchat_link(config, path, linear, window, cx)
    }
}
