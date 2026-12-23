use super::*;
use crate::update::Status;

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
                body.child(
                    self.button("install".into(), self.t("install"), true, cx, |app, cx| {
                        if app.save_before_close(cx)
                            && matches!(app.snap.update, Some(Status::Ready(_)))
                        {
                            app.state.lock().unwrap().install = true;
                            cx.quit();
                        }
                    }),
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
                .actionable()
                .aria_label(self.t("dismiss"))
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
