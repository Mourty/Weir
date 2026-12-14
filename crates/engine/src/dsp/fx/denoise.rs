//! Speech noise suppression, with a choice of suppressor ([`Suppressor`]):
//! RNNoise 0.2 from Xiph's C library (`weir-rnnoise`), RNNoise's 2017
//! network in pure Rust (`nnnoiseless`), and WebRTC's suppressor in pure
//! Rust (`sonora`). All three work on 10 ms frames at 48 kHz.

use super::step_towards;
use crate::dsp::params::RtCell;
use nnnoiseless::DenoiseState;
use sonora::config::{NoiseSuppression, NoiseSuppressionLevel};
use sonora::{AudioProcessing, Config, StreamConfig};
use weir_protocol::{Denoise, Suppressor};
use weir_rnnoise::Rnnoise;

/// Samples in one frame: 10 ms at 48 kHz.
const FRAME: usize = DenoiseState::FRAME_SIZE;
const _: () = assert!(weir_rnnoise::FRAME == FRAME);
/// Both RNNoises work on samples scaled like 16-bit integers.
const PCM_SCALE: f32 = 32768.0;
/// Frames of input kept: as many as the slowest suppressor delays its strip
/// by, the frame being collected included.
const HISTORY: usize = 3;
const _: () = assert!(Suppressor::Rnnoise2024.delay_frames() == HISTORY);
/// WebRTC's noise suppressor for one channel.
///
/// It splits the audio into three bands, cleans the lowest (up to 8 kHz,
/// where a voice is) and turns the others down by as much. Its output is a
/// whole frame behind its input in that lowest band, as RNNoise 2017's is;
/// the bands above come about 3 ms sooner, a quirk of its filters.
struct WebRtc {
    apm: AudioProcessing,
}

impl WebRtc {
    fn new() -> Self {
        let config = Config {
            // "High" (about 18 dB), what voice calls use; the amount control
            // takes it lower.
            noise_suppression: Some(NoiseSuppression {
                level: NoiseSuppressionLevel::High,
                ..Default::default()
            }),
            ..Default::default()
        };
        let apm = AudioProcessing::builder()
            .config(config)
            .capture_config(StreamConfig::new(Denoise::SAMPLE_RATE, 1))
            .build();
        let mut w = Self { apm };
        // Its first frame sets up its buffers, which allocates: do that
        // here, not on the real-time thread.
        w.process(&mut [0.0; FRAME], &[0.0; FRAME]);
        w
    }

    /// One frame, both at full scale 1.
    fn process(&mut self, out: &mut [f32; FRAME], input: &[f32; FRAME]) {
        // It fails only for a format it does not take, and this one is
        // fixed; it then leaves `out` alone, which is no worse.
        let _ = self.apm.process_capture_f32(&[input], &mut [out]);
    }
}

/// The three suppressors, for one channel.
struct Suppressors {
    rnnoise_2024: Rnnoise,
    rnnoise_2017: Box<DenoiseState<'static>>,
    webrtc: WebRtc,
}

impl Suppressors {
    fn new() -> Self {
        Self {
            rnnoise_2024: Rnnoise::new(),
            rnnoise_2017: DenoiseState::new(),
            webrtc: WebRtc::new(),
        }
    }

    /// Run one frame of `input` (at 16-bit scale) through `which`, writing
    /// its output at full scale 1, `which.delay_frames() - 1` frames behind
    /// the input.
    fn process(&mut self, which: Suppressor, out: &mut [f32; FRAME], input: &[f32; FRAME]) {
        match which {
            Suppressor::Rnnoise2024 => {
                self.rnnoise_2024.process(out, input);
                out.iter_mut().for_each(|v| *v /= PCM_SCALE);
            }
            Suppressor::Rnnoise2017 => {
                self.rnnoise_2017.process_frame(out, input);
                out.iter_mut().for_each(|v| *v /= PCM_SCALE);
            }
            Suppressor::Webrtc => {
                let scaled: [f32; FRAME] = std::array::from_fn(|i| input[i] / PCM_SCALE);
                self.webrtc.process(out, &scaled);
            }
        }
    }
}

