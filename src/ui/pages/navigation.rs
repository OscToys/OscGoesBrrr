use super::*;

#[derive(Clone, Copy)]
enum Destination {
    Internal(Page),
    Link(&'static str, &'static str),
}

impl Desktop {
    pub(in crate::ui) fn navigation(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut nav = div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(theme::SIDEBAR_WIDTH))
            .h_full()
            .bg(rgb(theme::CHROME))
            .border_r_1()
            .border_color(rgb(theme::DIVIDER));
        use Destination::{Internal, Link};
        let destinations = [
            Internal(Page::Home),
            Internal(Page::Logs),
            Internal(Page::AvatarDebugger),
            Link("discord", "https://osc.toys/discord"),
            Link(
                "group",
                "https://vrchat.com/home/group/grp_b64197f9-2d97-499a-93d3-1e3a37c944ae",
            ),
        ];
        // Round the cumulative height so each row tracks the browser's
        // fractional line box without losing a pixel every three items.
        let edge = |i: usize| (i as f32 * 42.33).round();
        for (i, destination) in destinations.into_iter().enumerate() {
            let (id, selected) = match destination {
                Internal(page) => (page.id(), self.page == page),
                Link(id, _) => (id, false),
            };
            nav = nav.child(
                box_row()
                    .id(id)
                    .h(px(edge(i + 1) - edge(i)))
                    .gap(px(10.))
                    .items_start()
                    .p(px(10.))
                    .border_b_1()
                    .border_color(rgb(theme::DIVIDER))
                    .actionable(self.t(id))
                    .aria_selected(selected)
                    .text_size(px(18.))
                    .line_height(px(20.))
                    .when(selected, |d| d.bg(rgb(theme::NAV_SELECTED)))
                    .hover(move |d| {
                        if selected {
                            d
                        } else {
                            d.bg(rgb(theme::DIVIDER))
                        }
                    })
                    .child(
                        div()
                            .w(px(30.))
                            .relative()
                            .top(px(1.))
                            .flex()
                            .justify_center()
                            .child(icon(id, 20.)),
                    )
                    .child(self.t(id))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        match destination {
                            Link(_, url) => cx.open_url(url),
                            Internal(page) => {
                                app.commit_focused(cx);
                                app.sequence.clear();
                                app.open.remove("dev");
                                app.page = page;
                                app.logs = LogState::default();
                                app.refresh_snapshot();
                            }
                        }
                        app.open.remove("language");
                        cx.notify()
                    })),
            );
        }
        nav = nav.child(div().flex_1()).child(
            div()
                .py(px(8.))
                .border_b_1()
                .border_color(rgb(theme::DIVIDER))
                .text_center()
                .text_color(rgb(theme::VERSION))
                .text_size(px(13.))
                .child(format!("v{}", crate::update::VERSION)),
        );
        nav.child(self.language_picker(window, cx))
    }

    fn language_picker(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let system = if sys_locale::get_locale().is_some_and(|l| l.starts_with("ja")) {
            "日本語"
        } else {
            "English"
        };
        let auto = self.t("system").replace("{{language}}", system);
        let choices = [("", auto.as_str()), ("en", "English"), ("ja", "日本語")];
        let lang = choices
            .iter()
            .find(|(k, _)| self.language == *k)
            .unwrap_or(&choices[0])
            .1;
        let expanded = self.open.contains("language");
        let amount = motion::fade("language", expanded, window, cx);
        let hover = motion::Hover::new("language", motion::FAST, window, cx);
        let handles = window.use_keyed_state("language-focus", cx, |_, cx| {
            (cx.focus_handle(), choices.map(|_| cx.focus_handle()))
        });
        let (trigger_focus, items) = handles.read(cx).clone();
        let mut footer = stack().absolute().bottom_0().when(expanded, |d| {
            let trigger = trigger_focus.clone();
            let items = items.clone();
            d.on_key_down(cx.listener(move |app, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" | "tab" => {
                        app.open.remove("language");
                        window.focus(&trigger, cx);
                        cx.notify();
                        if event.keystroke.key == "tab" {
                            return;
                        }
                    }
                    "up" | "down" => {
                        let current = items.iter().position(|item| item.is_focused(window));
                        let next = if event.keystroke.key == "up" {
                            (current.unwrap_or(0) + items.len() - 1) % items.len()
                        } else {
                            current.map_or(0, |i| (i + 1) % items.len())
                        };
                        window.focus(&items[next], cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_mouse_down_out(cx.listener(|app, _, _, cx| {
                app.open.remove("language");
                cx.notify();
            }))
        });
        if expanded || amount > 0. {
            let mut menu = stack()
                .relative()
                .top(px(8. * (1. - amount)))
                .occlude()
                .opacity(amount)
                .bg(rgb(theme::MENU))
                .py_2()
                .rounded(px(theme::RADIUS))
                .shadow_md();
            for ((key, name), item) in choices.into_iter().zip(items) {
                let trigger = trigger_focus.clone();
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!("lang-{key}")))
                        .occlude()
                        .debug_selector(move || format!("lang-{key}"))
                        .when(expanded, |d| {
                            d.actionable(name.to_owned())
                                .track_focus(&item)
                                .aria_selected(self.language == key)
                        })
                        .px_4()
                        .py(px(6.))
                        .line_height(px(20.))
                        .when(self.language == key, |d| d.bg(rgb(theme::MENU_SELECTED)))
                        .hover(|d| d.bg(rgb(theme::MENU_HOVER)))
                        .child(name.to_owned())
                        .on_click(cx.listener(move |app, _, window, cx| {
                            if !app.open.remove("language") {
                                return;
                            }
                            window.focus(&trigger, cx);
                            app.set_language(key, cx);
                            if let Err(e) =
                                fs::write(app.config.path.with_file_name("native-language"), key)
                            {
                                app.error = e.to_string()
                            }
                            cx.notify();
                        })),
                );
            }
            footer = footer.child(menu);
        }
        let trigger = box_row()
            .id("language")
            .track_focus(&trigger_focus)
            .actionable(self.t("language"))
            .bg(motion::mix(theme::CHROME, theme::DIVIDER, hover.amount))
            .aria_expanded(expanded)
            .pl(px(14.))
            .pr(px(12.))
            .text_size(px(15.))
            .h(px(38.))
            .child(icon("language", 18.))
            .child(div().flex_1().child(lang.to_string()))
            .child(icon(if expanded { "up" } else { "down" }, 20.))
            .on_click(cx.listener(|app, _, _, cx| app.flip("language", cx)));
        stack()
            .relative()
            .h(px(38.))
            .child(footer.child(hover.bind(trigger)))
    }
}

#[cfg(test)]
mod tests;
