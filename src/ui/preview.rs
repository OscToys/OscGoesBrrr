use super::*;
use crate::plugins::vrchat::{OscStatus, QueryStatus};
use crate::plugins::{
    intiface::{OutputSnapshot, config::new_output},
    links::new_link,
    vrchat::config::{PARAM, PLUG, SOCKET},
};
use Scene::*;

#[derive(Clone, Copy, PartialEq)]
enum Scene {
    Home,
    Linked,
    Plugs,
    PlugsAndIntiface,
    Connections,
    Offline,
    OfflineDetails,
    OfflinePlugs,
    Devices,
    Debugger,
    Grid(usize),
    RemoveDevice,
    Diagnostics,
    Bottom(usize),
    WrappedLogs,
    PausedLogs,
    EmptyLogs,
    Sockets,
    TouchZones,
    Constant,
    Parameter,
    Modifiers,
    Audio,
    Linear,
    Filters,
    ManualServer,
    Waiting,
    ManyDevices,
    NoDevices,
    Languages,
    NoMatches,
    LiveLogs,
    Wrapped(usize),
    LongPath,
    Scrolled,
    Filtered,
    Suggestions(&'static str),
    ClosedDropdown,
}

// Keep IDs stable for historical screenshot comparisons. Size and locale
// belong to the capture, so each scenario can run at different widths.
const CASES: &[(usize, Scene, (f32, f32), &str)] = &[
    (0, Home, (1024., 768.), ""),
    (1, Linked, (1024., 768.), ""),
    (2, Plugs, (1024., 768.), ""),
    (3, PlugsAndIntiface, (1024., 768.), ""),
    (4, Connections, (1024., 768.), ""),
    (5, Offline, (1024., 768.), ""),
    (6, OfflineDetails, (1024., 768.), ""),
    (7, OfflinePlugs, (1024., 768.), "ja"),
    (8, Devices, (1024., 768.), ""),
    (9, Debugger, (1024., 768.), ""),
    (10, Grid(100), (1024., 768.), "ja"),
    (11, RemoveDevice, (1024., 768.), "ja"),
    (12, OfflineDetails, (700., 400.), ""),
    (13, OfflineDetails, (1440., 960.), ""),
    (14, OfflineDetails, (810., 585.), "ja"),
    (15, Devices, (700., 400.), ""),
    (16, Devices, (1440., 960.), ""),
    (17, Devices, (810., 585.), "ja"),
    (18, Plugs, (700., 400.), ""),
    (19, Plugs, (1440., 960.), ""),
    (20, Plugs, (810., 585.), "ja"),
    (21, Diagnostics, (1024., 768.), ""),
    (22, Grid(100), (700., 400.), ""),
    (23, Bottom(100), (1440., 960.), ""),
    (24, Grid(0), (810., 585.), "ja"),
    (25, WrappedLogs, (700., 400.), ""),
    (26, PausedLogs, (1440., 960.), ""),
    (27, EmptyLogs, (810., 585.), "ja"),
    (28, Sockets, (1024., 768.), ""),
    (29, TouchZones, (1024., 768.), ""),
    (30, Diagnostics, (700., 400.), ""),
    (31, Diagnostics, (1440., 960.), ""),
    (32, Diagnostics, (810., 585.), "ja"),
    (33, Constant, (1024., 768.), ""),
    (34, Parameter, (1024., 768.), ""),
    (35, Audio, (1024., 768.), ""),
    (36, Linear, (1024., 768.), ""),
    (37, Filters, (1024., 768.), ""),
    (38, ManualServer, (1024., 768.), ""),
    (39, Waiting, (1024., 768.), ""),
    (40, ManyDevices, (1024., 768.), ""),
    (41, NoDevices, (1024., 768.), ""),
    (42, Languages, (1024., 768.), ""),
    (43, NoMatches, (1024., 768.), ""),
    (44, LiveLogs, (1024., 768.), ""),
    (45, Grid(3), (1024., 768.), ""),
    (46, Wrapped(100), (1024., 768.), ""),
    (47, Grid(1), (1024., 768.), ""),
    (48, Grid(1), (700., 400.), ""),
    (49, Grid(2), (1024., 768.), ""),
    (50, Grid(8), (700., 400.), ""),
    (51, Grid(8), (700., 401.), ""),
    (52, Grid(8), (700., 402.), ""),
    (53, Grid(9), (700., 400.), ""),
    (54, LongPath, (700., 400.), ""),
    (55, Wrapped(1), (1024., 768.), ""),
    (56, Grid(100), (963., 500.), ""),
    (57, Grid(100), (964., 500.), ""),
    (58, Bottom(1500), (1024., 768.), ""),
    (59, Grid(11), (1440., 500.), ""),
    (60, Scrolled, (1024., 768.), ""),
    (61, Filtered, (1024., 768.), ""),
    (62, Suggestions(""), (1024., 768.), ""),
    (63, Suggestions("blu"), (1024., 768.), ""),
    (64, Suggestions("Custom"), (1024., 768.), ""),
    (65, ClosedDropdown, (1024., 768.), ""),
    (66, Modifiers, (1024., 768.), ""),
    (67, Modifiers, (750., 900.), "ja"),
    (68, Modifiers, (700., 900.), ""),
];

impl Scene {
    fn parameters(self) -> Option<usize> {
        match self {
            Grid(n) | Bottom(n) | Wrapped(n) => Some(n),
            Debugger | NoMatches | Scrolled | Filtered => Some(100),
            LongPath => Some(1),
            _ => None,
        }
    }

