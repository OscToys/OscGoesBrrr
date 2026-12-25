use super::device_names;
use crate::plugins::intiface::config::new_output;
use crate::plugins::intiface::{
    config::output,
    devices::{linear, select},
};
use crate::ui::prelude::*;
use std::collections::HashMap;

impl Desktop {
    pub(in crate::plugins::intiface) fn intiface_rows(
        &mut self,
        c: &V,
        indices: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<OutputRow> {
        let names = device_names(c, self.device_history(), &self.snap.views.intiface);
        let mut rows = Vec::new();
        for &i in indices {
            rows.push(self.intiface_card(c, i, &names, window, cx));
        }
        let mut available: Vec<_> = self
            .snap
            .views
            .intiface
            .outputs
            .iter()
            .filter(|(id, _)| output(c, id).is_none())
            .collect();
        available.sort_by_cached_key(|(id, _)| names[*id].to_lowercase());
        for (id, device) in available {
            let id = id.clone();
            let name = names[&id].clone();
            let link = self.t("link");
            let label = format!("{link} {name}");
            let selector = format!("unconfigured-{id}");
            rows.push(OutputRow::available(
                stack()
                    .bg(rgb(theme::SURFACE))
                    .child(
                        accordion(&selector, 62., 0.)
                            .debug_selector(move || selector.clone())
                            .child(heading(name, Some(small("Intiface".into())), false))
                            .child(level(&id, Some(device.level), window, cx))
                            .child(device_id(&id, window))
                            .child(
                                outlined(&format!("link{id}"), label, theme::SURFACE, window, cx)
                                    .min_w(px(64.))
                                    .justify_center()
                                    .child(link.to_uppercase())
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.change(
                                            |c| {
                                                if output(c, &id).is_none() {
                                                    c["outputs"]
                                                        .as_array_mut()
                                                        .unwrap()
                                                        .push(new_output(&id))
                                                }
                                            },
                                            cx,
                                        );
                                    })),
                            ),
                    )
                    .into(),
            ));
        }
        rows
    }

    fn intiface_card(
        &mut self,
        c: &V,
        i: usize,
        names: &HashMap<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> OutputRow {
        let o = &c["outputs"][i];
        let id = text(&o["id"]);
        let live = self.snap.views.intiface.outputs.get(id);
        let selection = live
            .map(|d| d.selection.as_ref())
            .unwrap_or(&self.device_history()["deviceHistory"][id]["intiface"]);
        let feature = &selection["feature"];
        let levels = live.map(|d| d.link_levels.clone()).unwrap_or_default();
        let is_linear = select(feature, o["preferLinear"] == true).is_some_and(linear);
        let dual = select(feature, false) != select(feature, true);
        let title = names.get(id).cloned().unwrap_or_else(|| id.to_owned());
        let warning = title
            .to_lowercase()
            .contains("lovense connect")
            .then_some("lovense");
        let error = live
            .is_none()
            .then_some(if self.snap.views.intiface.uri.is_some() {
                "deviceOffline"
            } else {
                "deviceUnavailable"
            });
        let card = OutputCard {
            index: i,
            title,
            provider: "Intiface".into(),
            error,
            warning,
            level: live.map(|d| d.level),
        };
        card.render(self, c, window, cx, |app, path, content, window, cx| {
            let mut content = content.child(app.links(c, path, &levels, is_linear, window, cx));
            if dual || is_linear {
                content = content.child(app.device_settings(c, path, dual, is_linear, window, cx));
            }
            content
        })
    }
}