/// One channel of the noise suppressor.
struct DenoiseChan {
    suppressors: Suppressors,
    /// The last [`HISTORY`] frames of input at 16-bit scale, the one being
    /// collected among them: the suppressors' input, and the original
    /// signal, delayed to line up with their output.
    history: [[f32; FRAME]; HISTORY],
    /// The suppressor in use: its output for the last complete frame,
    /// being played out.
    output: [f32; FRAME],
    /// The same from the suppressor being left, while fading from it.
    leaving_output: [f32; FRAME],
}

/// Noise suppression for every channel of one strip. Created the first time
/// suppression is switched on and kept while the strip exists, so switching
/// it off can fade out rather than cut.
pub struct DenoiseBank {
    inner: RtCell<DenoiseInner>,
}

struct DenoiseInner {
    chans: Vec<DenoiseChan>,
    /// Where every channel's frame and ramps stand.
    at: Progress,
    /// True while the suppressor is not running at all.
    idle: bool,
}

/// Where a channel's frame and ramps stand, the same for every channel.
#[derive(Clone, Copy)]
struct Progress {
    /// Position inside the current frame.
    pos: usize,
    /// Which of `history` the current frame goes in.
    slot: usize,
    /// Current on/off crossfade (0 = bypassed), ramped.
    on: f32,
    /// Current wet/dry amount, ramped.
    amount: f32,
    /// The suppressor in use.
    using: Suppressor,
    /// The suppressor it is fading from, after a change.
    leaving: Option<Suppressor>,
    /// How far the fade from `leaving` to `using` is, 0 to 1.
    fade: f32,
}

impl DenoiseBank {
    /// A suppressor for `channels` channels, allocated here and never on the
    /// real-time thread. Each channel has all three suppressors, so choosing
    /// another needs nothing new.
    pub fn new(channels: usize) -> Self {
        let chans = (0..channels)
            .map(|_| DenoiseChan {
                suppressors: Suppressors::new(),
                history: [[0.0; FRAME]; HISTORY],
                output: [0.0; FRAME],
                leaving_output: [0.0; FRAME],
            })
            .collect();
        Self {
            inner: RtCell::new(DenoiseInner {
                chans,
                at: Progress {
                    pos: 0,
                    slot: 0,
                    on: 0.0,
                    amount: 1.0,
                    using: Suppressor::default(),
                    leaving: None,
                    fade: 1.0,
                },
                idle: true,
            }),
        }
    }

    /// Whether it has work to do this cycle: `wanted` on, or still fading
    /// out.
    ///
    /// # Safety
    /// Real-time thread only.
    pub(super) unsafe fn is_busy(&self, wanted: bool) -> bool {
        wanted || !self.inner.get_mut().idle
    }

    /// Suppress noise in `bufs` in place, `n` samples of each channel, with
    /// `denoise`'s suppressor, fading in or out as `wanted` says and mixing
    /// `denoise.amount` of the result with the original.
    ///
    /// # Safety
    /// Real-time thread only.
    pub(super) unsafe fn run(
        &self,
        bufs: &mut [Vec<f32>],
        n: usize,
        wanted: bool,
        denoise: &Denoise,
        ramp: usize,
    ) {
        let d = self.inner.get_mut();
        if d.idle {
            d.start(denoise.suppressor);
        }
        // Another suppressor chosen: it takes over at the end of the
        // current frame, once it has output for it, and fades in from the
        // old one. One change at a time.
        let at = d.at;
        let switch_to =
            (at.leaving.is_none() && denoise.suppressor != at.using).then_some(denoise.suppressor);
        let amount = denoise.amount;
        let on_target = if wanted { 1.0 } else { 0.0 };
        let on_step = (on_target - at.on) / ramp as f32;
        let amount_step = (amount - at.amount) / ramp as f32;
        let fade_step = 1.0 / ramp as f32;
        let mut end = at;
        // Every channel runs through the same frame position, ramps and
        // change, so each starts from where the cycle started and they all
        // end alike.
        for (ch, buf) in d.chans.iter_mut().zip(bufs.iter_mut()) {
            let mut p = at;
            let mut switch_to = switch_to;
            for x in buf[..n].iter_mut() {
                p.on = step_towards(p.on, on_target, on_step);
                p.amount = step_towards(p.amount, amount, amount_step);
                if p.leaving.is_some() {
                    p.fade = step_towards(p.fade, 1.0, fade_step);
                }
                let dry = *x;
                let mut processed = ch.processed(&p, p.using, &ch.output);
                if let Some(old) = p.leaving {
                    let before = ch.processed(&p, old, &ch.leaving_output);
                    processed = before + (processed - before) * p.fade;
                }
                ch.history[p.slot][p.pos] = dry * PCM_SCALE;
                *x = dry + (processed - dry) * p.on;
                p.pos += 1;
                if p.pos == FRAME {
                    if let Some(new) = switch_to.take() {
                        ch.start_using(new, p.slot);
                        p.leaving = Some(p.using);
                        p.using = new;
                        p.fade = 0.0;
                    }
                    let frame = &ch.history[p.slot];
                    ch.suppressors.process(p.using, &mut ch.output, frame);
                    if let Some(old) = p.leaving {
                        ch.suppressors.process(old, &mut ch.leaving_output, frame);
                    }
                    p.pos = 0;
                    p.slot = (p.slot + 1) % HISTORY;
                }
            }
            end = p;
        }
        if end.fade >= 1.0 {
            end.leaving = None;
        }
        d.at = end;
        if !wanted && d.at.on == 0.0 {
            d.idle = true;
        }
    }
}

