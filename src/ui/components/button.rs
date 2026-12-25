use super::*;
use gpui::Context;

use gpui_component::{
    Sizable,
    button::{Button, ButtonCustomVariant, ButtonVariants},
};

/// GPUI dispatches Enter and Space to the same click handler as the mouse.
/// Keep keyboard focus visible without changing a control's measurements.
pub trait Actionable {
    fn actionable(self, label: String) -> Self;
}

impl Actionable for Stateful<Div> {
    fn actionable(self, label: String) -> Self {
        self.tab_index(0)
            .role(gpui::Role::Button)
            .aria_label(label)
            .cursor_pointer()
            .focus_visible(|style| {
                style.shadow(vec![gpui::BoxShadow {
                    color: rgb(theme::PRIMARY).into(),
                    offset: Default::default(),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                    inset: true,
                }])
            })
    }
}

pub fn button(id: String, label: String, selected: bool) -> Button {
    Button::new(SharedString::from(id))
        .label(label)
        .small()
        .when(selected, |b| b.primary())
}

pub fn choice_group<T: 'static>(
    id: &str,
    label: String,
    choices: &[(&'static str, String, bool)],
    window: &mut Window,
    cx: &mut Context<T>,
    select: impl Fn(&mut T, &'static str, &mut Context<T>) + 'static,
) -> Stateful<Div> {
    let select = std::rc::Rc::new(select);
    let mut group = box_row()
        .id(SharedString::from(format!("choices-{id}")))
        .role(gpui::Role::Group)
        .aria_label(label)
        .gap_0();
    for (i, (key, label, selected)) in choices.iter().enumerate() {
        let key = *key;
        let choice = option(
            format!("{id}-{key}"),
            label.clone(),
            *selected,
            i == 0,
            i + 1 == choices.len(),
            window,
            cx,
        );
        if choices.len() == 1 {
            group = group.child(choice);
        } else {
            let select = select.clone();
            group = group
                .child(choice.on_click(cx.listener(move |app, _, _, cx| select(app, key, cx))));
        }
    }
    group
}

fn option(
    id: String,
    label: String,
    selected: bool,
    first: bool,
    last: bool,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let strength = motion::progress(&id, "selected", selected, motion::BUTTON, window, cx);
    let background = motion::mix(theme::NESTED, theme::BUTTON_SELECTED, strength);
    let button = box_row()
        .id(SharedString::from(id.clone()))
        .px(px(8.))
        .h(px(theme::BUTTON_HEIGHT))
        .border_1()
        .when(!first, |d| d.border_l_0())
        .when(first, |d| d.rounded_l(px(theme::RADIUS)))
        .when(last, |d| d.rounded_r(px(theme::RADIUS)))
        .border_color(rgb(theme::BUTTON_BORDER))
        .text_color(motion::mix(theme::FOREGROUND, theme::PRIMARY, strength))
        .child(label.to_uppercase());
    if first && last {
        button.bg(background).cursor_default()
    } else {
        let color = if selected {
            theme::PRIMARY
        } else {
            theme::FOREGROUND
        };
        let hover = motion::Hover::new(&id, motion::FAST, window, cx);
        let bg = background.blend(rgb(color).opacity(0.08 * hover.amount));
        let button = button
            .actionable(label)
            .aria_toggled(selected.into())
            .bg(bg);
        motion::ripple(
            &id,
            hover.bind(button),
            color,
            Some(theme::NESTED),
            window,
            cx,
        )
    }
}

// DropdownMenu needs the library's Button as its focusable trigger. Let
// the surrounding row or outline supply its own colors and press feedback.
pub fn menu_trigger(path: &str, generation: u64, label: String, cx: &App) -> Button {
    // GPUI caches an open popup by its trigger ID. A replacement document
    // must start with fresh popup state even if it has the same row paths.
    let marker = path.to_owned();
    Button::new(SharedString::from(format!("menu-{generation}-{path}")))
        .accessibility_label(label)
        .debug_selector(move || format!("menu-{marker}"))
        .custom(ButtonCustomVariant::new(cx))
        .cursor_pointer()
}

pub fn outlined(
    id: &str,
    label: String,
    backdrop: u32,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    outlined_frame(id, backdrop, window, cx)
        .actionable(label)
        .px(px(9.))
}

pub fn outlined_frame(id: &str, backdrop: u32, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let hover = motion::Hover::new(id, motion::BUTTON, window, cx);
    let button = box_row()
        .id(SharedString::from(id.to_owned()))
        .h(px(theme::BUTTON_HEIGHT))
        .border_1()
        .rounded(px(theme::RADIUS))
        .border_color(motion::mix(theme::OUTLINE, theme::PRIMARY, hover.amount))
        .bg(rgb(theme::PRIMARY).opacity(0.08 * hover.amount))
        .text_color(rgb(theme::PRIMARY));
    motion::ripple(
        id,
        hover.bind(button),
        theme::PRIMARY,
        Some(backdrop),
        window,
        cx,
    )
}

pub fn delete_button(id: &str, label: String, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let hover = motion::Hover::new(id, motion::FAST, window, cx);
    let control = box_row()
        .id(SharedString::from(id.to_owned()))
        .actionable(label)
        .size(px(30.))
        .justify_center()
        .rounded_full()
        .bg(rgb(theme::DELETE_HOVER).opacity(hover.amount));
    motion::ripple(id, hover.bind(control), theme::ERROR, None, window, cx)
}

#[cfg(test)]
#[gpui::test]
fn tab_order_and_keyboard_activation(cx: &mut gpui::TestAppContext) {
    #[derive(Default)]
    struct Controls {
        toggled: bool,
        clicks: usize,
    }
    impl Render for Controls {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let toggle = switch(
                "toggle".into(),
                self.toggled,
                "Enabled".into(),
                true,
                window,
                cx,
            )
            .on_click(cx.listener(|view, _, _, cx| {
                view.toggled = !view.toggled;
                cx.notify();
            }));
            let action = outlined("action", "Action".into(), theme::SURFACE, window, cx)
                .child("Action")
                .on_click(cx.listener(|view, _, _, _| view.clicks += 1));
            stack().child(toggle).child(action)
        }
    }

    cx.update(gpui_kit::init);
    let (view, cx) = cx.add_window_view(|_, _| Controls::default());
    cx.update(|window, cx| {
        window.activate_window();
        window.draw(cx).clear(cx);
    });
    for key in ["space", "enter"] {
        cx.update(|window, cx| {
            window.focus_next(cx);
            window.draw(cx).clear(cx);
        });
        cx.simulate_keystrokes(key);
        cx.update(|window, cx| {
            window.dispatch_event(
                gpui::PlatformInput::KeyUp(gpui::KeyUpEvent {
                    keystroke: gpui::Keystroke::parse(key).unwrap(),
                }),
                cx,
            );
        });
    }
    cx.update(|_, cx| {
        assert!(view.read(cx).toggled);
        assert_eq!(view.read(cx).clicks, 1);
    });
}
