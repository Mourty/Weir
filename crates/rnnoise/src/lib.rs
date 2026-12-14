//! RNNoise 0.2, Xiph's speech noise suppressor, built from its C source.
//!
//! Weir's other RNNoise, the 2017 one, is the pure Rust `nnnoiseless`, which
//! cannot load this version's network: the network's shape changed. So this
//! one is the C library itself, from Xiph's 0.2 release, network included.

use std::ffi::{c_int, c_void};
use std::ptr::{null_mut, NonNull};

/// Samples in one frame: 10 ms at 48 kHz, the only rate RNNoise works at.
pub const FRAME: usize = 480;

/// RNNoise's own state, which it allocates and frees.
#[repr(C)]
struct DenoiseState {
    _private: [u8; 0],
}

extern "C" {
    fn rnnoise_get_frame_size() -> c_int;
    fn rnnoise_create(model: *mut c_void) -> *mut DenoiseState;
    fn rnnoise_init(st: *mut DenoiseState, model: *mut c_void) -> c_int;
    fn rnnoise_destroy(st: *mut DenoiseState);
    fn rnnoise_process_frame(st: *mut DenoiseState, out: *mut f32, input: *const f32) -> f32;
}

/// One channel of RNNoise 0.2 with its built-in network.
///
/// Like the 2017 version, it takes samples scaled like 16-bit integers
/// (full scale is 32768), and its output is two frames behind its input:
/// one frame for the overlap of its windows, and one because this version
/// looks a frame ahead before it settles how much to keep of each band.
pub struct Rnnoise {
    state: NonNull<DenoiseState>,
}

// SAFETY: the state is RNNoise's own allocation, reached only through this
// value, and RNNoise keeps nothing per thread: the network's weights are
// constant arrays it only reads.
unsafe impl Send for Rnnoise {}

impl Rnnoise {
    /// A suppressor using the network built into the library. This
    /// allocates, so make it away from the real-time thread.
    pub fn new() -> Self {
        // SAFETY: a null model means the built-in network.
        let state = unsafe { rnnoise_create(null_mut()) };
        Self {
            state: NonNull::new(state).expect("RNNoise could not set up its state"),
        }
    }

    /// Forget everything heard so far, as if just made. Allocates nothing.
    pub fn reset(&mut self) {
        // SAFETY: the state is ours, and with a null model `rnnoise_init`
        // only clears it and points it at the built-in network again.
        let ok = unsafe { rnnoise_init(self.state.as_ptr(), null_mut()) };
        debug_assert_eq!(ok, 0);
    }

    /// Suppress noise in one frame, writing the result two frames behind
    /// (see the type). Returns how likely the frame holds speech, 0 to 1.
    pub fn process(&mut self, out: &mut [f32; FRAME], input: &[f32; FRAME]) -> f32 {
        // SAFETY: both buffers hold the FRAME samples RNNoise reads and
        // writes, which `frame_size_matches` checks against the library.
        unsafe { rnnoise_process_frame(self.state.as_ptr(), out.as_mut_ptr(), input.as_ptr()) }
    }
}

impl Default for Rnnoise {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Rnnoise {
    fn drop(&mut self) {
        // SAFETY: made by `rnnoise_create` and never freed before.
        unsafe { rnnoise_destroy(self.state.as_ptr()) }
    }
}

/// The frame size the library was built with.
pub fn frame_size() -> usize {
    // SAFETY: a plain query.
    unsafe { rnnoise_get_frame_size() as usize }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_size_matches() {
        assert_eq!(frame_size(), FRAME);
    }

    /// A noisy tone at 16-bit scale: `n` frames of a 220 Hz tone with
    /// harmonics under white noise.
    fn noisy(frames: usize, seed: &mut u32) -> Vec<f32> {
        (0..frames * FRAME)
            .map(|i| {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (*seed >> 8) as f32 / (1 << 24) as f32 - 0.5;
                let t = i as f32 / 48_000.0;
                let tone: f32 = (1..6)
                    .map(|h| (std::f32::consts::TAU * 220.0 * h as f32 * t).sin() / h as f32)
                    .sum();
                (0.2 * tone + 0.1 * noise) * 32768.0
            })
            .collect()
    }

    #[test]
    fn noise_alone_goes_quiet() {
        let mut rn = Rnnoise::new();
        let mut seed: u32 = 1;
        let mut out = [0.0; FRAME];
        let mut energy_in = 0.0;
        let mut energy_out = 0.0;
        for k in 0..300 {
            let frame: [f32; FRAME] = std::array::from_fn(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((seed >> 8) as f32 / (1 << 24) as f32 - 0.5) * 3000.0
            });
            rn.process(&mut out, &frame);
            if k >= 100 {
                energy_in += frame.iter().map(|x| x * x).sum::<f32>();
                energy_out += out.iter().map(|x| x * x).sum::<f32>();
            }
        }
        assert!(out.iter().all(|x| x.is_finite()));
        // Steady white noise with nothing else is turned well down.
        assert!(energy_out < energy_in / 30.0, "{energy_out} of {energy_in}");
    }

    #[test]
    fn reset_starts_afresh() {
        let mut seed = 7;
        let input = noisy(20, &mut seed);
        let run = |rn: &mut Rnnoise| {
            let mut all = Vec::new();
            let mut out = [0.0; FRAME];
            for frame in input.as_chunks::<FRAME>().0 {
                rn.process(&mut out, frame);
                all.extend_from_slice(&out);
            }
            all
        };
        let mut rn = Rnnoise::new();
        let first = run(&mut rn);
        let carried_on = run(&mut rn);
        rn.reset();
        let again = run(&mut rn);
        assert_eq!(first, again);
        assert_ne!(first, carried_on);
    }
}
