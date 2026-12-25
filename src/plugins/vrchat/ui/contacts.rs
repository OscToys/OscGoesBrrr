use super::super::config::{PLUG, SOCKET, TOUCH};
use crate::ui::prelude::*;

impl Desktop {
    pub(super) fn contact_summary(&self, l: &V) -> Div {
        let k = text(&l["kind"]);
        let mut names = vec![];
        for key in ["include", "exclude"] {
            for value in list(&l["filter"][key]) {
                let id = text(value).trim();
                if !id.is_empty() {
                    names.push(if key == "exclude" {
                        format!("-{id}")
                    } else {
                        id.to_owned()
                    })
                }
            }
        }
        if names.is_empty() {
            names.push(self.t("all"))
        }
        let mut targets = vec![];
        for party in ["others", "self"] {
            let opposing = if k == PLUG { "sockets" } else { "plugs" };
            if k != TOUCH && l[opposing]["mode"] != "off" && l[opposing][party] == true {
                targets.push(
                    self.t(if party == "others" { "other" } else { "mine" })
                        .replace("{{item}}", &self.t(opposing)),
                );
            }
            if l["hands"]["mode"] != "off" && l["hands"][party] == true {
                targets.push(self.t(if party == "others" {
                    "otherHands"
                } else {
                    "myHands"
                }))
            }
            if party == "others" {
                if k == PLUG && l["plugs"]["mode"] != "off" {
                    targets.push(self.t("otherPlugs"))
                }
                if k == SOCKET && l["sockets"]["mode"] != "off" {
                    targets.push(self.t("otherSockets"))
                }
            }
        }
        if targets.is_empty() {
            targets.push(self.t("none"))
        }
        box_row()
            .gap(px(7.))
            .min_w_0()
            .child(small(names.join(", ")).max_w(gpui::relative(0.5)))
            .child(icon("directions", 11.))
            .child(small(targets.join(", ")).min_w_0())
    }

    pub(super) fn contacts(
        &mut self,
        mut body: Div,
        c: &V,
        path: &str,
        linear: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let l = c.pointer(path).unwrap();
        let k = text(&l["kind"]);
        let (item, items, features) = match k {
            PLUG => ("plug", "plugs", &["sockets", "hands", "plugs"][..]),
            SOCKET => ("socket", "sockets", &["plugs", "hands", "sockets"][..]),
            _ => ("touchZone", "touchZones", &["hands"][..]),
        };
        let item_id = format!("{} ID", self.t(item));
        body = body.child(self.t("trigger").replace("{{item}}", &self.t(items)));
        let filters = self.filters(c, path, &item_id, items, window, cx);
        body = body.child(filters).child(self.t("touchedBy"));
        let mut groups = stack().gap(px(8.));
        for &feature in features {
            let input = &l[feature];
            let label = self.t(if k == TOUCH { "handsAndPlugs" } else { feature });
            let others_only = matches!((k, feature), (PLUG, "plugs") | (SOCKET, "sockets"));
            let target = format!("{path}/{feature}/mode");
            let modes = if linear {
                let on = input["mode"] != "off";
                box_row()
                    .gap_0()
                    .child(
                        switch(target.clone(), on, label.clone(), false, window, cx).on_click(
                            cx.listener(move |app, _, _, cx| {
                                app.set_mode(&target, if on { "off" } else { "proximity" }, cx);
                            }),
                        ),
                    )
                    .into_any_element()
            } else {
                let choices = ["off", "movement", "proximity"]
                    .map(|mode| (mode, self.t(mode), input["mode"] == mode));
                let path = target.clone();
                let select = move |app: &mut Self, mode: &str, cx: &mut Context<Self>| {
                    app.set_mode(&path, mode, cx)
                };
                choice_group(&target, label.clone(), &choices, window, cx, select)
                    .into_any_element()
            };
            let target = format!("{path}/{feature}");
            let choices = if others_only {
                vec![("others", self.t("others"), true)]
            } else {
                ["self", "others"]
                    .map(|key| (key, self.t(key), input[key] == true))
                    .to_vec()
            };
            let players = format!("{label}: {}", self.t("players"));
            let path = target.clone();
            let toggle = move |app: &mut Self, party: &str, cx: &mut Context<Self>| {
                app.change(
                    |v| {
                        if let Some(dst) = v.pointer_mut(&path) {
                            toggle_party(dst, party);
                        }
                    },
                    cx,
                );
            };
            let parties = choice_group(&target, players, &choices, window, cx, toggle);
            groups = groups.child(
                stack()
                    .gap(px(4.))
                    .line_height(px(20.))
                    .child(label)
                    .child(row().child(modes).child(parties)),
            );
        }
        body.child(groups)
    }

