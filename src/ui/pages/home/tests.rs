use super::*;
use gpui::{TestAppContext, size};

use crate::plugins::{
    intiface::{OutputSnapshot, config::new_output},
    links::new_link,
    vrchat::config::PARAM,
};

#[gpui::test]
fn beta_updates_round_trip_through_system_settings(cx: &mut TestAppContext) {
    let (dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.update(|window, cx| {
        cx.set_reduce_motion(true);
        window.draw(cx).clear(cx);
    });
    let header = cx.debug_bounds("accordion-system").unwrap();
    assert!(header.top() < cx.debug_bounds("accordion-intiface").unwrap().top());
    assert!(cx.debug_bounds("panel-system").is_none());
    cx.simulate_click(header.center(), Default::default());
    for beta in [true, false] {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let panel = cx.debug_bounds("panel-system").unwrap();
        cx.simulate_click(panel.center(), Default::default());
        cx.update(|_, cx| {
            view.update(cx, |app, _| assert!(app.config.flush()));
        });
        let saved = Document::open(dir.path(), DocumentKind::Config);
        assert!(!saved.invalid);
        assert_eq!(
            saved.data.get("releaseChannel"),
            beta.then_some(&json!("beta"))
        );
    }
}

#[gpui::test]
fn link_to_shows_a_pointer_across_the_row(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    cx.simulate_resize(size(px(1024.), px(768.)));
    cx.update(|window, cx| {
        cx.set_reduce_motion(true);
        view.update(cx, |app, cx| {
            app.change(|c| c["outputs"] = json!([new_output("intiface.0.0")]), cx);
            app.open.insert("/outputs/0".into());
        });
        window.draw(cx).clear(cx);
    });
    let panel = cx.debug_bounds("panel-/outputs/0").unwrap();
    let y = panel.bottom() - px(theme::GUTTER + 24.);
    for x in [
        panel.left() + px(38.),
        panel.left() + px(64.),
        panel.right() - px(theme::GUTTER + 4.),
    ] {
        cx.simulate_mouse_move(gpui::point(x, y), None, Default::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let cursor = cx.read(|app| app.debug_state()["windows"][0]["cursor_style"].clone());
        assert_eq!(
            cursor,
            json!(gpui::CursorStyle::PointingHand),
            "at {x}, {y}"
        );
    }
}

#[gpui::test]
fn fuzz_device_layouts(cx: &mut TestAppContext) {
    let (_dir, view, cx) = test_desktop(cx);
    let mut seed = 1207_u32;
    let mut pick = |count| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as usize % count
    };
    for case in 0..96 {
        let width = px([700., 750., 960., 1024., 1440.][pick(5)]);
        let height = px(400. + pick(600) as f32);
        cx.simulate_resize(size(width, height));
        cx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.language = ["en", "ja"][pick(2)].into();
                app.translate(cx);
                app.disk_check = Instant::now();
                app.open.clear();
                app.snap.views.intiface.outputs.clear();
                let mut config = defaults();
                let mut linked = vec![];
                for device in 0..=pick(3) {
                    let name = ["Example", "機器", "", "Long name "][pick(4)].repeat(1 + pick(20));
                    for feature in 0..=pick(3) {
                        let id = format!("intiface.{device}.{feature}");
                        let selection = json!({
                            "device": {"DeviceName":name, "DeviceIndex":device},
                            "feature": {"FeatureIndex":feature, "FeatureDescription":"Motor"}
                        });
                        if pick(3) != 0 {
                            app.snap.views.intiface.outputs.insert(
                                id.clone(),
                                OutputSnapshot {
                                    selection: selection.clone().into(),
                                    level: 1.,
                                    link_levels: vec![],
                                },
                            );
                        }
                        Arc::make_mut(&mut app.history.data)["deviceHistory"][&id]["intiface"] =
                            selection;
                        if linked.is_empty() || pick(2) == 0 {
                            let mut output = new_output(&id);
                            let kind = [PARAM, "systemAudio", "constant", "unknown"][pick(4)];
                            let link = if kind == "unknown" {
                                json!({"plugin":"vrchat","kind":kind})
                            } else {
                                new_link(kind)
                            };
                            output["links"] = json!([link]);
                            linked.push(output);
                        }
                    }
                }
                config["outputs"] = V::Array(linked);
                app.config.data = config.into();
                if pick(2) == 0 {
                    app.open.insert("/outputs/0".into());
                    app.open.insert("/outputs/0/links/0".into());
                }
                cx.notify();
            });
            window.draw(cx).clear(cx);
        });
        let remove = cx.debug_bounds("remove/outputs/0").unwrap();
        assert!(
            remove.right() <= width && remove.left() > px(220.),
            "case {case}: {remove:?}"
        );
    }
}

#[gpui::test]
fn panel_reverses_and_respects_reduced_motion(cx: &mut TestAppContext) {
    use gpui::point;
    use std::sync::Mutex;

    let dir = tempfile::tempdir().unwrap();
    let config = Document::open(dir.path(), DocumentKind::Config);
    let history = Document::open(dir.path(), DocumentKind::History);
    let state = Arc::new(Mutex::new(crate::runtime::Runtime::default()));
    cx.update(gpui_kit::init);
    let (app, cx) =
        cx.add_window_view(move |window, cx| Desktop::new(config, history, state, window, cx));
    cx.simulate_resize(size(px(1024.), px(768.)));
    let frame = |cx: &mut gpui::VisualTestContext, ms| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds("panel-intiface")
            .map_or(px(0.), |r| r.size.height)
    };
    assert_eq!(frame(cx, 0), px(0.));
    let header = cx.debug_bounds("accordion-intiface").unwrap().center();
    cx.simulate_click(header, Default::default());
    frame(cx, 0);
    frame(cx, 16);
    let opening = frame(cx, 100);
    assert!(opening > px(0.));
    cx.simulate_click(header, Default::default());
    let closing = frame(cx, 0);
    assert!((closing - opening).abs() <= px(1.));
    let halfway = frame(cx, 50);
    assert!(halfway > px(0.) && halfway < closing);
    assert_eq!(frame(cx, 400), px(0.));
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_click(header, Default::default());
    let expanded = frame(cx, 0);
    assert!(expanded > opening);
    assert_eq!(expanded, frame(cx, 350));
    cx.simulate_click(header, Default::default());
    assert_eq!(frame(cx, 0), px(0.));
    cx.simulate_click(point(px(85.), px(750.)), Default::default());
    frame(cx, 0);
    let ja = cx.debug_bounds("lang-ja").unwrap();
    cx.simulate_click(ja.center(), Default::default());
    cx.update(|_, cx| assert_eq!(app.read(cx).language, "ja"));
}
