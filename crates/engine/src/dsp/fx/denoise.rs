//! Speech noise suppression, with a choice of suppressor ([`Suppressor`]):
//! RNNoise 0.2 from Xiph's C library (`weir-rnnoise`), RNNoise's 2017
//! network in pure Rust (`nnnoiseless`), and WebRTC's suppressor in pure
//! Rust (`sonora`). All three work on 10 ms frames at 48 kHz.

use super::{flush_denormals, reach_99, step_towards};
use crate::dsp::params::RtCell;
use nnnoiseless::DenoiseState;
use sonora::config::{NoiseSuppression, NoiseSuppressionLevel};
use sonora::{AudioProcessing, Config, StreamConfig};
use std::sync::atomic::{AtomicU32, Ordering};
use weir_protocol::{
    linear_to_db, Denoise, Suppressor, VoiceGate, VoiceMeter, VOICE_GATE_HYSTERESIS,
};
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
    /// suppressor can be warmed with the audio just before it, and the
    /// original, delayed to line up with what the suppressor gives back.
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
    /// How sure the suppressor was that it heard a voice, at most, since
    /// the meters last read it: an `f32`'s bits, which compare as numbers
    /// while it is not negative.
    voice_peak: AtomicU32,
    /// The voice gate's gain right now, an `f32`'s bits.
    gate_gain: AtomicU32,
}

struct DenoiseInner {
    chans: Vec<DenoiseChan>,
    /// Where every channel's frame and ramps stand.
    at: Progress,
    /// The voice gate, the same for every channel.
    gate: VoiceEnvelope,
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
    /// Current amount, ramped.
    amount: f32,
    /// The suppressor in use.
    using: Suppressor,
    /// The suppressor it is fading from, after a change.
    leaving: Option<Suppressor>,
    /// How far the fade from `leaving` to `using` is, 0 to 1.
    fade: f32,
}

/// The voice gate's state. Whether it hears a voice is settled once a
/// frame, from the suppressor's verdict on the frame it has just given
/// back, which is the one played out next; its gain moves every sample,
/// opening and closing as smoothly as the noise gate's.
#[derive(Clone, Copy)]
struct VoiceEnvelope {
    /// Whether the last frame held a voice, as the gate judges it.
    voice: bool,
    /// Whether the gate is open, or holding open.
    open: bool,
    /// Samples left before a gate that lost the voice starts to close.
    hold_left: usize,
    /// Gain applied right now, between the range and 1.
    gain: f32,
}

impl VoiceEnvelope {
    const OPEN: Self = Self {
        voice: true,
        open: true,
        hold_left: 0,
        gain: 1.0,
    };

    /// Judge a frame: `heard` is how sure the suppressor is that it holds a
    /// voice, or `None` from one that cannot tell, which keeps the gate
    /// open.
    fn judge(&mut self, gate: &VoiceTimes, heard: Option<f32>) {
        self.voice = match heard {
            None => true,
            Some(v) => v >= gate.open_at || (self.open && v >= gate.close_at),
        };
    }

    /// The gain for the next sample.
    fn step(&mut self, gate: &VoiceTimes) -> f32 {
        if !gate.enabled || self.voice {
            self.open = true;
            self.hold_left = gate.hold;
        } else if self.hold_left > 0 {
            self.hold_left -= 1;
        } else {
            self.open = false;
        }
        let target = if self.open { 1.0 } else { gate.floor };
        let c = if target > self.gain {
            gate.attack
        } else {
            gate.release
        };
        self.gain += (target - self.gain) * c;
        if (self.gain - target).abs() < 1e-6 {
            self.gain = target;
        }
        self.gain
    }
}

/// A voice gate's settings as the samples need them.
struct VoiceTimes {
    enabled: bool,
    open_at: f32,
    close_at: f32,
    /// The gain while closed.
    floor: f32,
    /// Per-sample smoothing toward open and toward closed.
    attack: f32,
    release: f32,
    /// Samples to stay open after the voice stops.
    hold: usize,
}