impl DenoiseInner {
    /// Start (again) with `which`: forget whatever was left from last time,
    /// or it would play out as a snippet of old audio.
    fn start(&mut self, which: Suppressor) {
        self.at = Progress {
            pos: 0,
            slot: 0,
            on: self.at.on,
            amount: self.at.amount,
            using: which,
            leaving: None,
            fade: 1.0,
        };
        for ch in self.chans.iter_mut() {
            ch.history = [[0.0; FRAME]; HISTORY];
            ch.output = [0.0; FRAME];
            // The suppressor's own memory of the frames it last heard goes
            // the same way.
            let mut scrap = [0.0; FRAME];
            for _ in 1..which.delay_frames() {
                ch.suppressors.process(which, &mut scrap, &[0.0; FRAME]);
            }
        }
        self.idle = false;
    }
}

impl DenoiseChan {
    /// What `which` makes of the sample at `p`, from its `output`, mixed
    /// with the original, delayed as much, by the amount.
    fn processed(&self, p: &Progress, which: Suppressor, output: &[f32; FRAME]) -> f32 {
        // The frame `delay_frames` back from the one being collected; when
        // that is all the history, it is the one about to be written over.
        let back = which.delay_frames() % HISTORY;
        let delayed = self.history[(p.slot + HISTORY - back) % HISTORY][p.pos] / PCM_SCALE;
        delayed + (output[p.pos] - delayed) * p.amount
    }

    /// Get `which` ready to take over at the end of the frame in `slot`, just
    /// collected: run the two frames before it through it, so what it
    /// remembers is this audio and not whatever it heard when last used.
    fn start_using(&mut self, which: Suppressor, slot: usize) {
        let mut scrap = [0.0; FRAME];
        for back in [2, 1] {
            let frame = &self.history[(slot + HISTORY - back) % HISTORY];
            self.suppressors.process(which, &mut scrap, frame);
        }
    }
}

/// A suppressor to warm up with, made on another thread; see
/// [`warm_up_denoise`].
pub fn new_warm_up_state() -> Box<DenoiseState<'static>> {
    DenoiseState::new()
}

/// Run a throwaway frame through a suppressor on the current thread.
///
/// The FFT library behind nnnoiseless sets up its tables and scratch space
/// per thread, the first time it runs there. Doing that on the real-time
/// thread at a moment of our choosing (the engine's first cycle, while
/// everything is still fading in from silence) keeps it from happening
/// later, in the middle of someone talking. The other two suppressors keep
/// nothing per thread.
pub fn warm_up_denoise(state: &mut DenoiseState<'static>) {
    let input = [0.0f32; FRAME];
    let mut output = [0.0f32; FRAME];
    state.process_frame(&mut output, &input);
}
