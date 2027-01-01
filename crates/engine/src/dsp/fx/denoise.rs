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
/// How many frames the suppressor stays open after the last frame the
/// speech detector called speech: Easy Effects' default 20 ms release.
const RELEASE_FRAMES: i32 = 2;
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
            // "High" (about 18 dB), what voice calls use.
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

    /// Clear whatever `which` remembers from before, when it can do so
    /// without allocating. RNNoise 2024 clears its whole state; the other
    /// two are flushed by the frames `start` and `start_using` feed them.
    fn reset(&mut self, which: Suppressor) {
        if let Suppressor::Rnnoise2024 = which {
            self.rnnoise_2024.reset();
        }
    }

    /// Run one frame of `input` (at 16-bit scale) through `which`, writing
    /// its output at full scale 1, `which.delay_frames() - 1` frames behind
    /// the input. Returns the speech probability the RNNoise suppressors
    /// see in the frame, or `None` for WebRTC, which has none.
    fn process(
        &mut self,
        which: Suppressor,
        out: &mut [f32; FRAME],
        input: &[f32; FRAME],
    ) -> Option<f32> {
        match which {
            Suppressor::Rnnoise2024 => {
                let vad = self.rnnoise_2024.process(out, input);
                out.iter_mut().for_each(|v| *v /= PCM_SCALE);
                Some(vad)
            }
            Suppressor::Rnnoise2017 => {
                let vad = self.rnnoise_2017.process_frame(out, input);
                out.iter_mut().for_each(|v| *v /= PCM_SCALE);
                Some(vad)
            }
            Suppressor::Webrtc => {
                let scaled: [f32; FRAME] = std::array::from_fn(|i| input[i] / PCM_SCALE);
                self.webrtc.process(out, &scaled);
                None
            }
        }
    }
}

