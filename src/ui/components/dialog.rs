use super::*;
use gpui::{Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, PromptResponse};

pub(crate) fn install_prompts(cx: &mut App) {
    cx.set_prompt_builder(|_, title, detail, actions, handle, window, cx| {
        let dialog = cx.new(|cx| Dialog {
            actions: actions
                .iter()
                .map(|action| DialogAction {
                    label: action.label().to_string(),
                    focus: cx.focus_handle(),
                })
                .collect(),
            title: title.to_owned(),
            detail: detail.unwrap_or_default().to_owned(),
            cancel: actions.iter().position(|a| a.is_cancel()),
            closing: false,
        });
        handle.with_view(dialog, window, cx)
    });
}

struct DialogAction {
    label: String,
    focus: FocusHandle,
}

struct Dialog {
    actions: Vec<DialogAction>,
    title: String,
    detail: String,
    cancel: Option<usize>,
    closing: bool,
}

impl EventEmitter<PromptResponse> for Dialog {}

impl Focusable for Dialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        // PromptHandle restores the previous focus when the response arrives.
        self.actions[self.cancel.unwrap_or(0)].focus.clone()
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

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let focused = self.actions.iter().position(|a| a.focus.is_focused(window));
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss(cx),
            "tab" | "left" | "right" => {
                window.prevent_default();
                let count = self.actions.len();
                let forward = !event.keystroke.modifiers.shift && event.keystroke.key != "left";
                // Actions are rendered in reverse order, with Cancel first.
                let next = match focused {
                    None => self.cancel.unwrap_or(0),
                    Some(i) if forward => (i + count - 1) % count,
                    Some(i) => (i + 1) % count,
                };
                window.focus(&self.actions[next].focus, cx);
            }
            "enter" | "space" => {
                if let Some(i) = focused {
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
        for (i, action) in self.actions.iter().enumerate().rev() {
            // The final choice before Cancel is the destructive action.
            let destructive = self.cancel == Some(i + 1);
            let id = format!("confirm-{i}");
            let hover = motion::Hover::new(&id, motion::BUTTON, window, cx);
            let color = if !destructive {
                theme::PRIMARY
            } else {
                theme::FOREGROUND
            };
            let bg = if !destructive {
                rgb(theme::PRIMARY).opacity(0.08 * hover.amount)
            } else {
                motion::mix(theme::ERROR, theme::DESTRUCTIVE, hover.amount)
            };
            let button = div()
                .id(SharedString::from(id.clone()))
                .debug_selector(move || format!("dialog-{i}"))
                .actionable(action.label.clone())
                .track_focus(&action.focus)
                .rounded(px(theme::RADIUS))
                .px(px(if destructive { 16. } else { 10. }))
                .min_w(px(64.))
                .text_center()
                .h(px(36.))
                .line_height(px(34.))
                .text_size(px(theme::BODY_SIZE))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(color))
                .bg(bg)
                .border_1()
                .border_color(gpui::transparent_black())
                .focus(|style| style.border_color(rgb(theme::FOREGROUND)))
                .child(action.label.to_uppercase())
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
            .capture_key_down(cx.listener(Self::key))
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                window.prevent_default()
            })
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0).opacity(0.5))
            .child(
                div()
                    .id("confirmation")
                    .role(gpui::Role::AlertDialog)
                    .aria_label(self.title.clone())
                    .aria_description(self.detail.clone())
                    .a11y_synthetic_children(|tree| tree.parent_node().set_modal())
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
