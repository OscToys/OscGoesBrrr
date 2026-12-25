use crate::plugins::vrchat::{OscStatus, QueryStatus, diagnostics::Warning};

mod contacts;
mod debugger;
pub(crate) use debugger::DebuggerState;
mod links;

use crate::ui::prelude::*;

impl Desktop {
    fn diagnostics(&self) -> String {
        let s = &self.snap.views.vrchat;
        let port = |v: Option<u16>| v.map(|v| v.to_string()).unwrap_or_else(|| self.t("na"));
        let status = |k: &str| self.t_in("status", k);
        let (query, remote, target) = match s.query {
            QueryStatus::Searching => ("searching", None, None),
            QueryStatus::ScanFailed => ("unknownError", None, None),
            QueryStatus::Failed => ("failedToConnectHttpServer", None, None),
            QueryStatus::NotFound => ("vrchatOscqueryBroadcastNotFound", None, None),
            QueryStatus::Connected {
                query_port,
                osc_port,
            } => ("success", query_port, osc_port),
        };
        let osc = match &s.osc {
            OscStatus::SocketStarting => status("socketStarting"),
            OscStatus::WaitingForFirstPacket => status("waitingForFirstPacket"),
            OscStatus::Connected => status("connected"),
            OscStatus::Stale => status("stale"),
            OscStatus::Error(reason) => reason.clone(),
        };
        let logs = if s.diagnostics.warnings.contains(&Warning::NoLogs) {
            "missing"
        } else {
            "found"
        };
        let dirs = if s.diagnostics.directories.is_empty() {
            self.t("notFound")
        } else {
            s.diagnostics.directories.join(", ")
        };
        [
            format!("OGB OSC: {}", port(s.ports.map(|p| p.0))),
            format!("OGB OSCQ: {}", port(s.ports.map(|p| p.1))),
            format!("{}: {}", self.t("oscStatus"), osc),
            format!(
                "{}: {}",
                self.t("bulk"),
                self.t(if s.bulk { "ready" } else { "waiting" })
            ),
            format!("VRC OSCQ: {}", port(remote)),
            format!("VRC OSC: {}", port(target)),
            format!("{}: {}", self.t("queryStatus"), status(query)),
            format!("{}: {}", self.t("logFiles"), self.t(logs)),
            format!("{}: {}", self.t("detected"), dirs),
        ]
        .join(" | ")
    }

    fn connection_notice(&self) -> Option<(String, Vec<String>)> {
        let (key, reasons): (_, &[&str]) =
            match (&self.snap.views.vrchat.osc, self.snap.views.vrchat.query) {
                (OscStatus::Connected, query) if self.snap.views.vrchat.bulk => {
                    return query
                        .unavailable()
                        .then(|| (self.t("queryUnavailable"), vec![]));
                }
                (OscStatus::Error(reason), _) => return Some((reason.clone(), vec![])),
                (_, QueryStatus::ScanFailed) => ("scanFailed", &[]),
                (_, QueryStatus::Searching) => ("searchingForVrchat", &[]),
                (_, QueryStatus::Failed) => ("httpFailed", &["gameClosed", "oscOff", "otherIssue"]),
                (_, QueryStatus::NotFound) => ("broadcast", &[]),
                (OscStatus::SocketStarting, _) => ("starting", &[]),
                (OscStatus::Stale, _) => (
                    "stale",
                    &["gameClosed", "stationary", "disabledNow", "otherIssue"],
                ),
                (OscStatus::WaitingForFirstPacket, _) => (
                    "firstPacket",
                    &["closed", "noMotion", "oscOff", "queryIssue"],
                ),
                (OscStatus::Connected, _) => {
                    let waiting = format!("{}: {}", self.t("bulk"), self.t("waiting"));
                    return Some((waiting, vec![]));
                }
            };
        Some((self.t(key), reasons.iter().map(|key| self.t(key)).collect()))
    }

