use super::*;
use crate::update::Status;
#[cfg(test)]
use crate::update::{Installation, Update};
use window::Exit;

impl Desktop {
    pub(super) fn update_panel(&self, status: &Status, cx: &mut Context<Self>) -> Div {
        let message = match status {
            Status::Failed => self.t("updateFailed"),
            Status::Downloading(v) | Status::Ready(v) | Status::Manual(v, _) => {
                self.t("update").replace("{{version}}", v)
            }
        };
        let body = panel(cx)
            .flex_row()
            .items_center()
            .child(div().flex_1().min_w_0().whitespace_normal().child(message));
        let body = match status {
            Status::Ready(_) => {
                let expected = status.clone();
                body.child(
                    button("install".into(), self.t("install"), true)
                        .debug_selector(|| "install".into())
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.request_exit(Exit::Install(expected.clone()), window, cx);
                        })),
                )
            }
            Status::Manual(_, url) => {
                let url = url.clone();
                body.child(self.button(
                    "download".into(),
                    self.t("download"),
                    true,
                    cx,
                    move |_, cx| cx.open_url(&url),
                ))
            }
            Status::Downloading(_) => body.child(self.t("downloading")),
            Status::Failed => body,
        };
        let displayed = status.clone();
        body.child(
            box_row()
                .id("dismiss-update")
                .debug_selector(|| "dismiss-update".into())
                .actionable(self.t("dismiss"))
                .size(px(30.))
                .justify_center()
                .rounded_full()
                .hover(|style| style.bg(rgb(theme::ROW_HOVER)))
                .text_size(px(22.))
                .child("×")
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.home.dismissed_update = Some(displayed.clone());
                    cx.notify();
                })),
        )
    }

    pub(super) fn prepare_install(&mut self, expected: &Status) -> bool {
        match crate::update::prepare_install(&self.state, expected) {
            Ok(claimed) => claimed,
            Err(error) => {
                self.error = format!("{}  {error:#}", self.t("updateFailed"));
                self.snap.update = Some(Status::Failed);
                false
            }
        }
    }
}

#[cfg(test)]
#[gpui::test]
fn install_button_hands_off_after_both_saves_and_recovers_from_helper_failure(
    cx: &mut gpui::TestAppContext,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let (dir, view, cx) = test_desktop(cx);
    let calls = Arc::new(AtomicUsize::new(0));
    let state = cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.change(|config| config["releaseChannel"] = json!("beta"), cx);
            app.state.clone()
        })
    });
    for attempt in 1..=2 {
        let count = calls.clone();
        let path = dir.path().to_owned();
        state.lock().unwrap().update = Some(Update::ready(
            "2.0.0".into(),
            Installation::BeforeQuit(Box::new(move || {
                count.fetch_add(1, Ordering::SeqCst);
                let data: V = serde_json::from_slice(&fs::read(path.join("config.json"))?)?;
                assert_eq!(data["releaseChannel"], "beta");
                assert!(path.join("backendData.json").exists());
                anyhow::ensure!(attempt == 2, "helper failed");
                Ok(())
            })),
        ));
        cx.update(|window, cx| {
            view.update(cx, |app, cx| app.sync_runtime(cx));
            window.draw(cx).clear(cx);
        });
        let bounds = cx.debug_bounds("install").unwrap();
        cx.simulate_click(bounds.center(), Default::default());
        cx.run_until_parked();
        assert_eq!(calls.load(Ordering::SeqCst), attempt);
        if attempt == 1 {
            cx.update(|_, cx| {
                let app = view.read(cx);
                assert!(app.error.contains("helper failed"));
                assert!(matches!(app.snap.update, Some(Status::Failed)));
                assert!(state.lock().unwrap().outputs_enabled());
            });
        }
    }
    assert!(state.lock().unwrap().close_requested);
}

#[cfg(test)]
#[gpui::test]
fn install_requires_the_displayed_offer_and_defers_relaunch_until_exit(
    cx: &mut gpui::TestAppContext,
) {
    let (_dir, view, cx) = test_desktop(cx);
    let state = cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            let update = Update::ready(
                "2.0.0".into(),
                Installation::AfterExit(Box::new(|| panic!("early relaunch"))),
            );
            let current = update.status.clone();
            app.state.lock().unwrap().update = Some(update);
            assert!(!app.prepare_install(&Status::Ready("1.0.0".into())));
            app.request_exit(Exit::Install(current), window, cx);
            app.state.clone()
        })
    });
    cx.run_until_parked();
    assert!(state.lock().unwrap().install_after_exit.is_some());
}

#[cfg(test)]
#[gpui::test]
fn install_never_discards_unsaved_settings(cx: &mut gpui::TestAppContext) {
    let (dir, view, cx) = test_desktop(cx);
    let path = dir.path().join("config.json");
    fs::write(&path, "external").unwrap();
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            let update = Update::ready(
                "2.0.0".into(),
                Installation::BeforeQuit(Box::new(|| panic!("unexpected install"))),
            );
            let expected = update.status.clone();
            app.state.lock().unwrap().update = Some(update);
            app.request_exit(Exit::Install(expected), window, cx);
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.config.conflicted());
        assert!(app.config.has_pending_changes());
        let state = app.state.lock().unwrap();
        assert!(state.install_after_exit.is_none());
        assert!(!state.close_requested);
        assert!(matches!(
            state.update.as_ref().unwrap().status,
            Status::Ready(_)
        ));
    });
    assert_eq!(fs::read_to_string(path).unwrap(), "external");
}

#[cfg(test)]
#[gpui::test]
fn dismiss_hides_only_the_current_notification(cx: &mut gpui::TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(gpui::size(px(700.), px(480.)));
    for status in [
        Status::Downloading("2.0.0".into()),
        Status::Ready("2.0.0".into()),
        Status::Ready("2.1.0".into()),
        Status::Manual("2.1.0".into(), "https://example.com/a".into()),
        Status::Manual("2.1.0".into(), "https://example.com/b".into()),
        Status::Failed,
    ] {
        cx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.snap.update = Some(status.clone());
                cx.notify();
            });
            window.draw(cx).clear(cx);
        });
        let dismiss = cx.debug_bounds("dismiss-update").unwrap();
        cx.simulate_click(dismiss.center(), Default::default());
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            assert!(view.read(cx).snap.update.as_ref() == Some(&status));
        });
        assert!(cx.debug_bounds("dismiss-update").is_none());
    }
}
