use super::*;
use gpui::Focusable;

#[derive(Default)]
pub(in crate::ui) struct LogState {
    pub paused: bool,
    pub text: Option<Entity<TextareaState>>,
    pub dirty: bool,
}

impl Desktop {
    pub(in crate::ui) fn render_logs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        // Keep the same text input across refreshes. A press can reach the
        // previous frame after a log update but before the next paint.
        let initial = self.logs.text.is_none();
        let log = self
            .logs
            .text
            .get_or_insert_with(|| {
                cx.new(|cx| TextareaState::new(window, cx).default_value(self.snap.logs.clone()))
            })
            .clone();
        if initial {
            // Keyboard and context-menu selections can start without a mouse press.
            cx.observe(&log, |app, log, cx| {
                if !app.logs.paused && !log.read(cx).selected_range().is_empty() {
                    app.logs.paused = true;
                    cx.notify();
                }
            })
            .detach();
        }
        if initial || (self.logs.dirty && !self.logs.paused) {
            self.logs.dirty = false;
            log.update(cx, |text, cx| {
                if !initial {
                    text.set_value(self.snap.logs.clone(), window, cx);
                }
                // Two borders, 16px left inset and 10px right padding.
                // The editor subtracts its own scrollbar clearance.
                let width = window.viewport_size().width
                    - px(theme::SIDEBAR_WIDTH + 2. * theme::GUTTER + 28.);
                text.prewrap(gpui::font("Cascadia Mono"), px(14.), width, cx);
                text.set_scroll_y_f64(-f64::from(i32::MAX), cx);
            });
            // Wrapping can increase the content height after first layout.
            let weak = log.downgrade();
            let view = cx.weak_entity();
            window.on_next_frame(move |_, cx| {
                if view.upgrade().is_some_and(|app| !app.read(cx).logs.paused) {
                    let _ = weak.update(cx, |text, cx| {
                        text.set_scroll_y_f64(-text.content_height_f64(), cx);
                    });
                }
            });
        }
        let view = cx.weak_entity();
        let wheel = Wheel::Textarea(log.clone()).layer("logs-wheel", window, cx, move |cx| {
            let _ = view.update(cx, |app, cx| {
                if !app.logs.paused {
                    app.logs.paused = true;
                    cx.notify();
                }
            });
        });
        let paused = self.logs.paused;
        let action = self.t(if paused { "resumeLogs" } else { "pauseLogs" });
        let toolbar = box_row()
            .justify_between()
            .child(
                box_row()
                    .pl(px(2.))
                    .child(div().size(px(8.)).rounded_full().bg(rgb(if paused {
                        0xffb74d
                    } else {
                        0x66bb6a
                    })))
                    .child(self.t(if paused { "logsPaused" } else { "logsLive" })),
            )
            .child(
                outlined("pause", action.clone(), theme::BACKGROUND, window, cx)
                    .pl(px(6.))
                    .child(icon(if paused { "play" } else { "pause" }, 18.))
                    .child(action)
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.logs.paused = !app.logs.paused;
                        if !app.logs.paused {
                            app.refresh_snapshot();
                            app.logs.dirty = true;
                        }
                        cx.notify();
                    })),
            );
        stack().gap(px(12.)).child(toolbar).child(
            div()
                .id("log-surface")
                .track_focus(&log.focus_handle(cx))
                .focus_visible(|d| d.border_color(rgb(theme::PRIMARY)))
                .relative()
                .h((window.viewport_size().height
                    - px(theme::TITLE_BAR_HEIGHT
                        + 2. * theme::GUTTER
                        + theme::BUTTON_HEIGHT
                        + 12.))
                .max(px(150.)))
                .bg(rgb(theme::TABLE))
                .border_1()
                .border_color(rgb(theme::TABLE_BORDER))
                .rounded(px(8.))
                .pl(px(6.))
                .pt(px(6.))
                .pb(px(2.))
                .capture_any_mouse_down(cx.listener({
                    let log = log.clone();
                    move |app, event: &gpui::MouseDownEvent, window, cx| {
                        if event.button == MouseButton::Left {
                            app.logs.paused = true;
                            log.update(cx, |text, cx| text.focus(window, cx));
                            cx.notify();
                        }
                    }
                }))
                .child(wheel)
                .child(
                    Textarea::new(&log)
                        .aria_label(self.t("logs"))
                        .readonly(true)
                        .appearance(false)
                        .font_family("Cascadia Mono")
                        .text_size(px(14.))
                        .line_height(px(21.7))
                        .text_color(rgb(theme::PARAMETER))
                        .size_full(),
                ),
        )
    }
}

#[cfg(test)]
mod tests;
