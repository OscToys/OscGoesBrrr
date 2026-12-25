use super::{Audio, Level};
use crate::{plugins::Plugin, runtime::Shared};
use flexaudio::{ErrorKind, SourceKind, Stream, StreamConfig};
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex32};
use std::sync::Arc;
use std::{
    thread,
    time::{Duration, Instant},
};

const N: usize = 1024;

// Match AnalyserNode's Blackman window, unsmoothed dB range and byte quantization.
struct Analyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    weights: [f32; N],
    bins: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

impl Analyzer {
    fn new() -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(N);
        let weights = std::array::from_fn(|i| {
            let phase = std::f32::consts::TAU * i as f32 / N as f32;
            0.42 - 0.5 * phase.cos() + 0.08 * (phase * 2.).cos()
        });
        Self {
            bins: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            weights,
        }
    }

    fn level(&mut self, samples: &[f32; N]) -> f64 {
        let mut window = std::array::from_fn::<_, N, _>(|i| samples[i] * self.weights[i]);
        if self
            .fft
            .process_with_scratch(&mut window, &mut self.bins, &mut self.scratch)
            .is_err()
        {
            return 0.;
        }
        let peak = self.bins[..N / 2]
            .iter()
            .map(|z| z.norm())
            .fold(0., f32::max)
            / N as f32;
        let db = 20. * peak.log10();
        ((db + 50.) * 255. / 30.).clamp(0., 255.).floor() as f64 / 255.
    }
}

fn start_stream(
    state: &Shared,
    mut open: impl FnMut(StreamConfig) -> flexaudio::Result<Stream>,
) -> flexaudio::Result<Stream> {
    let mut start = |exclude_self| -> flexaudio::Result<Stream> {
        let mut stream = open(StreamConfig {
            kind: SourceKind::SystemLoopback,
            exclude_self,
            ..Default::default()
        })?;
        stream.start()?;
        Ok(stream)
    };

    // On Windows, excluding OGB selects WASAPI process loopback across all
    // outputs. The default endpoint alone can be silent while apps play elsewhere.
    if cfg!(windows) {
        match start(true) {
            Err(e) if e.kind() != ErrorKind::PermissionDenied => {
                state.lock().unwrap().log(format!(
                    "Audio capture across outputs unavailable, trying default output: {e}"
                ));
            }
            result => return result,
        }
    }
    start(false)
}

// Flexaudio supplies normalized interleaved frames. Keep the newest FFT
// window even when the OS delivered more than one chunk between polls.
fn append(samples: &mut [f32; N], data: &[f32], frames: usize) -> bool {
    if frames == 0 || data.len() < frames || !data.len().is_multiple_of(frames) {
        return false;
    }
    let channels = data.len() / frames;
    let count = frames.min(N);
    samples.rotate_left(count);
    for (dst, frame) in samples[N - count..]
        .iter_mut()
        .zip(data.chunks_exact(channels).skip(frames - count))
    {
        *dst = frame.iter().sum::<f32>() / channels as f32;
    }
    true
}