    fn filters(
        &mut self,
        c: &V,
        path: &str,
        item_id: &str,
        items: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let l = c.pointer(path).unwrap();
        let k = text(&l["kind"]);
        let suggestions: Vec<_> = self
            .snap
            .views
            .vrchat
            .zones
            .iter()
            .filter(|(family, _)| family == k)
            .map(|(_, id)| id.clone())
            .collect();
        let suggested = !suggestions.is_empty();
        let mut filters = stack().gap(px(6.));
        if list(&l["filter"]["include"]).is_empty() {
            filters = filters.child(
                box_row()
                    .h(px(40.))
                    .px(px(13.))
                    .gap(px(8.))
                    .border_1()
                    .rounded(px(theme::RADIUS))
                    .border_color(rgb(theme::FIELD_BORDER))
                    .text_size(px(16.))
                    .text_color(rgb(theme::PLACEHOLDER))
                    .child(icon("add", 20.))
                    .child(self.t("allItems").replace("{{item}}", &self.t(items))),
            );
        }
        let mut adds = row().gap(px(6.));
        for (group, removal) in [
            ("include", Removal::Item("removeInclude")),
            ("exclude", Removal::Item("removeExclude")),
        ] {
            let base = format!("{path}/filter/{group}");
            for (n, _) in list(&l["filter"][group]).iter().enumerate() {
                let key = format!("{base}/{n}");
                let label = format!("{} {} {}", self.t(group), item_id, n + 1);
                let (draft, input) = self.bound_input(
                    c,
                    (FieldRole::Identifier, &key),
                    (&label, item_id),
                    window,
                    cx,
                );
                // Keep the thin outline while the suggestion list is open.
                let focus = !suggested && self.field_focused(&key);
                let outline = FieldOutline::new(&key, focus, window, cx);
                let id = key.clone();
                let field = box_row()
                    .debug_selector(move || format!("filter-{id}"))
                    .w_full()
                    .h(px(40.))
                    .relative()
                    .child(outline.stroke())
                    .pl(px(if suggested { 6. } else { 14. }))
                    .pr(px(if suggested { 5. } else { 10. }))
                    .gap(px(if suggested { 16. } else { 8. }))
                    .child(icon(if group == "include" { "add" } else { "minus" }, 20.))
                    .child(draft.min_w_0().flex_1())
                    .child(self.remove(&key, removal, window, cx));
                let view = cx.weak_entity();
                filters = filters.child(autocomplete(
                    field,
                    input.clone(),
                    &suggestions,
                    move |value, window, cx| {
                        let _ = view.update(cx, |app, cx| {
                            app.commit_suggestion(FieldRole::Identifier, &key, &input, value, cx);
                        });
                        window.blur(cx);
                    },
                    window,
                    cx,
                ));
            }
            let label = self.t(group);
            let button = outlined(&base, label.clone(), theme::NESTED, window, cx)
                .child(filter_sign(group))
                .child(label.to_uppercase())
                .on_click(cx.listener(move |app, _, _, cx| app.push(&base, json!(""), cx)));
            adds = adds.child(button);
        }
        filters.child(adds)
    }

    fn set_mode(&mut self, target: &str, mode: &str, cx: &mut Context<Self>) {
        self.change(
            |v| {
                if let Some(dst) = v.pointer_mut(target) {
                    *dst = json!(mode);
                }
            },
            cx,
        );
    }
}

fn filter_sign(group: &str) -> Div {
    let sign = if group == "include" {
        icon("add", 18.)
    } else {
        icon("minus", 18.)
    };
    box_row().w(px(15.)).justify_center().child(sign)
}

// A contact must always have at least one source.
fn toggle_party(input: &mut V, party: &str) {
    let other = if party == "self" { "others" } else { "self" };
    input[party] = json!(input[party] != true);
    if input[party] == false && input[other] == false {
        input[other] = json!(true);
    }
}

#[test]
fn toggling_last_source_selects_other_party() {
    let mut input = json!({"self":true,"others":false});
    toggle_party(&mut input, "self");
    assert_eq!(input, json!({"self":false,"others":true}));
    toggle_party(&mut input, "self");
    assert_eq!(input, json!({"self":true,"others":true}));
}
