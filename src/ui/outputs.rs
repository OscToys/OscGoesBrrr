//! Dispatch each saved output once, retaining its original JSON index for edits.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Order {
    Connected(usize),
    Offline(usize),
    Available,
}

pub(crate) struct OutputRow {
    order: Order,
    row: AccordionRow,
}

impl OutputRow {
    pub(crate) fn available(row: AccordionRow) -> Self {
        Self {
            order: Order::Available,
            row,
        }
    }
}

pub(crate) struct OutputCard {
    pub index: usize,
    pub title: String,
    pub provider: String,
    pub error: Option<&'static str>,
    pub warning: Option<&'static str>,
    pub level: Option<f64>,
}

impl OutputCard {
    fn status(&self) -> &'static str {
        if self.error.is_some() {
            "error"
        } else if self.warning.is_some() {
            "warning"
        } else {
            ""
        }
    }

    pub(crate) fn render(
        self,
        app: &mut Desktop,
        c: &V,
        window: &mut Window,
        cx: &mut Context<Desktop>,
        body: impl FnOnce(&mut Desktop, &str, Div, &mut Window, &mut Context<Desktop>) -> Div,
    ) -> OutputRow {
        let path = format!("/outputs/{}", self.index);
        let id = text(&c["outputs"][self.index]["id"]);
        let device = app.panel(&path, false, window, cx);
        let status = status_icon(self.status());
        let head = device
            .header(62., self.title, Some(small(self.provider)), status)
            .child(level(&path, self.level, window, cx))
            .child(device_id(id, window).mr(px(4.)))
            .child(app.toggle(
                c,
                &format!("{path}/enabled"),
                ToggleKind::Enabled(app.t("enableDevice")),
                window,
                cx,
            ))
            .child(app.remove(&path, Removal::Device, window, cx).ml(px(4.)));
        OutputRow {
            order: if self.level.is_some() {
                Order::Connected(self.index)
            } else {
                Order::Offline(self.index)
            },
            row: device.section(head, || {
                let content = inner()
                    .gap(px(16.))
                    .children(
                        self.error
                            .map(|key| alert(("output-error", self.index), app.t(key), true)),
                    )
                    .children(
                        self.warning
                            .map(|key| alert(("output-warning", self.index), app.t(key), false)),
                    );
                body(app, &path, content, window, cx)
            }),
        }
    }
}

impl Desktop {
    pub(super) fn output_rows(
        &mut self,
        config: &V,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AccordionRow> {
        let mut by_plugin = HashMap::<&str, Vec<usize>>::new();
        for (i, output) in list(&config["outputs"]).iter().enumerate() {
            by_plugin
                .entry(text(&output["plugin"]))
                .or_default()
                .push(i);
        }
        let mut rows = Vec::new();
        for plugin in crate::plugins::outputs() {
            // Even a plugin with no saved outputs may have newly discovered devices.
            let indices = by_plugin.remove(plugin.id()).unwrap_or_default();
            rows.extend(plugin.rows(self, config, &indices, window, cx));
        }
        for index in by_plugin.into_values().flatten() {
            let output = &config["outputs"][index];
            let card = OutputCard {
                index,
                title: format!("{}:{}", text(&output["plugin"]), text(&output["id"])),
                provider: self.t("pluginUnavailable"),
                error: None,
                warning: Some("missingOutput"),
                level: None,
            };
            rows.push(card.render(
                self,
                config,
                window,
                cx,
                |app, path, content, window, cx| {
                    content.child(app.links(config, path, &[], false, window, cx))
                },
            ));
        }
        rows.sort_by_key(|r| r.order);
        rows.into_iter().map(|r| r.row).collect()
    }
}

pub(crate) fn device_id(id: &str, window: &Window) -> Div {
    box_row()
        .gap(px(2.))
        .child(icon("label", 14.))
        .child(titled_text("device-id", id.to_owned()).max_w(window.viewport_size().width * 0.16))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::intiface::{OutputSnapshot, config::new_output};

    #[test]
    fn offline_errors_take_priority_over_vendor_warnings() {
        let mut card = OutputCard {
            index: 0,
            title: "Lovense Connect".into(),
            provider: "Intiface".into(),
            error: Some("deviceOffline"),
            warning: Some("lovense"),
            level: None,
        };
        assert_eq!(card.status(), "error");
        card.error = None;
        assert_eq!(card.status(), "warning");
    }

    #[gpui::test]
    fn output_owners_keep_original_indices_and_do_not_claim_foreign_ids(
        cx: &mut gpui::TestAppContext,
    ) {
        let (_dir, view, cx) = test_desktop(cx);
        cx.simulate_accessibility_activation();
        let tree = cx.update(|window, cx| {
            view.update(cx, |app, cx| {
                let mut config = defaults();
                config["outputs"] = json!([
                    {"plugin":"other", "id":"intiface.0.0", "links":[
                        {"plugin":"custom", "kind":"constant"}
                    ], "extra":42},
                    new_output("intiface.1.0"),
                    new_output("intiface.2.0"),
                    {"plugin":"audio", "id":"intiface.2.0", "links":[]}
                ]);
                app.config.edit(config.clone()).unwrap();
                for id in ["intiface.0.0", "intiface.2.0"] {
                    app.snap
                        .views
                        .intiface
                        .outputs
                        .insert(id.to_owned(), OutputSnapshot::default());
                }
                app.open.insert("/outputs/0".into());
                assert_eq!(*app.config.data, config);
                cx.notify();
            });
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json().unwrap()
        });
        assert!(tree.contains("other:intiface.0.0"));
        assert!(tree.contains("custom:constant"));
        let positions = [
            "remove/outputs/2",
            "remove/outputs/0",
            "remove/outputs/1",
            "remove/outputs/3",
            "unconfigured-intiface.0.0",
        ]
        .map(|key| cx.debug_bounds(key).unwrap().top());
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(cx.debug_bounds("unconfigured-intiface.2.0").is_none());
    }
}
