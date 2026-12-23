use super::*;
use gpui::{Anchor, Bounds, Focusable, MouseButton, Pixels, ScrollHandle, anchored, deferred};
use gpui_component::input::InputState;
use gpui_component::scroll::ScrollableElement;
use std::collections::HashSet;

#[derive(Default)]
struct Suggestions {
    bounds: Bounds<Pixels>,
    query: String,
    highlighted: Option<(String, usize)>,
    scroll: ScrollHandle,
}

impl Suggestions {
    fn reconcile(&mut self, query: String, choices: &[String]) -> Option<usize> {
        if self.query == query {
            let (value, index) = self.highlighted.as_mut()?;
            if let Some(position) = choices.iter().position(|option| option == value) {
                if position != *index {
                    *index = position;
                    self.scroll.scroll_to_item(position);
                }
                return Some(position);
            }
        }
        self.query = query;
        self.highlighted = None;
        self.scroll.set_offset(Default::default());
        None
    }
}

/// Keep focus in the editable field. The list floats above its accordion
/// and never takes up space in the page or changes the scroll range.
pub fn autocomplete(
    field: Div,
    input: Entity<InputState>,
    options: &[String],
    select: impl Fn(String, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let state = window.use_keyed_state(("suggestions", input.entity_id()), cx, |_, _| {
        Suggestions::default()
    });
    let measure = state.clone();
    let wrapper = div()
        .relative()
        .w_full()
        .child(field)
        .on_children_prepainted(move |children, _, cx| {
            if let Some(&bounds) = children.first() {
                measure.update(cx, |menu, cx| {
                    if menu.bounds != bounds {
                        menu.bounds = bounds;
                        cx.notify();
                    }
                });
            }
        });
    if !input.focus_handle(cx).is_focused(window) {
        return wrapper;
    }
    let query = input.read(cx).value().to_lowercase();
    let mut seen = HashSet::new();
    let choices: Vec<_> = options
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && seen.insert(*s) && s.to_lowercase().contains(&query))
        .map(str::to_owned)
        .collect();
    let (bounds, scroll, selected) = state.update(cx, |menu, _| {
        // Zone IDs can change underneath an open popup. Keep the same
        // value selected across reorderings and clear it if it disappeared.
        let selected = menu.reconcile(query, &choices);
        (menu.bounds, menu.scroll.clone(), selected)
    });
    let viewport = window.viewport_size();
    if choices.is_empty()
        || bounds.bottom() <= px(theme::TITLE_BAR_HEIGHT)
        || bounds.top() >= viewport.height
    {
        return wrapper;
    }
    let space = (viewport.height - bounds.bottom()).max(bounds.top() - px(theme::TITLE_BAR_HEIGHT));
    let padding = px(8.);
    let max_height = ((viewport.height * 0.4).min(space) - padding * 2.).max(px(0.));
    let mut list = div()
        .id("suggestion-list")
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .w_full()
        .max_h(max_height)
        .text_size(px(16.))
        .line_height(px(24.))
        .text_color(rgb(theme::FOREGROUND));
    for (i, value) in choices.iter().enumerate() {
        let value = value.clone();
        let select = select.clone();
        list = list.child(
            div()
                .id(("suggestion", i))
                .debug_selector(move || format!("suggestion-{i}"))
                .cursor_pointer()
                .w_full()
                .px(px(16.))
                .py(px(6.))
                .whitespace_normal()
                .when(selected == Some(i), |d| d.bg(rgb(theme::MENU_SELECTED)))
                .hover(|d| d.bg(rgb(theme::MENU_HOVER)))
                .child(value.clone())
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    select(value.clone(), window, cx);
                }),
        );
    }
    // The popup floats over arbitrary content. Keep its corner padding
    // outside the scroller so even a highlighted row stays inside the curve.
    let popup = div()
        .debug_selector(|| "suggestion-list".to_string())
        .occlude()
        .w(bounds.size.width)
        .py(padding)
        .bg(rgb(theme::SURFACE))
        .rounded(px(theme::RADIUS))
        .shadow_md()
        .child(list.vertical_scrollbar(&scroll));
    wrapper
        .capture_key_down(move |event, window, cx| {
            let count = choices.len();
            match event.keystroke.key.as_str() {
                "up" | "down" => {
                    let down = event.keystroke.key == "down";
                    state.update(cx, |menu, cx| {
                        let current = menu.highlighted.as_ref().map(|(_, i)| *i);
                        let index = match (current, down) {
                            (None, true) => 0,
                            (None, false) => count - 1,
                            (Some(i), true) => (i + 1) % count,
                            (Some(i), false) => (i + count - 1) % count,
                        };
                        menu.highlighted = Some((choices[index].clone(), index));
                        menu.scroll.scroll_to_item(index);
                        cx.notify();
                    });
                }
                "enter" => {
                    let Some((value, _)) = state.read(cx).highlighted.clone() else {
                        return;
                    };
                    select(value, window, cx);
                }
                _ => return,
            }
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(deferred(
            anchored().attach(bounds, Anchor::BottomLeft).child(popup),
        ))
}

#[test]
fn refreshed_list_cannot_commit_a_vanished_choice() {
    let mut menu = Suggestions {
        highlighted: Some(("Old".into(), 0)),
        ..Default::default()
    };
    assert_eq!(menu.reconcile(String::new(), &["New".into()]), None);
    assert!(menu.highlighted.is_none());
}
