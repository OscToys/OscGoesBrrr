#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(target_os = "linux")]
mod appimage;
mod config;
mod instance;
#[cfg(any(target_os = "macos", test))]
mod macos;
mod plugins;
mod routing;
mod runtime;
mod storage;
#[cfg(test)]
mod tests;
mod ui;
mod update;
use anyhow::{Context, Result};
use gpui::{AppContext, Bounds, WindowBounds, WindowOptions, px, size};
use std::{
    fs,
    rc::Rc,
    sync::{Arc, Mutex},
};
use storage::{Document, DocumentKind};

fn install_panic_log(dir: &std::path::Path) {
    let panic_log = dir.join("ogb-native-panic.log");
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Windows GUI builds have no console. Never open a dialog from a panic.
        let trace = std::backtrace::Backtrace::force_capture();
        let report = format!("OscGoesBrrr {}\n{info}\n{trace}", update::VERSION);
        let _ = fs::write(&panic_log, report);
        previous(info);
    }));
}

fn launch(smoke: bool) -> Result<()> {
    let instance = if smoke {
        None
    } else {
        let Some(primary) = instance::Instance::acquire(&storage::installed_directory()?)? else {
            return Ok(());
        };
        Some(Rc::new(primary))
    };
    let activation = instance.as_ref().map(Rc::downgrade);
    let scratch = smoke.then(tempfile::tempdir).transpose()?;
    let dir = match &scratch {
        Some(temp) => temp.path().to_owned(),
        None => storage::directory()?,
    };
    fs::create_dir_all(&dir)?;
    install_panic_log(&dir);
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("ogb-native.lock"))?;
    lock.try_lock()
        .context("Another OscGoesBrrr window is already using these settings")?;
    let config = Document::open(&dir, DocumentKind::Config);
    let history = Document::open(&dir, DocumentKind::History);
    let mut runtime = runtime::Runtime::default();
    runtime.set_config(config.active_settings());
    let shared = Arc::new(Mutex::new(runtime));
    let worker = (!smoke).then(|| runtime::start(&shared));
    let shutdown = {
        let state = shared.clone();
        let cleanup = Rc::new(std::cell::Cell::new(Some(move || {
            if let Some(worker) = worker {
                worker.shutdown(&state);
            }
            drop(lock);
            drop(instance);
            drop(scratch);
        })));
        move || {
            if let Some(cleanup) = cleanup.take() {
                cleanup();
            }
        }
    };
    let on_quit = shutdown.clone();
    let ui_state = shared.clone();
    let application = gpui_kit::application();
    if !smoke {
        application.on_reopen(ui::reopen);
    }
    application
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            ui::install_prompts(cx);
            gpui_component::Theme::change(gpui_component::ThemeMode::Dark, None, cx);
            gpui_component::Theme::set_scrollbar_mode(
                gpui_component::scroll::ScrollbarMode::Always,
                cx,
            );
            // AppKit terminates inside the event loop. Finish synchronous
            // cleanup here, with a fallback for platforms where run returns.
            cx.on_app_quit(move |_| {
                on_quit();
                async {}
            })
            .detach();
            cx.on_window_closed(|cx, _| {
                #[cfg(target_os = "macos")]
                macos::allow_quit();
                cx.quit();
            })
            .detach();
            #[cfg(target_os = "macos")]
            let Some(quit_requests) = macos::intercept_quit() else {
                assert!(!smoke, "Could not register the macOS quit handler");
                show_error("Could not register the macOS quit handler.");
                cx.quit();
                return;
            };
            let mut options = WindowOptions {
                show: !smoke,
                focus: !smoke,
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1024.), px(768.)),
                    cx,
                ))),
                window_min_size: Some(size(px(700.), px(400.))),
                ..gpui_component::TitleBar::window_options()
            };
            if cfg!(target_os = "macos")
                && let Some(titlebar) = &mut options.titlebar
            {
                titlebar.traffic_light_position = Some(gpui::point(px(16.), px(16.)));
            }
            let opening = gpui_kit::open_window(options, cx, move |window, cx| {
                window.set_window_title("OscGoesBrrr");
                cx.new(|cx| {
                    let desktop = ui::Desktop::new(config, history, ui_state, window, cx);
                    #[cfg(target_os = "macos")]
                    ui::Desktop::listen_for_quit(quit_requests, window, cx);
                    if let Some(activation) = activation {
                        desktop.start_polling(
                            move || {
                                activation
                                    .upgrade()
                                    .is_some_and(|app| app.focus_requested())
                            },
                            cx,
                        );
                    }
                    desktop
                })
            });
            cx.spawn(async move |cx| {
                let result = opening.await;
                #[cfg(feature = "preview")]
                if smoke && let Ok((window, view)) = &result {
                    ui::preview::preview(*window, view, cx).await;
                }
                if let Err(error) = result {
                    if smoke {
                        panic!("{error:#}")
                    }
                    show_error(&error.to_string());
                    #[cfg(target_os = "macos")]
                    macos::allow_quit();
                    cx.update(|cx| cx.quit());
                } else if smoke {
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    shutdown();
    let install = shared.lock().unwrap().install_after_exit.take();
    if let Some(install) = install {
        install()?;
    }
    Ok(())
}

fn show_error(message: &str) {
    rfd::MessageDialog::new()
        .set_title("OscGoesBrrr")
        .set_level(rfd::MessageLevel::Error)
        .set_description(message)
        .show();
}

fn main() {
    let smoke = std::env::args().any(|a| a == "--smoke-test");
    if let Err(e) = launch(smoke) {
        if !smoke {
            show_error(&format!("{e:#}"))
        }
        std::process::exit(1);
    }
}
