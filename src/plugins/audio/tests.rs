use crate::{
    config::defaults,
    plugins::{intiface::devices::devices, links::new_link},
    runtime::{Runtime, Settings},
    tests::{configured, fixture},
};
use serde_json::json;
use std::sync::{Arc, Mutex};

#[test]
fn system_audio_reopens_after_terminal_failure_and_stops_after_link_removal() {
    use flexaudio::{CaptureBackend, Event, MockBackend, Stream, core::backend::RawSink};
    use std::{
        thread,
        time::{Duration, Instant},
    };

    struct Disconnected(Option<Event>);
    impl CaptureBackend for Disconnected {
        fn native_format(&self) -> (u32, u16) {
            (48_000, 2)
        }
        fn start(&mut self, _: RawSink) -> flexaudio::Result<()> {
            self.0 = Some(Event::TerminalError {
                error: flexaudio::Error::DeviceLost,
            });
            Ok(())
        }
        fn poll_event(&mut self) -> Option<Event> {
            self.0.take()
        }
        fn stop(&mut self) {}
    }

    let config = Arc::new(Settings::new(&configured(new_link("systemAudio"))));
    let list = fixture(json!({"Vibrate":{"Value":[0,100]}}));
    let shared = Arc::new(Mutex::new(Runtime {
        config,
        ..Default::default()
    }));
    {
        let mut state = shared.lock().unwrap();
        state.outputs.intiface.devices = devices(&list, &state.config).unwrap();
    }
    let state = shared.clone();
    let worker = thread::spawn(move || {
        let mut first = Some(Disconnected(None));
        super::capture::run_with(state, |config| match first.take() {
            Some(backend) => Stream::open(config, Box::new(backend)),
            None => Stream::open(config, Box::new(MockBackend::new(48_000, 2, 440.))),
        });
    });
    let wait_for = |condition: fn(&Runtime) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !condition(&shared.lock().unwrap()) {
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    };
    let recovered = wait_for(|s| s.inputs.audio.is_some_and(|level| level.value > 0.));
    shared.lock().unwrap().config = Arc::new(Settings::new(&defaults()));
    let stopped = wait_for(|s| s.inputs.audio.is_none());
    shared.lock().unwrap().quit = true;
    worker.thread().unpark();
    worker.join().unwrap();
    let state = shared.lock().unwrap();
    assert!(recovered && stopped, "{:?}", state.logs);
    assert_eq!(
        state
            .logs
            .iter()
            .filter(|line| line.ends_with("Audio capture stopped"))
            .count(),
        1
    );
}