impl VoiceTimes {
    fn of(gate: &VoiceGate) -> Self {
        let fs = Denoise::SAMPLE_RATE as f32;
        Self {
            enabled: gate.enabled,
            open_at: gate.threshold,
            close_at: (gate.threshold - VOICE_GATE_HYSTERESIS).max(0.0),
            floor: if gate.range_db <= -90.0 {
                0.0
            } else {
                10f32.powf(gate.range_db / 20.0)
            },
            attack: reach_99(gate.attack_ms.max(0.01), fs),
            release: reach_99(gate.release_ms.max(0.01), fs),
            hold: (gate.hold_ms * 0.001 * fs) as usize,
        }
    }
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
                gate: VoiceEnvelope::OPEN,
                idle: true,
            }),
            voice_peak: AtomicU32::new(0),
            gate_gain: AtomicU32::new(1.0f32.to_bits()),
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

    /// Read what the voice gate hears and does, resetting the peak.
    pub fn take_voice_meter(&self) -> VoiceMeter {
        VoiceMeter {
            voice: f32::from_bits(self.voice_peak.swap(0, Ordering::Relaxed)),
            reduction_db: linear_to_db(f32::from_bits(self.gate_gain.load(Ordering::Relaxed)))
                .min(0.0),
        }
    }

    /// Suppress noise in `bufs` in place, `n` samples of each channel, with
    /// `denoise`'s suppressor and amount, fading in or out as `wanted`
    /// says, and with its voice gate.
    ///
    /// It goes a frame at a time across every channel, so that each frame
    /// of every channel is judged before any channel plays it: the voice
    /// gate opens for a voice in any channel and moves every channel alike,
    /// as the noise gate does, keeping a stereo image still.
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
        let mut switch_to = (d.at.leaving.is_none() && denoise.suppressor != d.at.using)
            .then_some(denoise.suppressor);
        let amount = denoise.amount;
        let on_target = if wanted { 1.0 } else { 0.0 };
        let on_step = (on_target - d.at.on) / ramp as f32;
        let amount_step = (amount - d.at.amount) / ramp as f32;
        let fade_step = 1.0 / ramp as f32;
        let gate = VoiceTimes::of(&denoise.voice_gate);
        let mut heard_most = f32::NAN;
        let mut k = 0;
        while k < n {
            let seg = (n - k).min(FRAME - d.at.pos);
            // Every channel runs through the same samples, ramps and gate,
            // so each starts from where the segment started and they all
            // end alike.
            let (at, env) = (d.at, d.gate);
            let (mut at_end, mut env_end) = (at, env);
            for (ch, buf) in d.chans.iter_mut().zip(bufs.iter_mut()) {
                let (mut p, mut e) = (at, env);
                for x in buf[k..k + seg].iter_mut() {
                    p.on = step_towards(p.on, on_target, on_step);
                    p.amount = step_towards(p.amount, amount, amount_step);
                    if p.leaving.is_some() {
                        p.fade = step_towards(p.fade, 1.0, fade_step);
                    }
                    let open = e.step(&gate);
                    let dry = *x;
                    let mut processed = ch.processed(&p, p.using, &ch.output);
                    if let Some(old) = p.leaving {
                        let before = ch.processed(&p, old, &ch.leaving_output);
                        processed = before + (processed - before) * p.fade;
                    }
                    ch.history[p.slot][p.pos] = dry * PCM_SCALE;
                    *x = dry + (processed * open - dry) * p.on;
                    p.pos += 1;
                }
                (at_end, env_end) = (p, e);
            }
            d.at = at_end;
            d.gate = env_end;
            k += seg;
            if d.at.pos == FRAME {
                let heard = d.next_frame(switch_to.take());
                d.gate.judge(&gate, heard);
                if let Some(v) = heard {
                    heard_most = if heard_most.is_nan() {
                        v
                    } else {
                        heard_most.max(v)
                    };
                }
            }
        }
        if d.at.fade >= 1.0 {
            d.at.leaving = None;
        }
        flush_denormals([&mut d.gate.gain]);
        if !heard_most.is_nan() {
            self.voice_peak
                .fetch_max(heard_most.max(0.0).to_bits(), Ordering::Relaxed);
        }
        self.gate_gain
            .store(d.gate.gain.to_bits(), Ordering::Relaxed);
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
        self.gate = VoiceEnvelope::OPEN;
        for ch in self.chans.iter_mut() {
            ch.history = [[0.0; FRAME]; HISTORY];
            ch.output = [0.0; FRAME];
            ch.leaving_output = [0.0; FRAME];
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

    /// A frame is complete in every channel: change suppressor if asked,
    /// run it, and move on to the next frame. Returns how sure the
    /// suppressor in use is, at most over the channels, that the frame it
    /// gave back holds a voice, or `None` if it cannot tell.
    fn next_frame(&mut self, switch_to: Option<Suppressor>) -> Option<f32> {
        let slot = self.at.slot;
        if let Some(new) = switch_to {
            for ch in self.chans.iter_mut() {
                ch.start_using(new, slot);
            }
            self.at.leaving = Some(self.at.using);
            self.at.using = new;
            self.at.fade = 0.0;
        }
        let mut heard: Option<f32> = None;
        for ch in self.chans.iter_mut() {
            let frame = &ch.history[slot];
            if let Some(v) = ch.suppressors.process(self.at.using, &mut ch.output, frame) {
                heard = Some(heard.map_or(v, |h| h.max(v)));
            }
            if let Some(old) = self.at.leaving {
                let _ = ch.suppressors.process(old, &mut ch.leaving_output, frame);
            }
        }
        self.at.pos = 0;
        self.at.slot = (slot + 1) % HISTORY;
        heard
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
        self.suppressors.reset(which);
        let mut scrap = [0.0; FRAME];
        for back in [2, 1] {
            let frame = &self.history[(slot + HISTORY - back) % HISTORY];
            let _ = self.suppressors.process(which, &mut scrap, frame);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn times(threshold: f32) -> VoiceTimes {
        VoiceTimes::of(&VoiceGate {
            enabled: true,
            threshold,
            ..VoiceGate::OFF
        })
    }

    /// Run `frames` frames of the envelope, judging each with `heard`,
    /// and return the gain at the end of each.
    fn run(e: &mut VoiceEnvelope, t: &VoiceTimes, heard: Option<f32>, frames: usize) -> Vec<f32> {
        (0..frames)
            .map(|_| {
                let mut g = 0.0;
                for _ in 0..FRAME {
                    g = e.step(t);
                }
                e.judge(t, heard);
                g
            })
            .collect()
    }

    #[test]
    fn the_voice_gate_holds_then_closes_smoothly() {
        let t = times(0.5);
        let mut e = VoiceEnvelope::OPEN;
        // No voice: it holds open 150 ms, then fades out over the release.
        let gains = run(&mut e, &t, Some(0.1), 60);
        assert_eq!(gains[14], 1.0, "held through 150 ms");
        assert!(gains[16] > 0.0 && gains[16] < 1.0, "fading, not cut");
        assert_eq!(*gains.last().unwrap(), 0.0, "closed after the release");
        // A voice opens it within the attack.
        let gains = run(&mut e, &t, Some(0.9), 2);
        assert!(gains[1] > 0.99);
    }

    #[test]
    fn a_voice_near_the_threshold_keeps_it_open() {
        let t = times(0.5);
        let mut e = VoiceEnvelope::OPEN;
        // Once open, it takes a fall of more than the hysteresis to close.
        let gains = run(&mut e, &t, Some(0.45), 60);
        assert!(gains.iter().all(|&g| g == 1.0));
        let gains = run(&mut e, &t, Some(0.35), 60);
        assert_eq!(*gains.last().unwrap(), 0.0);
        // Closed, it opens only at the threshold itself.
        let gains = run(&mut e, &t, Some(0.45), 10);
        assert_eq!(*gains.last().unwrap(), 0.0);
    }

    #[test]
    fn the_voice_gate_stays_open_when_off_or_deaf() {
        let mut e = VoiceEnvelope::OPEN;
        let off = VoiceTimes::of(&VoiceGate::OFF);
        assert!(run(&mut e, &off, Some(0.0), 60).iter().all(|&g| g == 1.0));
        // WebRTC cannot tell: a suppressor with no verdict keeps it open.
        let t = times(1.0);
        assert!(run(&mut e, &t, None, 60).iter().all(|&g| g == 1.0));
    }

    #[test]
    fn a_range_turns_down_instead_of_silencing() {
        let t = VoiceTimes::of(&VoiceGate {
            enabled: true,
            range_db: -20.0,
            ..VoiceGate::OFF
        });
        let mut e = VoiceEnvelope::OPEN;
        let gains = run(&mut e, &t, Some(0.0), 60);
        assert!((linear_to_db(*gains.last().unwrap()) + 20.0).abs() < 0.01);
    }
}
