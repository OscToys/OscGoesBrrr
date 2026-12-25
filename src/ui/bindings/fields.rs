use super::items::index_under;
use super::value::write_field;
use super::*;
use gpui_component::input::{InputEvent, InputState};

fn displayed_value(c: &V, path: &str) -> String {
    match c.pointer(path) {
        Some(v) if v.is_number() => v.to_string(),
        Some(v) => text(v).to_string(),
        None => String::new(),
    }
}

// Input callbacks capture a JSON pointer. Only reuse them if it still refers
// to the same field. A matching array index alone isn't a device identity.
pub(super) fn same_field(before: &V, after: &V, path: &str) -> bool {
    if before.pointer(path) != after.pointer(path) {
        return false;
    }
    let Some((index, suffix)) = index_under(path, "/outputs") else {
        return true;
    };
    let old = &before["outputs"][index];
    let new = &after["outputs"][index];
    if old["plugin"] != new["plugin"] || old["id"] != new["id"] {
        return false;
    }
    let Some((index, _)) = index_under(suffix, "/links") else {
        return true;
    };
    // Links have no stable IDs. For repeated kinds, a changed row could
    // be a different link with the same initial text.
    let link = &old["links"][index];
    let same_kind = |l: &V| l["plugin"] == link["plugin"] && l["kind"] == link["kind"];
    let unique = |o: &V| list(&o["links"]).iter().filter(|l| same_kind(l)).count() == 1;
    let current = &new["links"][index];
    link == current || (same_kind(current) && unique(old) && unique(new))
}

#[derive(Clone, Copy)]
pub(crate) enum TextBinding {
    Setting(FieldRole),
    Live(fn(&mut Desktop, String)),
}

impl Desktop {
    pub(in crate::ui) fn reconcile_fields(&mut self, before: &V, cx: &App) {
        self.sliders.clear();
        let keep = self.fields.focused().and_then(|(path, role)| {
            (role.is_none() || (self.config.ready() && same_field(before, &self.config.data, path)))
                .then(|| path.to_owned())
        });
        if keep.is_none()
            && let Some((_, path, text)) = self.fields.take_focused(cx)
            && text != displayed_value(before, &path)
        {
            self.recovered_drafts.push(text);
        }
        self.fields.retain(|path| keep.as_deref() == Some(path));
    }

    pub(in crate::ui) fn commit_focused(&mut self, cx: &mut Context<Self>) {
        if let Some((role, path, value)) = self.fields.take_focused(cx) {
            self.commit(role, &path, value, cx);
        }
    }

    pub(in crate::ui) fn commit(
        &mut self,
        role: FieldRole,
        path: &str,
        value: String,
        cx: &mut Context<Self>,
    ) {
        // Opening and leaving a field must preserve the original document,
        // even if today's editor would normalize a newly entered value.
        if value != displayed_value(&self.config.data, path) {
            self.change(|config| write_field(config, role, path, &value), cx);
        }
    }

    pub(crate) fn field(
        &mut self,
        c: &V,
        (role, path): (FieldRole, &str),
        label: String,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let (field, _) = self.bound_input(c, (role, path), (&label, placeholder), window, cx);
        let surface = if role == FieldRole::OptionalOnSurface {
            theme::SURFACE
        } else {
            theme::NESTED
        };
        FieldOutline::new(path, self.fields.is_focused(path), window, cx)
            .field(label, surface)
            .h(px(40.))
            .justify_center()
            .child(field)
    }

    pub(crate) fn field_focused(&self, path: &str) -> bool {
        self.fields.is_focused(path)
    }

    pub(crate) fn commit_suggestion(
        &mut self,
        role: FieldRole,
        path: &str,
        input: &Entity<InputState>,
        value: String,
        cx: &mut Context<Self>,
    ) {
        if self.fields.is_current(path, input) {
            self.fields.discard(path);
            self.commit(role, path, value, cx);
            cx.notify();
        }
    }

    pub(crate) fn bound_input(
        &mut self,
        c: &V,
        (role, path): (FieldRole, &str),
        labels: (&str, &str),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, Entity<InputState>) {
        let initial = displayed_value(c, path);
        self.text_input(
            path,
            initial,
            labels,
            TextBinding::Setting(role),
            window,
            cx,
        )
    }

    pub(crate) fn text_input(
        &mut self,
        path: &str,
        initial: String,
        (label, placeholder): (&str, &str),
        binding: TextBinding,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, Entity<InputState>) {
        let key = path.to_owned();
        let role = match binding {
            TextBinding::Setting(role) => Some(role),
            TextBinding::Live(_) => None,
        };
        let input = self.fields.input(
            path,
            initial,
            placeholder,
            window,
            cx,
            move |app, state, event, window, cx| {
                if let Some(value) = app.fields.edit(&key, state, event, role, cx) {
                    match binding {
                        TextBinding::Setting(role) => app.commit(role, &key, value, cx),
                        TextBinding::Live(update) => update(app, value),
                    }
                }
                if role.is_some() && matches!(event, InputEvent::PressEnter { .. }) {
                    window.blur(cx);
                }
                cx.notify();
            },
        );
        let key = path.to_owned();
        let app = cx.weak_entity();
        let field = text_field(&input, label, role.is_none(), move |_, cx| {
            let _ = app.update(cx, |app, cx| {
                app.fields.discard(&key);
                cx.notify();
            });
        });
        (field, input)
    }
}
