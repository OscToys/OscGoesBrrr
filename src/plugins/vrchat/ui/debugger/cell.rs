use super::*;
use gpui::{Pixels, relative};

pub(super) const MONO: &str = "Cascadia Mono";
pub(super) const FONT_SIZE: f32 = 13.;
pub(super) const LINE_HEIGHT: f32 = 19.5;
const PAD_X: f32 = 12.;
pub(super) const PAD_Y: f32 = 7.;
const CELL_GAP: f32 = 12.;

fn parameter_text(value: &V) -> String {
    match value {
        V::String(s) => s.clone(),
        V::Number(n) if n.is_f64() => n.as_f64().unwrap().to_string(),
        _ => value.to_string(),
    }
}

#[test]
fn display_parameter_values() {
    assert_eq!(parameter_text(&json!("Hello")), "Hello");
    assert_eq!(parameter_text(&json!(1.0)), "1");
    assert_eq!(parameter_text(&json!(true)), "true");
}

pub(super) struct ParameterCell {
    metrics: CellMetrics,
    name: String,
    value: String,
    color: u32,
    split: Split,
}

#[derive(Clone, Copy)]
enum Split {
    SideBySide(Pixels),
    Stacked(Pixels),
}

#[derive(Clone, Copy)]
pub(super) struct CellMetrics {
    inner: Pixels,
    advance: Pixels,
}

impl CellMetrics {
    pub(super) fn new(width: Pixels, advance: Pixels) -> Self {
        Self {
            inner: (width - px(2. * PAD_X)).floor().max(px(1.)),
            advance,
        }
    }

    // Most offscreen cells need only a character count. Measure the
    // displayed text when a conservative estimate would wrap.
    fn fits_one_line(&self, (name, value): &(String, V)) -> bool {
        let chars = match value {
            V::Bool(_) => 5,
            V::Number(n) if n.is_i64() || n.is_u64() => 20,
            V::Number(_) => parameter_text(value).len(),
            V::String(s) if s.is_ascii() && !s.contains(['\n', '\t']) => s.len(),
            _ => return false,
        };
        name.is_ascii()
            && !name.contains(['\n', '\t'])
            && self.advance * (name.len() + chars) as f32 + px(CELL_GAP) <= self.inner
    }

    pub(super) fn lines(&self, param: &(String, V), window: &Window) -> usize {
        if self.fits_one_line(param) {
            1
        } else {
            self.cell(param, window).1
        }
    }

    fn measure(&self, s: &mut String, window: &Window) -> (Pixels, usize) {
        // OSC paths are typically ASCII with no word breaks.
        // Use the mono advance instead of shaping every offscreen row.
        if s.is_ascii() && !s.contains(['\n', '\t']) {
            let width = self.advance * s.len() as f32;
            if width <= self.inner {
                return (width, 1);
            }
            if !s.contains(' ') && self.advance > px(0.) {
                let count = (f32::from(self.inner) / f32::from(self.advance))
                    .floor()
                    .max(1.) as usize;
                *s = s
                    .as_bytes()
                    .chunks(count)
                    .map(|part| std::str::from_utf8(part).unwrap())
                    .collect::<Vec<_>>()
                    .join("\n");
                return (self.inner, s.lines().count());
            }
        }
        let mut width = px(0.);
        let mut lines = 0;
        for line in self.shape(s.clone(), theme::PARAMETER, window) {
            width = width.max(line.width());
            lines += 1 + line.wrap_boundaries().len();
        }
        (width, lines.max(1))
    }

    // Paint with the exact wrap width used to size the virtual row.
    // The final canvas bounds can differ by a fraction of a pixel.
    fn shape(
        &self,
        text: String,
        color: u32,
        window: &Window,
    ) -> impl Iterator<Item = gpui::WrappedLine> + use<> {
        let run = gpui::TextRun {
            len: text.len(),
            font: gpui::font(MONO),
            color: rgb(color).into(),
            ..Default::default()
        };
        window
            .text_system()
            .shape_text(text.into(), px(FONT_SIZE), &[run], Some(self.inner), None)
            .unwrap_or_default()
            .into_iter()
    }

