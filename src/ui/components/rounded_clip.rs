use super::*;
use gpui::{AbsoluteLength, Corners, Edges, canvas, outline};

/// GPUI clips descendants to a rectangle, then paints the parent's border.
/// On a solid backdrop, cover the exposed corners just before that border.
/// Apply after the radius, border and edge-to-edge children, on a stationary
/// container around the scrollable content. This only affects painting.
pub trait RoundedClip: Styled + ParentElement {
    fn rounded_clip(mut self, backdrop: u32) -> Self {
        let style = self.style();
        let mut radius = Corners::<AbsoluteLength>::default();
        radius.refine(&style.corner_radii);
        if radius == Corners::default() {
            return self.overflow_hidden();
        }
        let mut border = Edges::<AbsoluteLength>::default();
        border.refine(&style.border_widths);

        self.overflow_hidden().child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    // Absolute children fill the padding box. Recover the same
                    // outer curve GPUI uses, including asymmetric group edges.
                    let outer = bounds.extend(border.to_pixels(window.rem_size()));
                    let corners = radius
                        .to_pixels(window.rem_size())
                        .clamp_radii_for_quad_size(outer.size);
                    let pad = corners.max();
                    // The inner edge of this outline follows the parent. The
                    // parent's overflow mask keeps its outer edge off neighbors.
                    window.paint_quad(
                        outline(outer.dilate(pad), rgb(backdrop), Default::default())
                            .border_widths(pad)
                            .corner_radii(corners.map(|r| *r + pad)),
                    );
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}

impl<T: Styled + ParentElement> RoundedClip for T {}

#[cfg(test)]
#[gpui::test]
fn clip_tracks_the_parent_border_without_covering_neighbors(cx: &mut gpui::TestAppContext) {
    struct Sample;

    impl Render for Sample {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().size_full().p(px(16.)).child(
                div()
                    .w(px(100.))
                    .h(px(40.))
                    .border_2()
                    .border_color(rgb(0x121212))
                    .rounded_t(px(8.))
                    .child(div().size_full().bg(rgb(0xff0000)))
                    .rounded_clip(0x343434),
            )
        }
    }

    let (_, cx) = cx.add_window_view(|_, _| Sample);
    for scale in [1., 1.5, 2.] {
        cx.simulate_scale_factor_change(scale);
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            let quads = window.painted_quads();
            let frame = quads
                .iter()
                .find(|q| q.border_color == rgb(0x121212).into())
                .unwrap();
            let mut masks = quads
                .iter()
                .filter(|q| q.border_color == rgb(0x343434).into())
                .peekable();
            assert!(masks.peek().is_some());
            for mask in masks {
                let pad = mask.border_widths.top;
                assert_eq!(mask.bounds.inset(pad), frame.bounds);
                assert_eq!(mask.corner_radii.map(|r| *r - pad), frame.corner_radii);
                let area = mask.content_mask.bounds;
                assert_eq!(area.intersect(&frame.bounds), area);
            }
        });
    }
}
