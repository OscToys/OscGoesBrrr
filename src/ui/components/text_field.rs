use super::*;

use gpui::KeyDownEvent;
use gpui_component::input::{Input, InputEvent, InputState};
use std::collections::HashMap;

pub struct TextFields<R> {
    inputs: HashMap<String, Entity<InputState>>,
    focused: Option<(String, Option<R>)>,
}

impl<R> Default for TextFields<R> {
    fn default() -> Self {
        Self {
            inputs: HashMap::new(),
            focused: None,
        }
    }
}

impl<R> TextFields<R> {
    #[cfg(feature = "preview")]
    pub fn state(&self, id: &str) -> Option<&Entity<InputState>> {
        self.inputs.get(id)
    }

    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.inputs.retain(|key, _| keep(key));
        if self.focused.as_ref().is_some_and(|(key, _)| !keep(key)) {
            self.focused = None;
        }
    }

    pub fn is_current(&self, id: &str, input: &Entity<InputState>) -> bool {
        self.inputs.get(id) == Some(input)
    }

    pub fn has_focus(&self) -> bool {
        self.focused.is_some()
    }

    pub fn focused(&self) -> Option<(&str, Option<&R>)> {
        self.focused
            .as_ref()
            .map(|(key, role)| (key.as_str(), role.as_ref()))
    }

    pub fn is_focused(&self, key: &str) -> bool {
        self.focused.as_ref().is_some_and(|(id, _)| id == key)
    }

    pub fn discard(&mut self, id: &str) {
        self.inputs.remove(id);
        if self.is_focused(id) {
            self.focused = None;
        }
    }

    pub fn take_focused(&mut self, cx: &App) -> Option<(R, String, String)> {
        let (key, commit) = self.focused.take()?;
        let input = self.inputs.remove(&key)?;
        Some((commit?, key, input.read(cx).value().to_string()))
    }

    // A commit role identifies a draft. Live fields emit each change immediately.
    // Keep a draft while the field has focus. Discarded drafts can still
    // emit blur events, so only accept events from the current input.
    pub fn edit(
        &mut self,
        key: &str,
        state: &Entity<InputState>,
        event: &InputEvent,
        commit: Option<R>,
        cx: &App,
    ) -> Option<String> {
        if !self.is_current(key, state) {
            return None;
        }
        match event {
            InputEvent::Focus => self.focused = Some((key.to_owned(), commit)),
            InputEvent::Change if commit.is_none() => {
                return Some(state.read(cx).value().to_string());
            }
            InputEvent::PressEnter { .. } if commit.is_none() => {}
            InputEvent::Blur | InputEvent::PressEnter { .. } => {
                if self.is_focused(key) {
                    self.focused = None;
                }
                if commit.is_some() {
                    self.inputs.remove(key);
                    return Some(state.read(cx).value().to_string());
                }
            }
            _ => (),
        }
        None
    }

    pub fn input<T: 'static>(
        &mut self,
        id: &str,
        initial: String,
        placeholder: &str,
        window: &mut Window,
        cx: &mut gpui::Context<T>,
        on_event: impl Fn(&mut T, &Entity<InputState>, &InputEvent, &mut Window, &mut gpui::Context<T>)
        + 'static,
    ) -> Entity<InputState> {
        let input = self
            .inputs
            .entry(id.to_owned())
            .or_insert_with(|| {
                let state = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(placeholder.to_owned())
                        .default_value(initial)
                });
                cx.subscribe_in(&state, window, on_event).detach();
                state
            })
            .clone();
        if input.read(cx).presentation().placeholder().as_ref() != placeholder {
            input.update(cx, |state, cx| {
                state.set_placeholder(placeholder.to_owned(), window, cx)
            });
        }
        input
    }
}

/// Paint the focus stroke independently so it never moves the editor or caret.
pub struct FieldOutline {
    stroke: Div,
    focus: f32,
}

impl FieldOutline {
    pub fn fixed(border: u32) -> Self {
        Self {
            stroke: div()
                .absolute()
                .inset_0()
                .rounded(px(theme::RADIUS))
                .border_1()
                .border_color(rgb(border)),
            focus: 0.,
        }
    }

