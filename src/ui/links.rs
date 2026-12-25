use super::*;
use crate::{plugins::links::LinkKind, routing::Modifier};

impl Desktop {
    pub(crate) fn links(
        &mut self,
        c: &V,
        path: &str,
        levels: &[f64],
        is_linear: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let o = c.pointer(path).unwrap();
        let configured = list(&o["links"]);
        let mut links = Vec::new();
        for (j, l) in configured.iter().enumerate() {
            let key = format!("{path}/links/{j}");
            let kind = LinkKind::from_link(l);
            let (label, detail) = match kind {
                Some(kind) => (self.t(kind.label), kind.input.summary(self, l)),
                None => (
                    format!("{}:{}", text(&l["plugin"]), text(&l["kind"])),
                    Some(small(self.t("pluginUnavailable"))),
                ),
            };
            let editor = self.panel(&key, true, window, cx);
            let height = if detail.is_none() { 48. } else { 54.5 };
            let head = editor
                .header(height, label, detail, None)
                .child(level(&key, levels.get(j).copied(), window, cx))
                .child(self.toggle(
                    c,
                    &format!("{key}/enabled"),
                    ToggleKind::Enabled(self.t("enableLink")),
                    window,
                    cx,
                ))
                .child(
                    self.remove(&key, Removal::Item("removeLink"), window, cx)
                        .ml(px(-4.)),
                );
            links.push(editor.section(head, || {
                let Some(kind) = kind else {
                    return inner().child(self.t("missingLink"));
                };
                let mut body = kind.input.editor(self, c, &key, is_linear, window, cx);
                if !kind.modifiers.is_empty() {
                    body = body.child(self.modifiers(l, &key, kind.modifiers, window, cx));
                }
                inner().child(body)
            }));
        }
        let add = format!("{path}/links");
        let trigger = menu_trigger(&add, self.config.generation, self.t("linkTo"), cx)
            .w_full()
            .h(px(48.))
            .child(
                box_row()
                    .w_full()
                    .gap(px(10.))
                    .pl(px(6.))
                    .child(icon("add", 20.))
                    .child(self.t("linkTo")),
            );
        let choices = LinkKind::all()
            .map(|k| (self.t(k.label), k.create()))
            .collect();
        links.push(
            stack()
                .bg(rgb(theme::NESTED))
                .child(self.add_menu(add, trigger, choices, cx))
                .into(),
        );
        let count = configured.len();
        let label = if count == 1 && self.locale["linkCount_one"].is_string() {
            self.t("linkCount_one")
        } else {
            self.t("linkCount_other")
        };
        accordion_group(links, true)
            .id(SharedString::from(format!("links-{path}")))
            .role(gpui::Role::Group)
            .aria_label(label.replace("{{count}}", &count.to_string()))
    }

    fn modifiers(
        &mut self,
        l: &V,
        path: &str,
        allowed: &[Modifier],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let modifiers = format!("{path}/mutators");
        let mut cards = stack().gap(px(8.));
        for (i, m) in list(&l["mutators"]).iter().enumerate() {
            let key = format!("{modifiers}/{i}");
            let kind = text(&m["kind"]);
            let Some(spec) = allowed.iter().find(|m| m.kind == kind) else {
                continue;
            };
            let field = spec.field;
            let max = spec.max_percent;
            let label = self.t(kind);
            let value = percentage(m[field].as_f64().unwrap_or_default());
            cards = cards.child(
                stack()
                    .border_1()
                    .border_color(rgb(theme::BUTTON_BORDER))
                    .rounded(px(theme::RADIUS))
                    .p_2()
                    .gap_2()
                    .line_height(px(20.))
                    .child(
                        box_row()
                            .justify_between()
                            .child(format!("{label} ({value})"))
                            .child(self.remove(&key, Removal::Item("removeModifier"), window, cx)),
                    )
                    .child(
                        stack()
                            .child(self.t(&format!("{kind}Help")))
                            .child(self.slider(&format!("{key}/{field}"), label, max, window, cx)),
                    ),
            );
        }
        let mut choices = vec![];
        for spec in allowed {
            if !list(&l["mutators"]).iter().any(|m| m["kind"] == spec.kind) {
                let modifier = json!({"kind":spec.kind, (spec.field):spec.default});
                choices.push((self.t(spec.kind), modifier));
            }
        }
        if !choices.is_empty() {
            let trigger = menu_trigger(
                &modifiers,
                self.config.generation,
                self.t("addModifier"),
                cx,
            )
            .h(px(theme::BUTTON_HEIGHT - 2.))
            .child(
                box_row()
                    .text_color(rgb(theme::PRIMARY))
                    .child(self.t("addModifier").to_uppercase())
                    .child(icon("dropdown", 18.)),
            );
            cards = cards.child(
                row().child(
                    outlined_frame(&modifiers, theme::NESTED, window, cx)
                        .child(self.add_menu(modifiers, trigger, choices, cx)),
                ),
            );
        }
        cards
    }
}
