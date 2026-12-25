use super::cell::{CellMetrics, FONT_SIZE, LINE_HEIGHT, MONO, PAD_Y};
use super::*;
use crate::plugins::vrchat::status::Parameters;
use gpui::{Pixels, Size};
use std::rc::Rc;
use std::sync::Arc;

const SCROLLBAR: f32 = 10.;

#[derive(Default)]
pub(super) struct ParameterGrid {
    params: Parameters,
    layout: Option<GridLayout>,
    ordered: Vec<(String, usize)>,
    query: String,
    matches: Rc<Vec<usize>>,
}

impl ParameterGrid {
    // Wheel and hover frames can share the same immutable snapshot. Only
    // compare names when new data arrives, and only sort when they change.
    pub(super) fn matching(&mut self, params: &Parameters, search: &str) -> Rc<Vec<usize>> {
        let fresh = !Arc::ptr_eq(&self.params, params);
        let names_changed = fresh
            && !self
                .params
                .iter()
                .map(|p| &p.0)
                .eq(params.iter().map(|p| &p.0));
        if names_changed {
            self.ordered = params
                .iter()
                .enumerate()
                .map(|(i, (name, _))| (name.to_lowercase(), i))
                .collect();
            self.ordered.sort_unstable();
        }
        if names_changed || self.query != search {
            self.layout = None;
            self.query = search.to_owned();
            let lower = search.to_lowercase();
            let tokens: Vec<_> = lower.split_whitespace().collect();
            self.matches = Rc::new(
                self.ordered
                    .iter()
                    .filter(|(name, _)| tokens.iter().all(|token| name.contains(token)))
                    .map(|(_, index)| *index)
                    .collect(),
            );
        }
        if fresh {
            self.params = params.clone();
        }
        self.matches.clone()
    }

    fn layout(&mut self, window: &Window) -> GridLayout {
        let viewport = Viewport::new(window);
        if let Some(grid) = &mut self.layout
            && grid.viewport == viewport
            && grid.reusable(&self.params, &self.matches, window)
        {
            grid.params = self.params.clone();
            return grid.clone();
        }
        let grid = GridLayout::measure(viewport, &self.params, &self.matches, window);
        self.layout = Some(grid.clone());
        grid
    }

