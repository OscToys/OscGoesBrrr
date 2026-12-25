use super::*;
use gpui::Stateful;
use gpui_component::slider::SliderEvent;

pub(crate) enum ToggleKind {
    Enabled(String),
    Setting { title: String, help: String },
    Preference(String),
}

impl Desktop {
    pub(in crate::ui) fn beta_updates(
        &self,
        c: &V,
        cx: &Context<Self>,
    ) -> gpui_component::checkbox::Checkbox {
        let title = self.t("betaUpdates");
        gpui_component::checkbox::Checkbox::new("beta-updates")
            .w_full()
            .checked(c["releaseChannel"] == "beta")
            .accessibility_label(title.clone())
            .child(switch_description(title, self.t("betaUpdatesWarning")))
            .on_change(cx.listener(|app, checked, _, cx| {
                app.change(
                    |c| {
                        if *checked {
                            c["releaseChannel"] = json!("beta");
                        } else {
                            c.as_object_mut().unwrap().remove("releaseChannel");
                        }
                    },
                    cx,
                );
            }))
    }

    pub(crate) fn panel(
        &self,
        key: &str,
        nested: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Panel {
        let open = self.open.contains(key);
        let id = key.to_owned();
        let toggle = cx.listener(move |app, _, _, cx| app.flip(&id, cx));
        Panel::new(key, open, nested, window, cx, toggle)
    }

    pub(in crate::ui) fn flip(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.open.remove(key) {
            self.open.insert(key.to_string());
        }
        cx.notify();
    }

    pub(crate) fn button(
        &self,
        id: String,
        label: String,
        selected: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Button {
        button(id, label, selected).on_click(cx.listener(move |app, _, _, cx| {
            action(app, cx);
            cx.notify()
        }))
    }

    pub(crate) fn toggle(
        &self,
        c: &V,
        path: &str,
        kind: ToggleKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let on = c
            .pointer(path)
            .and_then(V::as_bool)
            .unwrap_or(matches!(kind, ToggleKind::Enabled(_)));
        let key = path.to_string();
        let (parent, k) = path.rsplit_once('/').unwrap();
        let parent = parent.to_owned();
        let k = k.to_owned();
        let control = match kind {
            ToggleKind::Enabled(label) => switch(key, on, label, false, window, cx),
            ToggleKind::Preference(label) => {
                switch(key, on, label.clone(), false, window, cx).child(label)
            }
            ToggleKind::Setting { title, help } => switch(key, on, title.clone(), true, window, cx)
                .aria_description(help.clone())
                .child(switch_description(title, help)),
        };
        control.on_click(cx.listener(move |app, _, _, cx| {
            app.change(
                |c| {
                    if let Some(node) = c.pointer_mut(&parent) {
                        node[&k] = json!(!on)
                    }
                },
                cx,
            );
        }))
    }

    pub(crate) fn slider(
        &mut self,
        path: &str,
        label: String,
        max: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let v = self
            .config
            .data
            .pointer(path)
            .and_then(V::as_f64)
            .unwrap_or_default();
        let key = path.to_string();
        let state = self.sliders.entry(key.clone()).or_insert_with(|| {
            let state = cx.new(|_| {
                SliderState::new()
                    .min(0.)
                    .max(max)
                    .step(1.)
                    .default_value((v * 100.) as f32)
            });
            cx.subscribe(&state, move |app, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    app.change(
                        |c| {
                            if let Some(dst) = c.pointer_mut(&key) {
                                *dst = json!(value.start() as f64 / 100.)
                            }
                        },
                        cx,
                    );
                }
            })
            .detach();
            state
        });
        percent_slider(path, label, percentage(v), state, window, cx)
    }
}
