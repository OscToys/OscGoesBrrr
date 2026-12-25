use super::*;
use crate::update::Status;

pub(super) enum Exit {
    Close,
    Install(Status),
}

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
            closing: false,
            file_tasks: HashMap::new(),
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
            recovered_drafts: Vec::new(),
            sliders: HashMap::new(),
            sequence: String::new(),
            disk_check: Instant::now(),
            error: String::new(),
        };
        this.translate(cx);
        // Observe unhandled keys without taking focus away from text inputs.
        let handle = window.window_handle();
        cx.observe_keystrokes(move |app, event, window, cx| {
            if window.window_handle() == handle {
                app.developer_key(event, cx);
            }
        })
        .detach();
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            // A live Desktop closes the window itself after the writes finish.
            weak.update(cx, |app, cx| app.request_close(window, cx))
                .is_err()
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
        self.prompt(
            title,
            message,
            &[accept.to_owned()],
            window,
            cx,
            move |choice, app, window, cx| {
                if choice.is_some() {
                    action(app, window, cx);
                }
            },
        );
    }

    fn prompt(
        &mut self,
        title: &str,
        message: &str,
        choices: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(Option<usize>, &mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.confirming || self.closing {
            return;
        }
        self.confirming = true;
        cx.notify();
        let count = choices.len();
        let mut buttons: Vec<_> = choices
            .iter()
            .cloned()
            .map(gpui::PromptButton::ok)
            .collect();
        buttons.push(gpui::PromptButton::cancel(self.t("cancel")));
        let response = window.prompt(
            gpui::PromptLevel::Warning,
            title,
            Some(message),
            &buttons,
            cx,
        );
        let app = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let choice = response.await;
                let _ = cx.update(|window, cx| {
                    let _ = app.update(cx, |app, cx| {
                        app.confirming = false;
                        action(choice.ok().filter(|&i| i < count), app, window, cx);
                        cx.notify();
                    });
                });
            })
            .detach();
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn listen_for_quit(
        requests: async_channel::Receiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                while requests.recv().await.is_ok() {
                    let _ = cx.update(|window, cx| {
                        let _ = weak.update(cx, |app, cx| app.request_close(window, cx));
                    });
                }
            })
            .detach();
    }

    pub(super) fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.request_exit(Exit::Close, window, cx);
    }

    pub(super) fn request_exit(
        &mut self,
        intent: Exit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.confirming || self.closing {
            return;
        }
        // Stop device sessions before waiting for disk I/O. Only cancellation
        // resumes them, including across multiple save retries.
        self.state.lock().unwrap().close_requested = true;
        let save = self.save_before_close(cx);
        let weak = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let saved = save.await;
                let _ = cx.update(|window, cx| {
                    let _ = weak.update(cx, |app, cx| match intent {
                        Exit::Close if !saved => app.confirm_unsaved(window, cx),
                        Exit::Install(expected) if !saved || !app.prepare_install(&expected) => {
                            app.state.lock().unwrap().close_requested = false;
                            cx.notify();
                        }
                        _ => window.remove_window(),
                    });
                });
            })
            .detach();
    }

    fn confirm_unsaved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Dock Quit can arrive while the window is hidden or minimized.
        window.activate_window();
        let mut details = [
            (DocumentKind::Config, &self.config),
            (DocumentKind::History, &self.history),
        ]
        .into_iter()
        .filter(|(_, doc)| doc.has_pending_changes())
        .map(|(kind, doc)| self.file_error(kind, doc))
        .collect::<Vec<_>>();
        let mut choices = Vec::new();
        let can_retry = self.recovered_drafts.is_empty();
        if can_retry {
            choices.push(self.t("retry"));
        } else {
            details.push(self.t("draftConflict"));
        }
        choices.push(self.t("quitWithoutSaving"));
        self.prompt(
            &self.t(if can_retry {
                "unsavedChanges"
            } else {
                "settingsChanged"
            }),
            &details.join("\n"),
            &choices,
            window,
            cx,
            move |choice, app, window, cx| match choice {
                Some(0) if can_retry => app.request_close(window, cx),
                Some(_) => window.remove_window(),
                None => app.state.lock().unwrap().close_requested = false,
            },
        );
    }

    pub(super) fn developer_controls(&self) -> bool {
        self.page == Page::Home && self.open.contains("dev")
    }

    fn developer_key(&mut self, event: &gpui::KeystrokeEvent, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let mods = key.modifiers;
        if self.page != Page::Home
            || self.fields.has_focus()
            || self.confirming
            || mods.control
            || mods.alt
            || mods.platform
            || mods.function
            || event.action.is_some()
            || matches!(
                event.input_preference,
                gpui::InputPreference::CharacterInput
            )
            || key.key.len() != 1
        {
            self.sequence.clear();
            return;
        }
        self.sequence.push_str(&key.key.to_ascii_lowercase());
        if self.sequence.len() > 3 {
            self.sequence.remove(0);
        }
        if self.sequence == "dev" {
            self.sequence.clear();
            self.flip("dev", cx);
        }
    }
}

impl Render for Desktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let resetting = self.config.resetting() || self.history.resetting();
        #[cfg(windows)]
        let title = title_bar(banner(), window, cx);
        #[cfg(not(windows))]
        let title = gpui_component::TitleBar::new()
            .h(px(theme::TITLE_BAR_HEIGHT))
            .bg(rgb(theme::CHROME))
            .border_color(rgb(theme::DIVIDER))
            .on_close_window(cx.listener(|app, _, window, cx| {
                app.request_close(window, cx);
            }))
            .when(!cfg!(target_os = "macos"), |t| t.pl_0())
            .child(banner().mt(px(2.)));
        div()
            .id("desktop")
            .role(gpui::Role::Group)
            .when(self.confirming, |root| {
                // The custom GPUI prompt is painted as a sibling of the
                // desktop. Keep the background visible but inert to AccessKit.
                root.a11y_synthetic_children(|tree| tree.parent_node().set_hidden())
            })
            .size_full()
            .flex()
            .flex_col()
            .font(theme::ui_font())
            .text_size(px(theme::BODY_SIZE))
            .text_color(rgb(theme::FOREGROUND))
            .bg(rgb(theme::BACKGROUND))
            .child(title)
            .when_some(self.recovered_drafts.last(), |body, draft| {
                body.child(self.draft_conflict(draft, cx))
            })
            .child(if resetting {
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(self.t("resetting"))
            } else {
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.navigation(window, cx))
                    .child(self.render_page(window, cx))
            })
    }
}
