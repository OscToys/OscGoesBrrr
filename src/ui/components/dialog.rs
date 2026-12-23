use super::*;
use gpui::{Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, PromptResponse};

pub(crate) fn install_prompts(cx: &mut App) {
    cx.set_prompt_builder(|_, title, detail, actions, handle, window, cx| {
        let dialog = cx.new(|cx| Dialog {
            focus: cx.focus_handle(),
            title: title.to_owned(),
            detail: detail.unwrap_or_default().to_owned(),
            labels: actions.iter().map(|a| a.label().to_uppercase()).collect(),
            cancel: actions.iter().position(|a| a.is_cancel()),
            selected: None,
            closing: false,
        });
        handle.with_view(dialog, window, cx)
    });
}

struct Dialog {
    focus: FocusHandle,
    title: String,
    detail: String,
    labels: Vec<String>,
    cancel: Option<usize>,
    selected: Option<usize>,
    closing: bool,
}

impl EventEmitter<PromptResponse> for Dialog {}

impl Focusable for Dialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Dialog {
    fn answer(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        if cx.reduce_motion() {
            cx.emit(PromptResponse(i));
            return;
        }
        cx.notify();
        // Complete the prompt even if the window stops drawing during the fade.
        let delay = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(motion::EXIT));
        cx.spawn(async move |dialog, cx| {
            delay.await;
            let _ = dialog.update(cx, |_, cx| cx.emit(PromptResponse(i)));
        })
        .detach();
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        if let Some(i) = self.cancel {
            self.answer(i, cx);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss(cx),
            "tab" | "left" | "right" if !self.labels.is_empty() => {
                let count = self.labels.len();
                let forward = !event.keystroke.modifiers.shift && event.keystroke.key != "left";
                self.selected = Some(match self.selected {
                    None if forward => count - 1,
                    None => 0,
                    Some(i) if forward => (i + count - 1) % count,
                    Some(i) => (i + 1) % count,
                });
                cx.notify();
            }
            "enter" | "space" => {
                if let Some(i) = self.selected {
                    self.answer(i, cx);
                }
            }
            _ => {}
        }
    }
}

impl Render for Dialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let opacity = motion::fade("confirm", !self.closing, window, cx);
        let mut actions = box_row().justify_end().p(px(8.));
        for (i, label) in self.labels.iter().enumerate().rev() {
            let cancel = self.cancel == Some(i);
            let id = format!("confirm-{i}");
            let hover = motion::Hover::new(&id, motion::BUTTON, window, cx);
            let color = if cancel {
                theme::PRIMARY
            } else {
                theme::FOREGROUND
            };
            let bg = if cancel {
                rgb(theme::PRIMARY).opacity(0.08 * hover.amount)
            } else {
                motion::mix(theme::ERROR, theme::DESTRUCTIVE, hover.amount)
            };
            let button = div()
                .id(i)
                .debug_selector(move || format!("dialog-{i}"))
                .cursor_pointer()
                .rounded(px(theme::RADIUS))
                .px(px(if cancel { 10. } else { 16. }))
                .min_w(px(64.))
                .text_center()
                .h(px(36.))
                .line_height(px(34.))
                .text_size(px(theme::BODY_SIZE))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(color))
                .bg(bg)
                .border_1()
                .border_color(rgb(theme::FOREGROUND).opacity(if self.selected == Some(i) {
                    1.
                } else {
                    0.
                }))
                .child(label.clone())
                .on_click(cx.listener(move |dialog, _, _, cx| {
                    cx.stop_propagation();
                    dialog.answer(i, cx);
                }));
            actions = actions.child(motion::ripple(
                &id,
                hover.bind(button),
                color,
                Some(theme::DIALOG),
                window,
                cx,
            ));
        }
        div()
            .size_full()
            .opacity(opacity)
            .occlude()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0).opacity(0.5))
            .child(
                div()
                    .id("confirmation")
                    .occlude()
                    .on_mouse_down_out(cx.listener(|dialog, _, _, cx| {
                        cx.stop_propagation();
                        dialog.dismiss(cx);
                    }))
                    .w(px(576.))
                    .max_w_full()
                    .bg(rgb(theme::DIALOG))
                    .rounded(px(theme::RADIUS))
                    .shadow_xl()
                    .text_color(rgb(theme::FOREGROUND))
                    .child(
                        div()
                            .px_6()
                            .py_4()
                            .text_size(px(theme::TITLE_SIZE))
                            .child(self.title.clone()),
                    )
                    .child(
                        div()
                            .px_6()
                            .pb_5()
                            .text_size(px(16.))
                            .line_height(px(24.))
                            .whitespace_normal()
                            .text_color(rgb(theme::DIALOG_DETAIL))
                            .child(self.detail.clone()),
                    )
                    .child(actions),
            )
    }
}
