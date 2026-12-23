use super::*;

impl Desktop {
    pub fn new(
        config: Document,
        history: Document,
        state: Shared,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let language =
            fs::read_to_string(config.path.with_file_name("native-language")).unwrap_or_default();
        let mut this = Self {
            confirming: false,
            config,
            history,
            state,
            snap: Snapshot::default(),
            page: Page::Home,
            home: HomeState::default(),
            logs: LogState::default(),
            debugger: DebuggerState::default(),
            locale: V::Null,
            language,
            open: HashSet::new(),
            fields: TextFields::default(),
            sliders: HashMap::new(),
            sequence: String::new(),
            disk_check: Instant::now(),
            error: String::new(),
        };
        this.translate(cx);
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |app, cx| app.request_close(window, cx))
                .unwrap_or(true)
        });
        this
    }

    // A blocking native dialog pumps Windows messages inside the click handler.
    // Let GPUI release the app borrow before the next refresh runs.
    pub(super) fn confirm(
        &mut self,
        title: &str,
        message: &str,
        accept: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.confirming {
            return;
        }
        self.confirming = true;
        let response = window.prompt(
            gpui::PromptLevel::Warning,
            title,
            Some(message),
            &[
                gpui::PromptButton::ok(accept.to_owned()),
                gpui::PromptButton::cancel(self.t("cancel")),
            ],
            cx,
        );
        let app = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let accepted = matches!(response.await, Ok(0));
                let _ = cx.update(|window, cx| {
                    let _ = app.update(cx, |app, cx| {
                        app.confirming = false;
                        if accepted {
                            action(app, window, cx);
                            cx.notify();
                        }
                    });
                });
            })
            .detach();
    }

    fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.confirming {
            return false;
        }
        if self.save_before_close(cx) {
            return true;
        }
        self.confirm(
            "OscGoesBrrr",
            &self.t("unsavedChanges"),
            "OK",
            window,
            cx,
            |_, window, _| {
                window.remove_window();
            },
        );
        false
    }

    pub(super) fn save_before_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.commit_focused(cx);
        self.poll(cx);
        let saved = self.config.flush() & self.history.flush();
        cx.notify();
        saved
    }
}

impl Render for Desktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.render_page(window, cx);
        #[cfg(windows)]
        let title = title_bar(banner(), window, cx);
        #[cfg(not(windows))]
        let title = gpui_component::TitleBar::new()
            .h(px(theme::TITLE_BAR_HEIGHT))
            .bg(rgb(theme::CHROME))
            .border_color(rgb(theme::DIVIDER))
            .on_close_window(cx.listener(|app, _, window, cx| {
                if app.request_close(window, cx) {
                    window.remove_window();
                }
            }))
            .when(!cfg!(target_os = "macos"), |t| t.pl_0())
            .child(banner().mt(px(2.)));
        div()
            .size_full()
            .flex()
            .flex_col()
            .font(theme::ui_font())
            .text_size(px(theme::BODY_SIZE))
            .text_color(rgb(theme::FOREGROUND))
            .bg(rgb(theme::BACKGROUND))
            .on_key_down(cx.listener(|app, event: &KeyDownEvent, _, cx| {
                if !app.fields.has_focus() && event.keystroke.key.len() == 1 {
                    app.sequence.push_str(&event.keystroke.key);
                    if app.sequence.len() > 3 {
                        app.sequence.remove(0);
                    }
                    if app.sequence == "dev" {
                        app.flip("dev", cx)
                    }
                }
            }))
            .child(title)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.navigation(window, cx))
                    .child(page),
            )
    }
}