/// One channel of the noise suppressor.
struct DenoiseChan {
    suppressors: Suppressors,
    /// The last [`HISTORY`] frames of input at 16-bit scale, the one being
    /// collected among them: the suppressors' input, kept so a newly chosen
    /// suppressor can be warmed with the audio just before it.
    history: [[f32; FRAME]; HISTORY],
    /// The suppressor in use: its output for the last complete frame,
    /// being played out.
    output: [f32; FRAME],
    /// The same from the suppressor being left, while fading from it.
    leaving_output: [f32; FRAME],
    /// How many frames the suppressor in use still stays open after the
    /// last frame its speech detector called speech; negative means gated.
    using_grace: i32,
    /// The same for the suppressor being left.
    leaving_grace: i32,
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
                using_grace: RELEASE_FRAMES,
                leaving_grace: RELEASE_FRAMES,
            })
            .collect();
        Self {
            inner: RtCell::new(DenoiseInner {
                chans,
                at: Progress {
                    pos: 0,
                    slot: 0,
                    on: 0.0,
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
    /// `denoise`'s suppressor, fading in or out as `wanted` says and gating
    /// frames below `denoise.threshold` to silence. The gate works like
    /// Easy Effects': RNNoise's speech probability is compared with the
    /// threshold, and the suppressor stays open for [`RELEASE_FRAMES`]
    /// frames after the last speech frame.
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
        let threshold = denoise.threshold;
        let on_target = if wanted { 1.0 } else { 0.0 };
        let on_step = (on_target - at.on) / ramp as f32;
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
                if p.leaving.is_some() {
                    p.fade = step_towards(p.fade, 1.0, fade_step);
                }
                let dry = *x;
                let mut processed = ch.output[p.pos];
                if p.leaving.is_some() {
                    let before = ch.leaving_output[p.pos];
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
                        ch.leaving_grace = ch.using_grace;
                        ch.using_grace = RELEASE_FRAMES;
                    }
                    let frame = &ch.history[p.slot];
                    let vad = ch.suppressors.process(p.using, &mut ch.output, frame);
                    gate_output(&mut ch.output, &mut ch.using_grace, vad, threshold);
                    if let Some(old) = p.leaving {
                        let vad = ch.suppressors.process(old, &mut ch.leaving_output, frame);
                        gate_output(
                            &mut ch.leaving_output,
                            &mut ch.leaving_grace,
                            vad,
                            threshold,
                        );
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
            using: which,
            leaving: None,
            fade: 1.0,
        };
        for ch in self.chans.iter_mut() {
            ch.history = [[0.0; FRAME]; HISTORY];
            ch.output = [0.0; FRAME];
            ch.leaving_output = [0.0; FRAME];
            ch.using_grace = RELEASE_FRAMES;
            ch.leaving_grace = RELEASE_FRAMES;
            // Clear what the suppressor remembers from before, then flush
            // its frame delay with zeros.
            ch.suppressors.reset(which);
            let mut scrap = [0.0; FRAME];
            for _ in 1..which.delay_frames() {
                let _ = ch.suppressors.process(which, &mut scrap, &[0.0; FRAME]);
            }
        }
        self.idle = false;
    }
}

impl DenoiseChan {
    /// Get `which` ready to take over at the end of the frame in `slot`, just
    /// collected: run the two frames before it through it, so what it
    /// remembers is this audio and not whatever it heard when last used.
    fn start_using(&mut self, which: Suppressor, slot: usize) {
        self.suppressors.reset(which);
        let mut scrap = [0.0; FRAME];
        for back in [2, 1] {
            let frame = &self.history[(slot + HISTORY - back) % HISTORY];
            let _ = self.suppressors.process(which, &mut scrap, frame);
        }
    }
}

/// Gate one output frame the way Easy Effects does: keep it while the
/// speech probability is at or above `threshold`, hold it open for
/// [`RELEASE_FRAMES`] frames after the last time it was, and silence it
/// otherwise. WebRTC has no speech probability (`None`), so its frames are
/// left alone.
fn gate_output(out: &mut [f32; FRAME], grace: &mut i32, vad: Option<f32>, threshold: f32) {
    let Some(vad) = vad else {
        return;
    };
    if vad >= threshold {
        *grace = RELEASE_FRAMES;
    }
    if *grace >= 0 {
        *grace -= 1;
    } else {
        out.fill(0.0);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_gate_holds_then_silences() {
        let mut out = [1.0; FRAME];
        let mut grace = RELEASE_FRAMES;
        // Starting open as Easy Effects does, the initial grace keeps the
        // first few frames even before speech is heard.
        for _ in 0..=RELEASE_FRAMES {
            out.fill(1.0);
            gate_output(&mut out, &mut grace, Some(0.0), 0.5);
            assert_eq!(out[0], 1.0);
        }
        out.fill(1.0);
        gate_output(&mut out, &mut grace, Some(0.0), 0.5);
        assert_eq!(out[0], 0.0);

        // Speech opens the gate at once and holds it for the release.
        for _ in 0..=RELEASE_FRAMES {
            out.fill(1.0);
            gate_output(&mut out, &mut grace, Some(0.8), 0.5);
            assert_eq!(out[0], 1.0);
        }
        for _ in 0..RELEASE_FRAMES {
            out.fill(1.0);
            gate_output(&mut out, &mut grace, Some(0.0), 0.5);
            assert_eq!(out[0], 1.0);
        }
        out.fill(1.0);
        gate_output(&mut out, &mut grace, Some(0.0), 0.5);
        assert_eq!(out[0], 0.0);
    }

    #[test]
    fn threshold_zero_keeps_every_frame() {
        let mut out = [1.0; FRAME];
        let mut grace = -1;
        gate_output(&mut out, &mut grace, Some(0.0), 0.0);
        assert_eq!(out[0], 1.0);
    }

    #[test]
    fn threshold_gate_leaves_webrtc_alone() {
        let mut out = [1.0; FRAME];
        let mut grace = -1;
        gate_output(&mut out, &mut grace, None, 1.0);
        assert_eq!(out[0], 1.0);
    }
}