fn capture(state: &Shared, mut stream: Stream) -> flexaudio::Result<()> {
    state.lock().unwrap().log("Audio capture started");
    let mut analyzer = Analyzer::new();
    let mut samples = [0.; N];
    let mut last = Instant::now();
    let mut fresh = false;
    loop {
        {
            let s = state.lock().unwrap();
            if s.quit || !s.uses_input(Audio.id()) {
                break;
            }
        }
        while let Some(chunk) = stream.poll_chunk() {
            fresh |= append(&mut samples, &chunk.data, chunk.frames);
        }
        // Flexaudio recovers stalls itself. A terminal failure needs a new stream.
        if let Some(error) = stream.terminal_error() {
            return Err(error);
        }
        while let Some(event) = stream.poll_event() {
            state.lock().unwrap().log(format!("Audio {event:?}"))
        }
        if fresh && last.elapsed() >= Duration::from_millis(50) {
            let value = analyzer.level(&samples);
            last = Instant::now();
            state.lock().unwrap().inputs.audio = Some(Level {
                measured: last,
                value,
            });
            fresh = false;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    stream.stop();
    state.lock().unwrap().log("Audio capture stopped");
    Ok(())
}

pub fn run(state: Shared) {
    run_with(state, flexaudio::open);
}

pub(super) fn run_with(
    state: Shared,
    mut open: impl FnMut(StreamConfig) -> flexaudio::Result<Stream>,
) {
    loop {
        let needed = {
            let s = state.lock().unwrap();
            if s.quit {
                return;
            }
            s.uses_input(Audio.id())
        };
        if needed {
            let result = start_stream(&state, &mut open).and_then(|stream| capture(&state, stream));
            let mut s = state.lock().unwrap();
            s.inputs.audio = None;
            if let Err(e) = result {
                s.log(format!("Audio capture failed: {e}"));
            }
        }
        thread::park_timeout(Duration::from_secs(1));
    }
}

#[cfg(windows)]
#[test]
fn windows_audio_prefers_all_outputs_and_falls_back_on_unsupported_systems() {
    let mut modes = Vec::new();
    let mut stream = start_stream(&Shared::default(), |config| {
        assert_eq!(config.kind, SourceKind::SystemLoopback);
        modes.push(config.exclude_self);
        if config.exclude_self {
            return Err(flexaudio::Error::UnsupportedOsVersion);
        }
        Stream::open(config, Box::new(flexaudio::MockBackend::new(48_000, 2, 0.)))
    })
    .unwrap();
    stream.stop();
    assert_eq!(modes, [true, false]);
}

#[cfg(windows)]
#[test]
fn windows_audio_does_not_fall_back_on_permission_denial() {
    let result = start_stream(&Shared::default(), |config| {
        assert!(config.exclude_self);
        Err(flexaudio::Error::PermissionDenied {
            permission: flexaudio::Permission::SystemAudio,
            detail: String::new(),
        })
    });
    assert!(matches!(
        result,
        Err(flexaudio::Error::PermissionDenied { .. })
    ));
}

#[test]
fn capture_formats_and_stereo_cancellation() {
    use flexaudio::core::normalizer::Normalizer;
    let mut samples = [0.; N];
    let mut analyzer = Analyzer::new();
    for channels in [1, 2] {
        let mut normalizer = Normalizer::new(48_000, channels, Default::default()).unwrap();
        let input: Vec<_> = (0..1920)
            .flat_map(|i| {
                let value = (i as f32 * std::f32::consts::TAU / 32.).sin() * 0.05;
                std::iter::repeat_n(value, channels as usize)
            })
            .collect();
        normalizer.push(&input, 0).unwrap();
        for _ in 0..2 {
            let (data, _) = normalizer.pop_chunk().unwrap();
            assert!(append(&mut samples, &data, 960));
        }
        assert_eq!(analyzer.level(&samples), 88. / 255.);
    }
    let opposite: Vec<_> = samples.iter().flat_map(|s| [*s, -*s]).collect();
    assert!(append(&mut samples, &opposite, N));
    assert_eq!(analyzer.level(&samples), 0.);
    assert!(matches!(
        Normalizer::new(48_000, 6, Default::default()),
        Err(flexaudio::Error::UnsupportedFormat(_))
    ));
}

#[test]
fn silence_and_tone() {
    let mut analyzer = Analyzer::new();
    assert_eq!(analyzer.level(&[0.; N]), 0.);
    let samples = std::array::from_fn(|i| (i as f32 * std::f32::consts::TAU / 32.).sin());
    assert_eq!(analyzer.level(&samples), 1.);
}

#[test]
fn synthetic_audio_frames() {
    let mut analyzer = Analyzer::new();
    let samples = std::array::from_fn(|i| (i as f32 * std::f32::consts::TAU / 32.).sin() * 0.05);
    let start = Instant::now();
    for _ in 0..256 {
        let actual = analyzer.level(&samples);
        assert_eq!(actual, 88. / 255.);
    }
    println!("256 audio frames {:?}", start.elapsed());
}