    fn paint_text(
        &self,
        text: String,
        color: u32,
        align: gpui::TextAlign,
        bounds: gpui::Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Pixels {
        let line_height = px(LINE_HEIGHT);
        let mut origin = bounds.origin;
        for line in self.shape(text, color, window) {
            let _ = line.paint(origin, line_height, align, Some(bounds), window, cx);
            origin.y += line.size(line_height).height;
        }
        origin.y
    }

    pub(super) fn cell(
        &self,
        (name, value): &(String, V),
        window: &Window,
    ) -> (ParameterCell, usize) {
        let mut name = name.clone();
        let mut display = parameter_text(value);
        let (a, name_lines) = self.measure(&mut name, window);
        let (b, value_lines) = self.measure(&mut display, window);
        let stacked = name_lines + value_lines > 2 || a + b + px(CELL_GAP) > self.inner;
        let color = match value.as_bool() {
            Some(true) => theme::VALUE_TRUE,
            Some(false) => theme::VALUE_FALSE,
            _ => theme::VALUE,
        };
        let lines = if stacked { name_lines + value_lines } else { 1 };
        let cell = ParameterCell {
            metrics: *self,
            name,
            value: display,
            color,
            split: if stacked {
                Split::Stacked(px(PAD_Y + LINE_HEIGHT * name_lines as f32))
            } else {
                Split::SideBySide(px(PAD_X) + (self.inner + a - b) / 2.)
            },
        };
        (cell, lines)
    }
}

// The measured strings can contain synthetic line breaks. Copy the source
// text from this frame, even if a newer snapshot has reordered the grid.
fn copy_field(id: &'static str, index: usize, label: String, text: String) -> gpui::Stateful<Div> {
    let text = gpui::SharedString::from(text);
    let click_text = text.clone();
    div()
        .id((id, index))
        .debug_selector(move || format!("{id}-{index}"))
        .actionable(format!("{label}: {text}"))
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(label.clone()).build(window, cx)
        })
        .on_key_down(move |event, _, cx| {
            let key = &event.keystroke;
            if key.key == "c" && (key.modifiers.control || key.modifiers.platform) {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
                cx.stop_propagation();
            }
        })
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(click_text.to_string()));
        })
}

impl ParameterCell {
    // The grid already knows each row's height. Paint text and dividers in
    // the measured cell instead of laying out another flex tree per value.
    // Keep the div for GPUI hit testing, hover invalidation and accessibility.
    pub(super) fn render(
        self,
        i: usize,
        col: usize,
        cols: usize,
        last_row: bool,
        source: &(String, V),
        app: &Desktop,
    ) -> impl IntoElement {
        let name = copy_field("copy-name", i, app.t("copyParameterName"), source.0.clone());
        let value = copy_field(
            "copy-value",
            i,
            app.t("copyParameterValue"),
            parameter_text(&source.1),
        );
        let targets = div().absolute().inset_0().flex();
        let targets = match self.split {
            Split::SideBySide(width) => targets
                .flex_row()
                .child(name.w(width))
                .child(value.flex_1()),
            Split::Stacked(height) => targets
                .flex_col()
                .child(name.h(height))
                .child(value.flex_1()),
        };
        div()
            .relative()
            .w(relative(1. / cols as f32))
            .id(("parameter", i))
            .debug_selector(move || format!("parameter-{i}"))
            .role(gpui::Role::Group)
            .hover(|s| s.bg(rgb(theme::ROW_HOVER)))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        let mut inner = bounds;
                        inner.origin.x += px(PAD_X);
                        inner.origin.y += px(PAD_Y);
                        inner.size.width -= px(2. * PAD_X);
                        let bottom = self.metrics.paint_text(
                            self.name,
                            theme::PARAMETER,
                            gpui::TextAlign::Left,
                            inner,
                            window,
                            cx,
                        );
                        if matches!(self.split, Split::Stacked(_)) {
                            inner.origin.y = bottom;
                        }
                        self.metrics.paint_text(
                            self.value,
                            self.color,
                            gpui::TextAlign::Right,
                            inner,
                            window,
                            cx,
                        );
                        if col + 1 < cols {
                            let edge = gpui::Bounds::new(
                                gpui::point(bounds.right(), bounds.top()),
                                gpui::size(px(1.), bounds.size.height),
                            );
                            window.paint_quad(gpui::fill(edge, rgb(theme::DIVIDER)));
                        }
                        if !last_row {
                            let edge = gpui::Bounds::new(
                                gpui::point(bounds.left(), bounds.bottom()),
                                gpui::size(bounds.size.width, px(1.)),
                            );
                            window.paint_quad(gpui::fill(edge, rgb(theme::DIVIDER)));
                        }
                    },
                )
                .size_full(),
            )
            .child(targets)
    }
}
