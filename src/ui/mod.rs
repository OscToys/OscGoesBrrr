//! Pages compose plugin editors and controls. Keep document paths and save
//! rules in bindings or the owning plugin. Components receive values and
//! callbacks and can be tested without constructing a Desktop.
mod bindings;
mod components;
mod icons;
mod links;
pub(crate) mod outputs;
mod pages;
pub(crate) mod prelude;
#[cfg(feature = "preview")]
pub(crate) mod preview;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::test_desktop;
mod storage_panel;
mod storage_tasks;
pub(crate) mod theme;
mod update_panel;
mod window;

use crate::config::list;
use crate::plugins::vrchat::DebuggerState;
use crate::{
    config::*,
    runtime::{Shared, Snapshot, SnapshotRequest},
    storage::{Document, DocumentKind, Operation},
};
use bindings::{FieldRole, Removal, ToggleKind};
pub(crate) use components::install_prompts;
use components::*;
use gpui::rgb;
use gpui::{
    App, Context, Div, Entity, KeyDownEvent, MouseButton, SharedString, Window, div, prelude::*, px,
};
use gpui_component::{
    ActiveTheme,
    button::Button,
    input::{Textarea, TextareaState},
    scroll::ScrollableElement,
    slider::SliderState,
};
use icons::*;
use pages::{HomeState, LogState, Page};
use serde_json::{Value as V, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    sync::Arc,
    time::{Duration, Instant},
};

fn translations(ja: bool) -> V {
    let app = if ja {
        include_str!("../../assets/locales/ja/app.json")
    } else {
        include_str!("../../assets/locales/en/app.json")
    };
    let mut all = json!({});
    let plugins = crate::plugins::ALL.iter().map(|p| p.locale(ja));
    for file in std::iter::once(app).chain(plugins) {
        let map = serde_json::from_str::<serde_json::Map<String, V>>(file).unwrap();
        all.as_object_mut().unwrap().extend(map);
    }
    all
}

pub(crate) fn alert(id: impl Into<gpui::ElementId>, message: String, error: bool) -> Div {
    alert_content(id, message.clone(), message, error)
}

pub(crate) fn alert_content(
    id: impl Into<gpui::ElementId>,
    label: String,
    msg: impl IntoElement,
    error: bool,
) -> Div {
    box_row()
        .bg(rgb(if error {
            theme::ERROR_BACKGROUND
        } else {
            theme::WARNING_BACKGROUND
        }))
        .gap(px(12.))
        .items_start()
        .px(px(16.))
        .py(px(12.))
        .line_height(px(20.))
        .rounded(px(theme::RADIUS))
        .child(
            icon(if error { "error" } else { "warning" }, 22.)
                .relative()
                .top(px(1.)),
        )
        .child(
            div()
                .id(id)
                .role(gpui::Role::Alert)
                .aria_label(label)
                .flex_1()
                .min_w_0()
                .py(px(2.))
                .whitespace_normal()
                .child(msg),
        )
}

pub struct Desktop {
    confirming: bool,
    closing: bool,
    file_tasks: HashMap<DocumentKind, gpui::Task<()>>,
    config: Document,
    history: Document,
    state: Shared,
    pub(crate) snap: Snapshot,
    page: Page,
    home: HomeState,
    logs: LogState,
    pub(crate) debugger: DebuggerState,
    locale: V,
    language: String,
    open: HashSet<String>,
    fields: TextFields<FieldRole>,
    recovered_drafts: Vec<String>,
    sliders: HashMap<String, Entity<SliderState>>,
    sequence: String,
    disk_check: Instant,
    error: String,
}

pub(crate) fn reopen(cx: &mut App) {
    if let Some(window) = cx.windows().first() {
        let _ = window.update(cx, |_, window, cx| {
            cx.activate(true);
            window.activate_window();
        });
    }
}

