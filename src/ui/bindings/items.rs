use super::*;
use gpui::Stateful;
use gpui_component::menu::{DropdownMenu, PopupMenuItem};

#[derive(Clone, Copy)]
pub(crate) enum Removal {
    Device,
    Item(&'static str),
}

// Array positions in a JSON pointer can shift after deletion. Keep the
// expansion state of surviving rows, including their nested accordions.
pub(super) fn index_under<'a>(path: &'a str, parent: &str) -> Option<(usize, &'a str)> {
    let item = path.strip_prefix(parent)?.strip_prefix('/')?;
    let end = item.find('/').unwrap_or(item.len());
    Some((item[..end].parse().ok()?, &item[end..]))
}

impl Desktop {
    pub(crate) fn push(&mut self, parent: &str, value: V, cx: &mut Context<Self>) {
        let i = list(self.config.data.pointer(parent).unwrap_or(&V::Null)).len();
        if self.change(
            |c| {
                if let Some(array) = c.pointer_mut(parent).and_then(V::as_array_mut) {
                    array.push(value);
                }
            },
            cx,
        ) {
            self.open.insert(format!("{parent}/{i}"));
        }
    }

    pub(in crate::ui) fn add_menu(
        &self,
        path: String,
        trigger: Button,
        choices: Vec<(String, V)>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let app = cx.weak_entity();
        // Array indices only identify a row within this immutable document.
        // A queued click can outlive the popover that produced it.
        let shown = self.config.data.clone();
        trigger.dropdown_menu(move |mut popup, _, _| {
            for (label, item) in &choices {
                let app = app.clone();
                let shown = shown.clone();
                let parent = path.clone();
                let value = item.clone();
                popup = popup.item(PopupMenuItem::new(label.clone()).on_click(move |_, _, cx| {
                    let _ = app.update(cx, |app, cx| {
                        if Arc::ptr_eq(&shown, &app.config.data) && app.config.ready() {
                            app.push(&parent, value.clone(), cx);
                        } else {
                            app.error = app.t("settingsChanged");
                            cx.notify();
                        }
                    });
                }));
            }
            popup
        })
    }

    pub(crate) fn remove(
        &self,
        path: &str,
        kind: Removal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (parent, n) = path.rsplit_once('/').unwrap();
        let parent = parent.to_owned();
        let i = n.parse::<usize>().unwrap();
        let selector = format!("remove{path}");
        let key = match kind {
            Removal::Device => "unlink",
            Removal::Item(key) => key,
        };
        let label = self.t(key).replace("{{n}}", &(i + 1).to_string());
        delete_button(&selector, label, window, cx)
            .debug_selector(move || selector.clone())
            .child(icon("remove", 20.))
            .on_click(cx.listener(move |app, _, window, cx| {
                if !matches!(kind, Removal::Device) {
                    app.remove_item(&parent, i, cx);
                    return;
                }
                let generation = app.config.generation;
                let parent = parent.clone();
                let Some(id) = app.config.data["outputs"][i]["id"]
                    .as_str()
                    .map(str::to_owned)
                else {
                    return;
                };
                app.confirm(
                    &app.t("removeDevice"),
                    &app.t("removeWarning"),
                    &app.t("remove"),
                    window,
                    cx,
                    move |app, _, cx| {
                        // The document can reload while the prompt is open.
                        if app.config.generation == generation
                            && app.config.data["outputs"][i]["id"] == id
                        {
                            app.remove_item(&parent, i, cx);
                        }
                    },
                );
            }))
    }

    pub(in crate::ui) fn remove_item(&mut self, parent: &str, i: usize, cx: &mut Context<Self>) {
        if !self.change(
            |c| {
                if let Some(a) = c.pointer_mut(parent).and_then(V::as_array_mut)
                    && i < a.len()
                {
                    a.remove(i);
                }
            },
            cx,
        ) {
            return;
        }
        self.open = self
            .open
            .drain()
            .filter_map(|path| match index_under(&path, parent) {
                Some((index, _)) if index == i => None,
                Some((index, suffix)) if index > i => {
                    Some(format!("{parent}/{}{suffix}", index - 1))
                }
                _ => Some(path),
            })
            .collect();
        // Callbacks capture their original path. Rebind only shifted rows.
        let unchanged = |key: &str| index_under(key, parent).is_none_or(|(index, _)| index < i);
        self.fields.retain(unchanged);
        self.sliders.retain(|key, _| unchanged(key));
    }
}