    fn setup(self, app: &mut Desktop, locale: &str, cx: &mut Context<Desktop>) {
        app.snap = Snapshot::default();
        app.open.clear();
        app.logs.text = None;
        app.debugger.search.clear();
        app.clear_fields();
        app.page = Page::Home;
        app.logs.paused = false;
        app.language = locale.into();
        app.translate(cx);
        let mut config = defaults();
        config["outputs"] = json!([new_output("intiface.0.0")]);
        app.snap.views.intiface.uri = Some("ws://127.0.0.1:12345".into());
        app.snap.views.vrchat.query = QueryStatus::Connected {
            query_port: Some(9000),
            osc_port: None,
        };
        app.snap.views.vrchat.zones = vec![(PLUG.into(), "Test".into())];
        app.home.scroll.set_offset(Default::default());
        app.snap.views.vrchat.osc = OscStatus::Connected;
        app.snap.views.vrchat.ports = Some((33776, 33776));
        app.snap.views.vrchat.bulk = true;
        app.snap.views.intiface.outputs.insert(
            "intiface.0.0".into(),
            OutputSnapshot {
                selection: json!({"device":{"DeviceName":"Mock Device"}}).into(),
                level: 0.4,
                link_levels: vec![0.4, 0., 0.],
            },
        );
        if matches!(self, Offline | OfflineDetails | OfflinePlugs | RemoveDevice) {
            app.snap = Snapshot::default();
        }
        if matches!(
            self,
            Linked
                | Plugs
                | PlugsAndIntiface
                | Connections
                | OfflinePlugs
                | Sockets
                | TouchZones
                | Constant
                | Parameter
                | Modifiers
                | Audio
        ) {
            app.open.insert("/outputs/0".into());
            let link = match self {
                Sockets => 1,
                TouchZones => 2,
                _ => 0,
            };
            if self != Linked {
                app.open.insert(format!("/outputs/0/links/{link}"));
            }
        }
        if matches!(self, PlugsAndIntiface | Connections | OfflineDetails) {
            app.open.insert("intiface".into());
        }
        if matches!(self, Connections | OfflineDetails | Diagnostics) {
            app.open.insert("vrchat".into());
        }
        if let Some(count) = self.parameters() {
            app.page = Page::AvatarDebugger;
            app.debugger.scroll.set_offset(Default::default());
            app.snap.views.debugger.params = (0..count)
                .map(|i| (format!("Example/{i:03}"), json!(i % 2 == 0)))
                .collect();
        }
        match self {
            Devices => {
                app.snap.views.intiface.outputs.insert(
                    "intiface.1.0".into(),
                    OutputSnapshot {
                        selection: json!({"device":{"DeviceName":"Second Device"}}).into(),
                        level: 0.,
                        link_levels: vec![],
                    },
                );
            }
            Diagnostics => app
                .open
                .extend(["advanced", "diagnostics"].map(String::from)),
            WrappedLogs | PausedLogs | EmptyLogs | LiveLogs => {
                app.page = Page::Logs;
                app.logs.paused = self == PausedLogs;
                if self != EmptyLogs {
                    app.snap.logs = (0..120)
                        .map(|i| {
                            let suffix = if i == 118 {
                                " with a long value".repeat(11)
                            } else {
                                String::new()
                            };
                            format!("12:34:56  [OSC] Example parameter {i:03} updated{suffix}")
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                }
            }
            Constant | Parameter | Modifiers | Audio => {
                let mut link = new_link(match self {
                    Constant => "constant",
                    Parameter | Modifiers => PARAM,
                    _ => "systemAudio",
                });
                if self == Constant {
                    link["level"] = json!(0.3);
                } else if matches!(self, Parameter | Modifiers) {
                    link["parameter"] = json!("Example");
                    if self == Modifiers {
                        link["mutators"] = json!([
                            {"kind":"scale","scale":1.23456},
                            {"kind":"deadZone","level":0.29}
                        ]);
                    }
                }
                config["outputs"][0]["links"] = json!([link]);
            }
            Linear => {
                app.open
                    .extend(["/outputs/0", "/outputs/0/linear"].map(String::from));
                Arc::make_mut(
                    &mut app
                        .snap
                        .views
                        .intiface
                        .outputs
                        .get_mut("intiface.0.0")
                        .unwrap()
                        .selection,
                )["feature"] = json!({"Output":{"Position":{}}});
            }
            Filters | Suggestions(_) | ClosedDropdown => {
                app.open
                    .extend(["/outputs/0", "/outputs/0/links/0"].map(String::from));
                app.snap.views.vrchat.zones = vec![(SOCKET.into(), "Test".into())];
                config["outputs"][0]["links"][0]["filter"] =
                    json!({"include":["Blue"],"exclude":["Red"]});
            }
            ManualServer => {
                app.open.insert("intiface".into());
                let plugin = &mut config["plugins"]["intiface"];
                plugin["useIntifaceMdns"] = json!(false);
                plugin["intifaceAddress"] = json!("ws://localhost:12345");
            }
            Waiting => {
                app.open.insert("vrchat".into());
                app.snap.views.vrchat.osc = OscStatus::WaitingForFirstPacket;
                app.snap.views.vrchat.bulk = false;
            }
            ManyDevices => {
                for i in 1..14 {
                    let name = format!("Connected Device {i:02}");
                    app.snap.views.intiface.outputs.insert(
                        format!("intiface.{i}.0"),
                        OutputSnapshot {
                            selection: json!({"device":{"DeviceName":name}}).into(),
                            level: 0.4,
                            link_levels: vec![],
                        },
                    );
                }
            }
            NoDevices => {
                app.snap.views.intiface.outputs.clear();
                config["outputs"] = json!([]);
                app.open.insert("intiface".into());
            }
            Languages => {
                app.open.insert("language".into());
            }
            _ => {}
        }
        if matches!(self, Suggestions(_) | ClosedDropdown) {
            let draft = if let Suggestions(draft) = self {
                draft
            } else {
                ""
            };
            app.snap.views.vrchat.zones = ["Blue", "Blueberry", "Red", "Green", "BlueSky"]
                .map(|name| (PLUG.into(), name.into()))
                .to_vec();
            config["outputs"][0]["links"][0]["filter"]["include"][0] = json!(draft);
        }
        app.config.data = config.into();
        if self == NoMatches {
            app.debugger.search = "nothing".into();
        } else if self == LongPath {
            Arc::make_mut(&mut app.snap.views.debugger.params)[0].0 =
                format!("Example/{}", "ThisIsALongParameterName/".repeat(5));
        } else if self == Filtered {
            app.debugger.search = "/099".into();
        } else if matches!(self, Wrapped(_)) {
            Arc::make_mut(&mut app.snap.views.debugger.params)[0] = (
                "Example/Long parameter with additional description ".repeat(2),
                json!("A long text value"),
            );
        }
    }
}

pub(crate) async fn preview(
    window: gpui::AnyWindowHandle,
    view: &Entity<Desktop>,
    cx: &mut gpui::AsyncApp,
) {
    let grid_only = std::env::var_os("OGB_PREVIEW_DEBUGGER").is_some();
    let selected = std::env::var("OGB_PREVIEW_CASES").ok().map(|ids| {
        ids.split(',')
            .map(|id| id.trim().parse::<usize>().expect("numeric preview case ID"))
            .collect::<HashSet<_>>()
    });
    // Render the modal last so it cannot intercept later previews.
    let mut cases = CASES
        .iter()
        .filter(|(id, ..)| !grid_only || *id >= 47)
        .filter(|(id, ..)| selected.as_ref().is_none_or(|ids| ids.contains(id)))
        .collect::<Vec<_>>();
    assert!(!cases.is_empty(), "no matching preview cases");
    cases.sort_by_key(|(_, scene, ..)| *scene == RemoveDevice);
    for &(n, scene, (width, height), locale) in cases {
        window
            .update(cx, |_, w, _| w.resize(gpui::size(px(width), px(height))))
            .unwrap();
        cx.background_executor()
            .timer(Duration::from_millis(60))
            .await;
        // Keep hover feedback reproducible even if the desktop pointer moves.
        window
            .update(cx, |_, w, cx| {
                w.simulate_mouse_move(gpui::point(px(214.), px(335.)), cx)
            })
            .unwrap();
        view.update(cx, |app, cx| {
            scene.setup(app, locale, cx);
            cx.notify();
        });
        // Encoding a PNG can take longer than the entire transition.
        // Hold the sampled frames until the interaction has settled.
        let mut motion_frames = Vec::new();
        for frame in 0..16 {
            if scene == RemoveDevice && frame == 8 {
                window
                    .update(cx, |_, window, cx| {
                        view.update(cx, |app, cx| {
                            app.confirm(
                                &app.t("removeDevice"),
                                &app.t("removeWarning"),
                                &app.t("remove"),
                                window,
                                cx,
                                |_, _, _| {},
                            );
                        });
                    })
                    .unwrap();
            }
            if matches!(scene, Suggestions(_)) && frame == 9 {
                window
                    .update(cx, |_, window, cx| {
                        let input = view
                            .read(cx)
                            .fields
                            .state("/outputs/0/links/0/filter/include/0")
                            .expect("filter fixture")
                            .clone();
                        input.update(cx, |state, cx| state.focus(window, cx));
                    })
                    .unwrap();
            }
            if scene == Scrolled && frame == 5 {
                view.update(cx, |app, cx| {
                    app.debugger
                        .scroll
                        .set_offset(gpui::point(px(0.), px(-31.)));
                    cx.notify();
                });
            }
            if matches!(scene, Bottom(_)) && frame == 5 {
                view.update(cx, |app, cx| {
                    app.debugger.scroll.scroll_to_bottom();
                    cx.notify();
                });
            }
            window
                .update(cx, |_, w, cx| {
                    w.simulate_next_frame(cx);
                    w.draw(cx).clear(cx);
                })
                .unwrap();
            let opening = matches!(scene, Linked | Plugs) && width == 1024. && frame == 3;
            let dialog = scene == RemoveDevice && matches!(frame, 8..=12 | 14);
            if opening || dialog {
                window
                    .update(cx, |_, w, _| {
                        motion_frames.push((
                            format!("target/native-motion-{n}-{frame}.png"),
                            w.render_to_image().unwrap(),
                        ));
                    })
                    .unwrap();
            }
            cx.background_executor()
                .timer(Duration::from_millis(40))
                .await;
        }
        window
            .update(cx, |_, w, _| {
                w.render_to_image()
                    .unwrap()
                    .save(format!("target/native-{n}.png"))
                    .unwrap();
            })
            .unwrap();
        if scene == Filtered {
            window
                .update(cx, |_, w, cx| {
                    let input = view
                        .read(cx)
                        .fields
                        .state("search")
                        .expect("search fixture")
                        .clone();
                    input.update(cx, |state, cx| state.focus(w, cx));
                })
                .unwrap();
            for frame in 0..6 {
                window
                    .update(cx, |_, w, cx| {
                        if frame == 2 {
                            w.dispatch_keystroke(gpui::Keystroke::parse("space").unwrap(), cx);
                        }
                        w.simulate_next_frame(cx);
                        w.draw(cx).clear(cx);
                        w.render_to_image()
                            .unwrap()
                            .save(format!("target/native-search-{frame}.png"))
                            .unwrap();
                    })
                    .unwrap();
            }
        }
        // Exercise transitions without live data or disk refreshes.
        let controls = scene == Plugs && width == 1024.;
        if controls
            || matches!(
                scene,
                Home | Debugger | ManyDevices | LiveLogs | RemoveDevice | Constant
            )
        {
            let frames = if controls { 36 } else { 10 };
            for frame in 0..frames {
                window
                    .update(cx, |_, w, cx| {
                        let pointer = match (scene, frame) {
                            (Plugs, 0) => Some((942., 229.)),
                            (Plugs, 5) => Some((299., 464.)),
                            (Plugs, 13) => Some((250., 464.)),
                            (Plugs, 23) => Some((908., 229.)),
                            (Plugs, 30) => Some((250., 464.)),
                            (Home, 0) => Some((1000., 20.)),
                            (Home, 5) => Some((909., 20.)),
                            (Constant, 0) => Some((490., 410.)),
                            (Constant, 6) => Some((650., 462.)),
                            (Debugger, 0) => Some((400., 128.)),
                            (Debugger, 1) => Some((400., 165.)),
                            (ManyDevices | LiveLogs, 0) => Some((460., 370.)),
                            _ => None,
                        };
                        if let Some((x, y)) = pointer {
                            w.simulate_mouse_move(gpui::point(px(x), px(y)), cx);
                        }
                        if scene == RemoveDevice && frame == 0 {
                            w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx);
                        }
                        if controls && frame == 7 {
                            w.dispatch_event(
                                gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                    button: MouseButton::Left,
                                    position: w.mouse_position(),
                                    click_count: 1,
                                    ..Default::default()
                                }),
                                cx,
                            );
                        }
                        if controls && frame == 13 {
                            w.dispatch_event(
                                gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                    button: MouseButton::Left,
                                    position: w.mouse_position(),
                                    click_count: 1,
                                    ..Default::default()
                                }),
                                cx,
                            );
                        }
                        if matches!(scene, Debugger | ManyDevices | LiveLogs) && frame == 2 {
                            let lines = if scene == LiveLogs { 3. } else { -3. };
                            w.dispatch_event(
                                gpui::PlatformInput::Scroll(gpui::ScrollEvent {
                                    position: w.mouse_position(),
                                    delta: gpui::ScrollDelta::Lines(gpui::point(0., lines)),
                                    ..Default::default()
                                }),
                                cx,
                            );
                        }
                        w.simulate_next_frame(cx);
                        w.draw(cx).clear(cx);
                        if matches!(
                            frame,
                            0 | 1 | 4 | 6 | 9 | 12 | 15 | 19 | 23 | 26 | 29 | 32 | 35
                        ) || (scene == RemoveDevice && matches!(frame, 2 | 3 | 5))
                        {
                            motion_frames.push((
                                format!("target/native-interaction-{n}-{frame}.png"),
                                w.render_to_image().unwrap(),
                            ));
                        }
                    })
                    .unwrap();
                cx.background_executor()
                    .timer(Duration::from_millis(28))
                    .await;
            }
        }
        for (path, image) in motion_frames {
            image.save(path).unwrap();
        }
    }
}
