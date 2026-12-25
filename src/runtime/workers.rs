//! Register built-in services before starting any threads. Discovery and
//! periodic diagnostics share one background worker across all plugins.
use super::{
    Shared,
    diagnostics::{self, Probe},
    discovery::{self, Browser},
};
use crate::plugins::{self, OutputPlugin};
use std::{
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Services {
    pub background: Vec<fn(Shared)>,
    pub browsers: Vec<Browser>,
    pub probes: Vec<Probe>,
}

pub fn start(shared: &Shared) -> Workers {
    let mut services = Services::default();
    for plugin in plugins::ALL {
        plugin.register(&mut services);
    }
    if option_env!("OGB_RELEASE_VERSION").is_some() {
        services.background.extend(crate::update::workers());
    }
    let spawn = |run: fn(Shared)| {
        let state = shared.clone();
        thread::spawn(move || run(state))
    };
    let mut background: Vec<_> = services.background.into_iter().map(spawn).collect();
    let state = shared.clone();
    background.push(thread::spawn(move || {
        let daemon = discovery::start(&state, services.browsers);
        diagnostics::run(state, services.probes);
        if let Some(service) = daemon {
            let _ = service.shutdown();
        }
    }));
    let outputs = plugins::outputs()
        .map(|plugin| {
            let state = shared.clone();
            OutputWorker {
                plugin,
                handle: thread::spawn(move || plugin.run(state)),
            }
        })
        .collect();
    Workers {
        outputs,
        background,
    }
}

struct OutputWorker {
    handle: thread::JoinHandle<()>,
    plugin: &'static dyn OutputPlugin,
}

pub struct Workers {
    outputs: Vec<OutputWorker>,
    background: Vec<thread::JoinHandle<()>>,
}

impl Workers {
    pub fn shutdown(mut self, shared: &Shared) {
        let mut active = Vec::new();
        let unclaimed = {
            let mut state = shared.lock().unwrap();
            state.quit = true;
            state.update_watch.cancel();
            for plugin in plugins::ALL {
                plugin.cancel_io(&mut state);
            }
            for worker in self.outputs {
                if worker.plugin.connected(&state) {
                    active.push(worker.handle);
                } else {
                    self.background.push(worker.handle);
                }
            }
            state.update.take()
        };
        for worker in self.background.iter().chain(&active) {
            worker.thread().unpark();
        }
        // Cleaning an entire staged bundle can take time. Let device workers
        // acquire the runtime lock and stop concurrently.
        drop(unclaimed);
        // Active sessions must finish sending stop commands. A connection
        // attempt still resolving a hostname has no device to stop.
        for worker in active {
            let _ = worker.join();
        }
        let deadline = Instant::now() + Duration::from_millis(350);
        while self.background.iter().any(|w| !w.is_finished()) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        for worker in self.background {
            if worker.is_finished() {
                let _ = worker.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_cleans_unclaimed_updates_without_running_them() {
        use crate::update::{Installation, Update};
        let shared = Shared::default();
        let stage = tempfile::tempdir().unwrap();
        let path = stage.path().to_owned();
        shared.lock().unwrap().update = Some(Update::ready(
            "2.0.0".into(),
            Installation::BeforeQuit(Box::new(move || {
                drop(stage);
                panic!("unconfirmed update was launched");
            })),
        ));
        Workers {
            outputs: vec![],
            background: vec![],
        }
        .shutdown(&shared);
        assert!(!path.exists());
        assert!(shared.lock().unwrap().install_after_exit.is_none());
    }

    #[test]
    fn shutdown_wakes_idle_workers_and_bounds_pending_io() {
        let shared = Shared::default();
        shared.lock().unwrap().outputs.intiface.uri = Some("test".into());
        let state = shared.clone();
        let devices = thread::spawn(move || {
            while !state.lock().unwrap().quit {
                thread::park_timeout(Duration::from_secs(2));
            }
        });
        let (release, slow) = std::sync::mpsc::channel::<()>();
        let pending = thread::spawn(move || {
            let _ = slow.recv_timeout(Duration::from_secs(3));
        });
        let workers = Workers {
            outputs: vec![OutputWorker {
                handle: devices,
                plugin: &plugins::intiface::Intiface,
            }],
            background: vec![pending],
        };
        let start = Instant::now();
        workers.shutdown(&shared);
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(shared.lock().unwrap().quit);
        release.send(()).unwrap();
    }
}
