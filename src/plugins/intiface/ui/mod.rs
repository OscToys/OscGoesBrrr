#[cfg(test)]
use super::OutputSnapshot;
use super::Status;
#[cfg(test)]
use crate::config::defaults;
use crate::plugins::intiface::config::LinearField;
#[cfg(test)]
use crate::plugins::intiface::config::new_output;
use std::collections::HashMap;

mod outputs;

use crate::ui::prelude::*;

impl Desktop {
    pub(super) fn intiface(
        &mut self,
        c: &V,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AccordionRow {
        let i = &c["plugins"]["intiface"];
        let connected = self.snap.views.intiface.uri.is_some();
        let status = if !connected {
            "error"
        } else if self.snap.views.intiface.outputs.is_empty() {
            "warning"
        } else {
            ""
        };
        let connection = self.panel("intiface", false, window, cx);
        let head = connection.header(56., "Intiface".into(), None, status_icon(status));
        connection.section(head, || {
            let mut content = inner().gap(px(theme::GUTTER));
            if !status.is_empty() {
                let key = if connected {
                    "noDevices"
                } else if self.snap.views.intiface.off_subnet {
                    "subnet"
                } else {
                    "noIntiface"
                };
                content = content.child(alert(self.t(key), !connected))
            }
            content = content.child(
                self.toggle(
                    c,
                    "/plugins/intiface/useIntifaceMdns",
                    ToggleKind::Setting,
                    window,
                    cx,
                )
                .child(switch_description(self.t("mdns"), self.t("mdnsHelp"))),
            );
            if i["useIntifaceMdns"] == true {
                content = content.child(
                    FieldOutline::fixed(theme::DISABLED_BORDER)
                        .field(self.t("server"), theme::SURFACE)
                        .text_color(rgb(theme::DISABLED_TEXT))
                        .h(px(40.))
                        .justify_center()
                        .text_size(px(16.))
                        .child(
                            div().truncate().child(
                                self.snap
                                    .views
                                    .intiface
                                    .uri
                                    .clone()
                                    .unwrap_or_else(|| self.t("searching")),
                            ),
                        ),
                );
            } else {
                content = content.child(self.field(
                    c,
                    (
                        FieldRole::OptionalOnSurface,
                        "/plugins/intiface/intifaceAddress",
                    ),
                    self.t("server"),
                    "ws://localhost:12345",
                    window,
                    cx,
                ));
            }
            content
        })
    }

    fn device_settings(
        &mut self,
        c: &V,
        path: &str,
        dual: bool,
        linear: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut advanced = Vec::new();
        if dual {
            let preference = format!("{path}/preferLinear");
            advanced.push(
                stack()
                    .bg(rgb(theme::NESTED))
                    .child(
                        accordion(&preference, 48., 0.)
                            .child(self.t("oscillation"))
                            .child(self.toggle(
                                c,
                                &preference,
                                ToggleKind::Preference(self.t("position")),
                                window,
                                cx,
                            )),
                    )
                    .into(),
            );
        }
        if linear {
            let group = format!("{path}/linear");
            let linear = self.panel(&group, true, window, cx);
            let head = linear.header(48., self.t("stroker"), None, None);
            let stroker = linear.section(head, || {
                let mut first = row().w_full().gap(px(12.));
                let mut second = row().w_full().gap(px(12.));
                let fields = [
                    (LinearField::VELOCITY, "velocity"),
                    (LinearField::ACCELERATION, "acceleration"),
                    (LinearField::DURATION, "duration"),
                    (LinearField::MIN, "minPosition"),
                    (LinearField::MAX, "maxPosition"),
                    (LinearField::REST_POSITION, "restPosition"),
                    (LinearField::REST_TIME, "restTime"),
                ];
                for (index, (LinearField(key, default), label)) in fields.into_iter().enumerate() {
                    let field = self
                        .field(
                            c,
                            (FieldRole::OptionalNumber, &format!("{group}/{key}")),
                            self.t(label),
                            &default.to_string(),
                            window,
                            cx,
                        )
                        .flex_1();
                    if index < 3 {
                        first = first.child(field.min_w(px(224.)));
                    } else {
                        second = second.child(field.min_w(px(160.)));
                    }
                }
                inner().gap(px(16.)).child(first).child(second)
            });
            advanced.push(stroker);
        }
        accordion_group(advanced, true)
    }
}

// For naming, a live output replaces its history entry. Sensors and
// unconfigured offline outputs don't count.
fn device_names(config: &V, history: &V, snap: &Status) -> HashMap<String, String> {
    let mut selections = HashMap::new();
    for output in list(&config["outputs"]) {
        if output["plugin"] == "intiface" {
            let id = text(&output["id"]);
            if let Some(saved) = history["deviceHistory"][id].get("intiface") {
                selections.insert(id, saved);
            }
        }
    }
    for (id, output) in &snap.outputs {
        selections.insert(id.as_str(), output.selection.as_ref());
    }
    let mut counts: HashMap<&str, HashMap<Option<u64>, usize>> = HashMap::new();
    let mut rows = Vec::new();
    for (id, selection) in selections {
        let device = &selection["device"];
        let name = [
            text(&device["DeviceDisplayName"]),
            text(&device["DeviceName"]),
        ]
        .into_iter()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or(id);
        let index = device["DeviceIndex"].as_u64();
        *counts.entry(name).or_default().entry(index).or_default() += 1;
        rows.push((id, name, index, &selection["feature"]));
    }
    let mut names = HashMap::new();
    for (id, name, index, feature) in rows {
        let devices = &counts[name];
        let mut label = name.to_owned();
        if devices.len() > 1
            && let Some(i) = index
        {
            label.push_str(&format!(" [{i}]"));
        }
        if devices[&index] > 1 {
            let description = text(&feature["FeatureDescription"]).trim();
            label.push_str(" - ");
            if description.is_empty() {
                label.push_str(&format!("Output {}", feature["FeatureIndex"]));
            } else {
                label.push_str(description);
            }
        }
        names.insert(id.to_owned(), label);
    }
    names
}

#[test]
fn single_output_uses_only_device_name() {
    let selection = json!({
        "device": {"DeviceName":"Example", "DeviceIndex":1},
        "feature": {"FeatureDescription":"Motor", "FeatureIndex":0}
    });
    let mut snapshot = Status::default();
    snapshot.outputs.insert(
        "intiface.1.0".into(),
        OutputSnapshot {
            selection: selection.into(),
            ..Default::default()
        },
    );
    let names = device_names(&defaults(), &V::Null, &snapshot);
    assert_eq!(names["intiface.1.0"], "Example");
}

#[test]
fn distinguish_devices_and_outputs_across_live_and_saved_selections() {
    let mut config = defaults();
    config["outputs"] = json!([new_output("intiface.1.0")]);
    let selection = |device, feature| {
        json!({
            "device": {"DeviceDisplayName":" Example ", "DeviceIndex":device},
            "feature": {"FeatureIndex":feature}
        })
    };
    let history = json!({"deviceHistory":{
        "intiface.1.0":{"intiface":selection(1, 0)},
        "intiface.1.1":{"intiface":selection(1, 1)}
    }});
    let mut snapshot = Status::default();
    for feature in 0..2 {
        snapshot.outputs.insert(
            format!("intiface.2.{feature}"),
            OutputSnapshot {
                selection: selection(2, feature).into(),
                ..Default::default()
            },
        );
    }
    let names = device_names(&config, &history, &snapshot);
    assert_eq!(names.len(), 3);
    assert_eq!(names["intiface.1.0"], "Example [1]");
    assert_eq!(names["intiface.2.0"], "Example [2] - Output 0");
    assert_eq!(names["intiface.2.1"], "Example [2] - Output 1");
}