impl Desktop {
    pub(crate) fn start_polling(
        &self,
        focus_requested: impl Fn() -> bool + 'static,
        cx: &mut Context<Self>,
    ) {
        let (updates, levels) = async_channel::bounded(1);
        self.state.lock().unwrap().level_updates = Some(updates);
        cx.spawn(async move |weak, cx| {
            while levels.recv().await.is_ok() {
                if weak.update(cx, |app, cx| app.refresh_levels(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        let executor = cx.background_executor().clone();
        cx.spawn(async move |weak, cx| {
            loop {
                executor.timer(Duration::from_millis(100)).await;
                if focus_requested() {
                    cx.update(reopen);
                }
                if weak.update(cx, |app, cx| app.poll(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn translate(&mut self, _cx: &mut App) {
        let ja = match self.language.as_str() {
            "ja" => true,
            "en" => false,
            _ => sys_locale::get_locale().is_some_and(|l| l.starts_with("ja")),
        };
        self.locale = translations(ja);
        gpui_component::set_locale(if ja { "ja" } else { "en" });
    }

    pub(crate) fn t(&self, key: &str) -> String {
        self.locale[key].as_str().unwrap_or(key).to_string()
    }

    pub(crate) fn t_in(&self, group: &str, key: &str) -> String {
        self.locale[group][key].as_str().unwrap_or(key).to_owned()
    }

    pub(crate) fn device_history(&self) -> &V {
        &self.history.data
    }

    pub(crate) fn set_language(&mut self, locale: &str, cx: &mut App) {
        self.language = locale.into();
        self.translate(cx);
    }

    fn publish(&mut self) {
        let mut state = self.state.lock().unwrap();
        state.set_config(self.config.active_settings());
        self.snap.update = state.update.as_ref().map(|u| u.status.clone());
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        let disk = self.disk_check.elapsed() >= Duration::from_secs(1);
        self.poll_storage(disk, cx);
        if disk {
            self.disk_check = Instant::now()
        }
        self.sync_runtime(cx);
    }

    fn sync_runtime(&mut self, cx: &mut Context<Self>) {
        let request = self.page.snapshot_request();
        let (seen, snapshot) = {
            let mut s = self.state.lock().unwrap();
            // Apply discoveries to the history that survives the reset.
            let seen = if self.history.resetting() {
                Vec::new()
            } else {
                std::mem::take(&mut s.seen)
            };
            let refresh =
                !(self.page == Page::Logs && self.logs.paused) && s.changed(request, &self.snap);
            (seen, refresh.then(|| s.snapshot(request)))
        };
        let notify = snapshot.is_some() || !seen.is_empty();
        if !seen.is_empty() && !self.history.invalid {
            let mut h = (*self.history.data).clone();
            crate::storage::history::record(&mut h, seen);
            if let Err(e) = self.history.edit(h) {
                self.error = format!("{e:#}")
            }
        }
        if let Some(snapshot) = snapshot {
            if request == SnapshotRequest::Logs && self.snap.logs != snapshot.logs {
                self.logs.dirty = true
            }
            self.snap = snapshot;
        }
        if notify {
            cx.notify();
        }
    }

    fn refresh_snapshot(&mut self) {
        self.snap = self
            .state
            .lock()
            .unwrap()
            .snapshot(self.page.snapshot_request());
    }

    fn refresh_levels(&mut self, cx: &mut Context<Self>) {
        if self.page == Page::Home && self.state.lock().unwrap().refresh_levels(&mut self.snap) {
            cx.notify();
        }
    }
}

pub(crate) fn level(id: &str, value: Option<f64>, window: &mut Window, cx: &mut App) -> Div {
    let percent = value.map_or(0, |v| motion::meter_percent(id, v, window, cx));
    box_row().gap(px(2.)).when(percent > 0, |d| {
        d.min_w(px(52.))
            .justify_end()
            .child(icon("level", 14.))
            .child(format!("{percent}%"))
    })
}

pub(crate) fn status_icon(status: &'static str) -> Option<Div> {
    (!status.is_empty()).then(|| icon(status, 20.))
}