    pub fn new(id: &str, focused: bool, window: &mut Window, cx: &mut App) -> Self {
        let focus = motion::progress(id, "focus", focused, motion::LABEL, window, cx);
        let hover = motion::Hover::new(id, motion::FAST, window, cx);
        let stroke = motion::mix(theme::DISABLED_BORDER, theme::FOREGROUND, hover.amount)
            .blend(rgb(theme::PRIMARY).opacity(focus));
        let frame = div()
            .id(SharedString::from(format!("outline-{id}")))
            .size_full()
            .rounded(px(theme::RADIUS))
            .border(px(1. + focus))
            .border_color(stroke);
        Self {
            stroke: div().absolute().inset_0().child(hover.bind(frame)),
            focus,
        }
    }

    pub fn stroke(self) -> Div {
        self.stroke
    }

    pub fn field(self, label: String, surface: u32) -> Div {
        stack()
            .relative()
            .px(px(14.))
            .child(self.stroke)
            .when(!label.is_empty(), |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(-8.))
                        .left(px(10.))
                        .px(px(4.))
                        .max_w_full()
                        .truncate()
                        .bg(rgb(surface))
                        .text_size(px(theme::CAPTION_SIZE))
                        .line_height(px(16.))
                        .when(self.focus > 0., |d| {
                            d.text_color(motion::mix(theme::FOREGROUND, theme::PRIMARY, self.focus))
                        })
                        .child(label),
                )
            })
    }
}

pub fn text_field(
    input: &Entity<InputState>,
    label: &str,
    search: bool,
    cancel: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let state = input.clone();
    div()
        .w_full()
        .min_w_0()
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                if search {
                    state.update(cx, |input, cx| input.clean(window, cx));
                    cx.stop_propagation();
                } else {
                    cancel(window, cx);
                    window.blur(cx);
                }
            } else if event.keystroke.key == "s"
                && (event.keystroke.modifiers.control || event.keystroke.modifiers.platform)
            {
                window.blur(cx);
            }
        })
        .child(
            Input::new(input)
                .appearance(false)
                .p_0()
                .h(px(if search { 21. } else { 24. }))
                .text_size(px(if search { 14. } else { 16. }))
                .aria_label(label.to_owned())
                .when(search, |d| d.cleanable(true)),
        )
}

#[cfg(test)]
#[gpui::test]
fn changing_placeholder_keeps_the_current_draft(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_kit::init);
    cx.add_empty_window().update(|window, cx| {
        let mut fields = TextFields::<()>::default();
        let owner = cx.new(|_| ());
        let mut render = |placeholder: &str, initial: &str| {
            owner.update(cx, |_, cx| {
                fields.input(
                    "search",
                    initial.into(),
                    placeholder,
                    window,
                    cx,
                    |_, _, _, _, _| {},
                )
            })
        };
        let first = render("Search", "live draft");
        let translated = render("検索", "");
        assert_eq!(first, translated);
        assert_eq!(translated.read(cx).value().as_ref(), "live draft");
        assert_eq!(
            translated.read(cx).presentation().placeholder().as_ref(),
            "検索"
        );
    });
}

#[cfg(test)]
#[gpui::test]
fn discarded_draft_cannot_commit_over_replacement(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_kit::init);
    cx.add_empty_window().update(|window, cx| {
        let mut fields = TextFields::<()>::default();
        let old = cx.new(|cx| InputState::new(window, cx).default_value("old"));
        let current = cx.new(|cx| InputState::new(window, cx).default_value("current"));
        fields.inputs.insert("name".into(), old.clone());
        fields.edit("name", &old, &InputEvent::Focus, Some(()), cx);
        fields.discard("name");
        assert!(!fields.has_focus());
        fields.inputs.insert("name".into(), current.clone());
        fields.edit("name", &current, &InputEvent::Focus, Some(()), cx);
        assert_eq!(
            fields.edit("name", &old, &InputEvent::Blur, Some(()), cx),
            None
        );
        assert_eq!(
            fields.take_focused(cx),
            Some(((), "name".into(), "current".into())),
        );
        assert_eq!(fields.take_focused(cx), None);
    });
}
