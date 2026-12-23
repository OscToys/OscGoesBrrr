use super::value::write_field;
use super::*;
use gpui_component::input::{InputEvent, InputState};

#[derive(Clone, Copy)]
pub(crate) enum TextBinding {
    Setting(FieldRole),
    Live(fn(&mut Desktop, String)),
}

impl Desktop {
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
        self.change(|config| write_field(config, role, path, &value), cx);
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
        let (field, _) = self.bound_input(c, (role, path), placeholder, window, cx);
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
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, Entity<InputState>) {
        let initial = match c.pointer(path) {
            Some(v) if v.is_number() => v.to_string(),
            Some(v) => text(v).to_string(),
            None => String::new(),
        };
        self.text_input(
            path,
            initial,
            placeholder,
            TextBinding::Setting(role),
            window,
            cx,
        )
    }

    pub(crate) fn text_input(
        &mut self,
        path: &str,
        initial: String,
        placeholder: &str,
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
        let field = text_field(
            &input,
            role.is_none().then_some(placeholder),
            move |_, cx| {
                let _ = app.update(cx, |app, cx| {
                    app.fields.discard(&key);
                    cx.notify();
                });
            },
        );
        (field, input)
    }
}
