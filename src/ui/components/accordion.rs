use super::*;

use gpui::{ClickEvent, Pixels, Transformation, radians, svg};
#[cfg(test)]
use gpui::{Context, TestAppContext};
use motion::progress;
use std::rc::Rc;

// Material UI's auto-height timing keeps short transitions quick.
fn duration(height: Pixels) -> u64 {
    let units = f32::from(height) / 36.;
    ((4. + 15. * units.powf(0.25) + units / 5.) * 10.)
        .round()
        .min(3000.) as u64
}

type Toggle = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub struct Panel {
    key: String,
    open: bool,
    header: f32,
    reveal: f32,
    height: Entity<Pixels>,
    measured: Pixels,
    nested: bool,
    toggle: Toggle,
}

impl Panel {
    pub fn new(
        key: &str,
        open: bool,
        nested: bool,
        window: &mut Window,
        cx: &mut App,
        toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        let height = window.use_keyed_state(format!("height-{key}"), cx, |_, _| px(0.));
        let measured = *height.read(cx);
        let header = progress(key, "header", open, motion::FAST, window, cx);
        // Mount new content for one measurement frame before starting the reveal.
        // An already open panel (e.g. returning to Home) starts at full height.
        let reveal = progress(
            key,
            "body",
            open && (measured > px(0.) || header == 1.),
            duration(measured),
            window,
            cx,
        );
        Panel {
            key: key.to_owned(),
            open,
            header,
            reveal,
            height,
            measured,
            nested,
            toggle: Rc::new(toggle),
        }
    }

    pub fn header(
        &self,
        height: f32,
        title: String,
        detail: Option<Div>,
        leading: Option<Div>,
    ) -> Stateful<Div> {
        let nested = self.nested;
        let labels = heading(title, detail, nested);
        let key = &self.key;
        let toggle = self.toggle.clone();
        let label = box_row()
            .id(SharedString::from(format!("label-{key}")))
            .flex_1()
            .min_w_0()
            .self_stretch()
            .py(px(12. + 8. * self.header))
            .actionable()
            .aria_expanded(self.open)
            .children(leading)
            .child(labels)
            .on_click(move |event, window, cx| toggle(event, window, cx));
        accordion(key, height, self.header).child(label)
    }

    // The inner stack keeps its natural height as the outer clip moves. Once
    // open it can freely reflow in response to edits, nested panels and DPI.
    fn body(&self, content: Div) -> Div {
        let key = self.key.clone();
        let height = self.height.clone();
        let measured = self.measured;
        let moving = self.reveal < 1.;
        stack()
            .debug_selector(move || format!("panel-{key}"))
            .when(moving, |d| d.overflow_hidden().h(measured * self.reveal))
            .on_children_prepainted(move |children, window, cx| {
                let actual = children[0].size.height;
                if actual != measured {
                    height.update(cx, |h, _| *h = actual);
                    if moving {
                        window.request_animation_frame();
                    }
                }
            })
            .child(content.flex_none())
    }

    pub fn section(self, header: Stateful<Div>, body: impl FnOnce() -> Div) -> AccordionRow {
        let nested = self.nested;
        let content = stack()
            .bg(rgb(if nested {
                theme::NESTED
            } else {
                theme::SURFACE
            }))
            .overflow_hidden()
            .child(header.child(self.arrow()))
            .when(self.open || self.reveal > 0., |section| {
                section.child(self.body(body()))
            });
        AccordionRow {
            content,
            expansion: self.header,
        }
    }

    fn arrow(&self) -> Stateful<Div> {
        let toggle = self.toggle.clone();
        let key = self.key.clone();
        let turn = radians(std::f32::consts::PI * self.header);
        box_row()
            .id(SharedString::from(format!("arrow-{key}")))
            .ml(px(-8.))
            .w(px(24.))
            .justify_center()
            .self_stretch()
            .cursor_pointer()
            .child(
                svg()
                    .data(include_bytes!("../../../assets/icons/muiExpandMore.svg"))
                    .size(px(24.))
                    .text_color(rgb(theme::FOREGROUND))
                    .with_transformation(Transformation::rotate(turn)),
            )
            .on_click(move |event, window, cx| toggle(event, window, cx))
    }
}

pub fn heading(title: String, detail: Option<Div>, nested: bool) -> Div {
    let title = if !nested && detail.is_some() {
        titled_text("device-name", title)
            .text_size(px(theme::TITLE_SIZE))
            .line_height(px(24.))
            .mb(px(1.))
            .into_any_element()
    } else {
        div()
            .truncate()
            .text_size(px(if nested {
                theme::BODY_SIZE
            } else {
                theme::TITLE_SIZE
            }))
            .line_height(px(if nested { 18. } else { 25. }))
            .child(title)
            .into_any_element()
    };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(title)
        .children(detail)
}

pub struct AccordionRow {
    content: Div,
    expansion: f32,
}

impl From<Div> for AccordionRow {
    fn from(content: Div) -> Self {
        Self {
            content,
            expansion: 0.,
        }
    }
}

// Separators fade as adjacent panels move apart. Only the outermost
// edges of the group get rounded corners.
pub fn accordion_group(rows: impl IntoIterator<Item = AccordionRow>, nested: bool) -> Div {
    let mut rows = rows.into_iter().peekable();
    let mut group = stack();
    let backdrop = if nested {
        theme::SURFACE
    } else {
        theme::BACKGROUND
    };
    let mut first = true;
    while let Some(AccordionRow { content, expansion }) = rows.next() {
        let last = rows.peek().is_none();
        let mut row = content.my(px(16. * expansion));
        if first {
            row = row.mt_0().rounded_t(px(theme::RADIUS));
        }
        if let Some(next) = rows.peek() {
            let color = if nested {
                theme::NESTED_BORDER
            } else {
                theme::PANEL_BORDER
            };
            let opacity = 1. - expansion.max(next.expansion);
            if opacity > 0. {
                row = row.relative().child(
                    div()
                        .absolute()
                        .bottom_0()
                        .w_full()
                        .h(px(1.))
                        .bg(rgb(color).opacity(opacity)),
                );
            }
        }
        if last {
            row = row.mb_0().rounded_b(px(theme::RADIUS));
        }
        group = group.child(row.when(first || last, |d| d.rounded_clip(backdrop)));
        first = false;
    }
    group
}

pub fn accordion(key: &str, height: f32, expanded: f32) -> Stateful<Div> {
    let selector = format!("accordion-{key}");
    box_row()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .w_full()
        .gap(px(8.))
        .px(px(theme::GUTTER))
        .min_h(px(height + 16. * expanded))
}

#[cfg(test)]
#[gpui::test]
fn accordion_background_does_not_react_to_hover(cx: &mut TestAppContext) {
    struct Row {
        renders: usize,
    }

    impl Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders += 1;
            div()
                .size_full()
                .pt(px(20.))
                .child(accordion("test", 48., 0.))
        }
    }

    let (row, cx) = cx.add_window_view(|_, _| Row { renders: 0 });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let mut move_to = |y| {
        cx.update(|window, cx| window.simulate_mouse_move(gpui::point(px(30.), px(y)), cx));
        cx.update(|_, cx| row.read(cx).renders)
    };
    let initial = move_to(5.);
    assert_eq!(move_to(30.), initial);
    assert_eq!(move_to(40.), initial);
    assert_eq!(move_to(5.), initial);
}