    pub(super) fn vrchat(
        &mut self,
        c: &V,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AccordionRow {
        let ready =
            self.snap.views.vrchat.osc == OscStatus::Connected && self.snap.views.vrchat.bulk;
        let vrchat = &self.snap.views.vrchat;
        let error = |w: &Warning| {
            matches!(
                w,
                Warning::OscDisabled | Warning::SelfDisabled | Warning::OscStartup(_)
            )
        };
        let status = if !ready || vrchat.warnings().any(error) {
            "error"
        } else if vrchat.query.unavailable()
            || vrchat.warnings().next().is_some()
            || vrchat.zones.is_empty()
        {
            "warning"
        } else {
            ""
        };
        let vrchat = self.panel("vrchat", false, window, cx);
        let head = vrchat.header(56., "VRChat".into(), None, status_icon(status));
        vrchat.section(head, || {
            let mut details = inner().gap(px(theme::GUTTER));
            for (index, warning) in self.snap.views.vrchat.warnings().enumerate() {
                let label = match warning {
                    Warning::OscDisabled => self.t("oscDisabled"),
                    Warning::SelfDisabled => self.t("selfDisabled"),
                    Warning::Restricted => self.t("restricted"),
                    Warning::Logging => self.t("logging"),
                    Warning::NoLogs => self.t("noLogs"),
                    Warning::OscStartup(reason) => {
                        self.t("startFailed").replace("{{reason}}", reason)
                    }
                    Warning::HapticsDisabled => self.t("haptics"),
                    Warning::Outdated => self.t("outdated"),
                };
                details = details.child(alert(("vrchat-warning", index), label, error(warning)));
            }
            if let Some((message, reasons)) = self.connection_notice() {
                let label = std::iter::once(&message)
                    .chain(&reasons)
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join("\n");
                let notice = stack()
                    .child(message)
                    .children(reasons.into_iter().map(|reason| {
                        box_row()
                            .items_start()
                            .pl(px(8.))
                            .child(div().w(px(8.)).child("•"))
                            .child(div().flex_1().min_w_0().child(reason))
                    }));
                details = details.child(alert_content("vrchat-status", label, notice, !ready));
            }
            if ready
                && self.snap.views.vrchat.zones.is_empty()
                && !self
                    .snap
                    .views
                    .vrchat
                    .warnings()
                    .any(|w| *w == Warning::HapticsDisabled)
            {
                details = details
                    .child(alert(
                        "no-zones",
                        self.t("noZones") + &self.t("upgrade") + &self.t("upgradeEnd"),
                        false,
                    ))
                    .child(
                        self.button("upgrade".into(), self.t("upgrade"), false, cx, |_, cx| {
                            cx.open_url("https://vrcfury.com/sps/upgrade")
                        }),
                    );
            }
            let advanced = self.advanced(c, window, cx);
            let diagnostics = self.panel("diagnostics", true, window, cx);
            let head = diagnostics.header(48., self.t("diagnostics"), None, None);
            let diag = diagnostics.section(head, || {
                inner()
                    .text_size(px(theme::CAPTION_SIZE))
                    .line_height(px(20.))
                    .text_color(rgb(theme::DIAGNOSTICS))
                    .child(self.diagnostics())
            });
            details.child(accordion_group([advanced, diag], true))
        })
    }

    fn advanced(&mut self, c: &V, window: &mut Window, cx: &mut Context<Self>) -> AccordionRow {
        let settings = self.panel("advanced", true, window, cx);
        let detail = div()
            .mt(px(6.))
            .text_size(px(theme::CAPTION_SIZE))
            .line_height(px(20.))
            .child(self.t("defaults"));
        let head = settings.header(68., self.t("advanced"), Some(detail), None);
        settings.section(head, || {
            let query = self.toggle(
                c,
                "/plugins/vrchat/useOscQuery",
                ToggleKind::Setting {
                    title: self.t("useQuery"),
                    help: self.t("useQueryHelp"),
                },
                window,
                cx,
            );
            let mut proxy = FieldOutline::fixed(theme::DISABLED_BORDER)
                .field(self.t("proxy"), theme::NESTED)
                .py(px(15.))
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(theme::CAPTION_SIZE))
                        .line_height(px(20.))
                        .child(self.t("proxyHelp")),
                );
            let targets = list(&c["plugins"]["vrchat"]["oscProxy"]);
            if targets.is_empty() {
                proxy = proxy.child(
                    FieldOutline::fixed(theme::FIELD_BORDER)
                        .field(String::new(), theme::NESTED)
                        .h(px(40.))
                        .justify_center()
                        .text_color(rgb(theme::DISABLED_BORDER))
                        .text_size(px(16.))
                        .child(self.t("noTargets")),
                );
            }
            for n in 0..targets.len() {
                let path = format!("/plugins/vrchat/oscProxy/{n}");
                proxy = proxy.child(
                    box_row()
                        .child(
                            self.field(
                                c,
                                (FieldRole::Optional, &path),
                                self.t("target").replace("{{n}}", &(n + 1).to_string()),
                                &self.t("ipPort"),
                                window,
                                cx,
                            )
                            .flex_1(),
                        )
                        .child(self.remove(&path, Removal::Item("removeTarget"), window, cx)),
                );
            }
            let label = self.t("addTarget");
            let add =
                outlined("add-target", label.clone(), theme::NESTED, window, cx)
                    .h(px(37.))
                    .px(px(15.))
                    .child(label)
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.push("/plugins/vrchat/oscProxy", json!(""), cx)
                    }));
            inner()
                .gap(px(theme::GUTTER))
                .child(query)
                .child(self.field(
                    c,
                    (FieldRole::Optional, "/plugins/vrchat/maxLevelParam"),
                    self.t("maxLevel"),
                    &self.t("parameter"),
                    window,
                    cx,
                ))
                .child(self.field(
                    c,
                    (FieldRole::Optional, "/plugins/vrchat/vrcConfigDir"),
                    self.t("directory"),
                    &self.t("auto"),
                    window,
                    cx,
                ))
                .child(proxy.child(box_row().child(add)))
        })
    }
}

#[cfg(test)]
mod tests;