    pub(super) fn render(
        &mut self,
        scroll: &VirtualListScrollHandle,
        window: &mut Window,
        cx: &mut Context<Desktop>,
    ) -> Div {
        let matches = self.matches.clone();
        let GridLayout {
            cols,
            metrics,
            sizes,
            height,
            overflow,
            params,
            ..
        } = self.layout(window);
        let list = gpui_component::v_virtual_list(
            cx.entity(),
            "parameter-grid",
            sizes.clone(),
            move |app, range, window, _| {
                range
                    .map(|row| {
                        let mut line = box_row()
                            .gap_0()
                            .w_full()
                            .h(sizes[row].height)
                            .items_stretch();
                        for (col, i) in matches.iter().skip(row * cols).take(cols).enumerate() {
                            let Some(param) = params.get(*i) else {
                                continue;
                            };
                            let (cell, _) = metrics.cell(param, window);
                            line = line.child(cell.render(
                                *i,
                                col,
                                cols,
                                row + 1 == sizes.len(),
                                param,
                                app,
                            ));
                        }
                        line
                    })
                    .collect()
            },
        )
        .track_scroll(scroll)
        .size_full();
        panel()
            .relative()
            .h(height + px(2. * BORDER))
            .when(overflow, |d| d.pr(px(SCROLLBAR)))
            .font_family(MONO)
            .text_size(px(FONT_SIZE))
            .line_height(px(LINE_HEIGHT))
            .child(list)
            .child(Wheel::VirtualList(scroll.clone()).layer("parameters-wheel", window, cx, |_| {}))
            .when(overflow, |d| {
                d.child(gpui_component::scroll::Scrollbar::vertical(scroll).viewport_from_layout())
            })
            .rounded_clip(theme::BACKGROUND)
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Viewport {
    width: Pixels,
    available: Pixels,
    scale: f32,
    advance: Pixels,
}

impl Viewport {
    fn new(window: &Window) -> Self {
        let text = window.text_system();
        let font = text.resolve_font(&gpui::font(MONO));
        Self {
            width: window.viewport_size().width
                - px(theme::SIDEBAR_WIDTH + 2. * theme::GUTTER + 2. * BORDER),
            available: (window.viewport_size().height
                - px(theme::TITLE_BAR_HEIGHT
                    + 2. * theme::GUTTER
                    + SEARCH_HEIGHT
                    + PANEL_GAP
                    + 4. * BORDER))
            .max(px(38.)),
            scale: window.scale_factor(),
            advance: text.layout_width(font, px(FONT_SIZE), '0'),
        }
    }

    // Round cumulative boundaries so half pixels don't accumulate down the grid.
    fn snap(&self, value: Pixels) -> Pixels {
        px((f32::from(value) * self.scale).round() / self.scale)
    }

    fn columns(width: Pixels) -> usize {
        (f32::from(width) / 350.).floor().max(1.) as usize
    }

    fn needs_scrollbar(&self, count: usize) -> bool {
        let rows = count.div_ceil(Self::columns(self.width));
        self.snap(px((2. * PAD_Y + LINE_HEIGHT) * rows as f32)) > self.available
    }
}

#[derive(Clone)]
struct GridLayout {
    params: Parameters,
    viewport: Viewport,
    cols: usize,
    metrics: CellMetrics,
    sizes: Rc<Vec<Size<Pixels>>>,
    height: Pixels,
    overflow: bool,
}

impl GridLayout {
    // Scrolling reuses the row sizes. A fresh OSC snapshot only needs a
    // layout pass if a changed value could have affected line wrapping.
    fn reusable(&self, params: &Parameters, matches: &[usize], window: &Window) -> bool {
        if Arc::ptr_eq(&self.params, params) {
            return true;
        }
        // For short lists a change in wrapping could remove the scrollbar
        // and change the column count. Check the full width again in that case.
        if self.overflow && !self.viewport.needs_scrollbar(matches.len()) {
            return false;
        }
        matches.iter().all(|&i| {
            let old = &self.params[i];
            let new = &params[i];
            old.1 == new.1 || self.metrics.lines(old, window) == self.metrics.lines(new, window)
        })
    }

    fn measure(
        viewport: Viewport,
        params: &Parameters,
        matches: &[usize],
        window: &Window,
    ) -> Self {
        let Viewport {
            width,
            available,
            advance,
            ..
        } = viewport;
        // Work out whether the scrollbar needs space before choosing the
        // column count. A 10px gutter can move a cell to the following row.
        let layout = |width: gpui::Pixels, limit: Option<gpui::Pixels>| {
            let cols = Viewport::columns(width);
            let metrics = CellMetrics::new(width / cols as f32, advance);
            let rows = matches.len().div_ceil(cols);
            if limit.is_some() && viewport.needs_scrollbar(matches.len()) {
                return None;
            }
            let mut heights = Vec::with_capacity(rows);
            let mut total = px(0.);
            for row in matches.chunks(cols) {
                let mut lines = 1;
                for i in row {
                    lines = lines.max(metrics.lines(&params[*i], window));
                }
                // Chromium rounds grid boundaries, not individual line heights.
                let top = viewport.snap(total);
                total += px(2. * PAD_Y + LINE_HEIGHT * lines as f32);
                let bottom = viewport.snap(total);
                if limit.is_some_and(|max| bottom > max) {
                    return None;
                }
                heights.push(gpui::size(width, bottom - top));
            }
            Some((cols, metrics, heights, viewport.snap(total)))
        };
        let full = layout(width, Some(available));
        let overflow = full.is_none();
        let (cols, metrics, heights, height) =
            full.unwrap_or_else(|| layout(width - px(SCROLLBAR), None).unwrap());
        Self {
            params: params.clone(),
            viewport,
            cols,
            metrics,
            sizes: Rc::new(heights),
            height: height.min(available),
            overflow,
        }
    }
}

#[test]
fn value_updates_reuse_search_order_and_renamed_keys_invalidate_it() {
    let mut index = ParameterGrid::default();
    let mut params: Parameters = Arc::new([("b".to_owned(), json!(1)), ("A".to_owned(), json!(2))]);
    let first = index.matching(&params, "");
    assert_eq!(*first, [1, 0]);
    Arc::make_mut(&mut params)[0].1 = json!("longer");
    assert!(Rc::ptr_eq(&first, &index.matching(&params, "")));
    Arc::make_mut(&mut params)[0].0 = "0".into();
    assert_eq!(*index.matching(&params, ""), [0, 1]);
    assert_eq!(*index.matching(&params, "a"), [1]);
}

#[cfg(test)]
#[gpui::test]
fn cached_rows_follow_live_values_and_wrapping(cx: &mut gpui::TestAppContext) {
    cx.add_empty_window().update(|window, _| {
        let mut index = ParameterGrid::default();
        let mut params: Parameters = (0..1500)
            .map(|i| (format!("Parameter/{i:04}"), json!(false)))
            .collect();
        let mut measure = |params: &Parameters, query: &str| {
            index.matching(params, query);
            index.layout(window)
        };
        let initial = measure(&params, "");
        assert!(initial.overflow);
        assert!(Rc::ptr_eq(&initial.sizes, &measure(&params, "").sizes));

        Arc::make_mut(&mut params)[0].1 = json!(0.75);
        let live = measure(&params, "");
        assert!(Rc::ptr_eq(&initial.sizes, &live.sizes));

        Arc::make_mut(&mut params)[0].1 = json!("a long value ".repeat(40));
        let wrapped = measure(&params, "");
        assert!(wrapped.sizes[0].height > initial.sizes[0].height);
        Arc::make_mut(&mut params)[0].1 = json!(true);
        assert_eq!(measure(&params, "").sizes, initial.sizes);
        let filtered = measure(&params, "0000");
        assert!(!filtered.overflow);
        assert_eq!(filtered.sizes.len(), 1);
    });
}
