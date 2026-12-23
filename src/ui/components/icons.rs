use super::*;

use gpui::{DevicePixels, Global, RenderImage, SvgSize, img};
use std::{collections::HashMap, sync::Arc};
#[derive(Default)]
struct IconCache(HashMap<(&'static str, i32, i32), Arc<RenderImage>>);
impl Global for IconCache {}

const SAMPLES: i32 = 4;

// Resolve coverage before the GPU samples the icon. GPUI stores straight BGRA,
// so transparent samples must contribute no color to the visible edge.
fn resolve(bytes: &[u8], width: u32, height: u32) -> image::RgbaImage {
    let n = SAMPLES as usize;
    let (pixels, _) = bytes.as_chunks::<4>();
    image::RgbaImage::from_fn(width, height, |x, y| {
        let mut color = [0u32; 3];
        let mut alpha = 0;
        for row in 0..n {
            let start = ((y as usize * n + row) * width as usize + x as usize) * n;
            for pixel in &pixels[start..start + n] {
                let a = u32::from(pixel[3]);
                alpha += a;
                for i in 0..3 {
                    color[i] += u32::from(pixel[i]) * a;
                }
            }
        }
        let [b, g, r] = color.map(|c| ((c + alpha / 2) / alpha.max(1)) as u8);
        let count = (n * n) as u32;
        image::Rgba([b, g, r, ((alpha + count / 2) / count) as u8])
    })
}

// Resample from the vector paths at each monitor scale. The default image
// loader rasterizes a 512-unit icon to 1024 pixels even in a 12-pixel slot.
pub fn vector(name: &'static str, bytes: &'static [u8], width: f32, height: f32) -> gpui::Img {
    img(move |window: &mut Window, cx: &mut App| {
        let pixels = |n: f32| (n * window.scale_factor()).round() as i32;
        let key = (name, pixels(width), pixels(height));
        let renderer = cx.svg_renderer();
        let cache = cx.default_global::<IconCache>();
        if let Some(cached) = cache.0.get(&key) {
            return Some(Ok(cached.clone()));
        }
        let size = gpui::size(DevicePixels(SAMPLES * key.1), DevicePixels(SAMPLES * key.2));
        let parsed = renderer.parse_svg(bytes).ok()?;
        let image = renderer
            .render_parsed(&parsed, SvgSize::ExactSize(size))
            .ok()?;
        let bytes = image.as_bytes(0)?;
        if bytes.len() != (key.1 * key.2 * SAMPLES * SAMPLES * 4) as usize {
            return Some(Ok(image));
        }
        let resolved = resolve(bytes, key.1 as u32, key.2 as u32);
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(resolved)]));
        cache.0.insert(key, image.clone());
        Some(Ok(image))
    })
    .w(px(width))
    .h(px(height))
}

#[test]
fn half_covered_white_edge_keeps_its_color() {
    let mut pixels = vec![0; (SAMPLES * SAMPLES * 4) as usize];
    let half = pixels.len() / 2;
    pixels[..half].fill(255);
    assert_eq!(resolve(&pixels, 1, 1).as_raw(), &[255, 255, 255, 128]);
}
