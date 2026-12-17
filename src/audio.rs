use js_sys::Float32Array;
use std::collections::VecDeque;
use wasm_bindgen::prelude::*;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
const PRE_ROLL_SAMPLES: usize = 4_000; // 0.25s at 16kHz
const SILENCE_CUT_SAMPLES: usize = 12_800; // 0.80s pause at 16kHz for snappy response
const TAIL_KEEP_SAMPLES: usize = 2_400; // 0.15s tail retained when trimming silence
const MAX_SPEECH_SAMPLES: usize = 96_000; // 6.0s max chunk so continuous speech commits smoothly
const PARTIAL_INTERVAL_SAMPLES: usize = 35_200; // ~2.2s live preview interval while speaking
const MIN_FLUSH_SAMPLES: usize = 4_800; // 0.30s minimum to emit on manual stop

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadState {
    Waiting,
    Speaking,
}

/// Stateful 16kHz Mono Resampler + Voice Activity Detector (VAD).
#[wasm_bindgen]
pub struct VadProcessor {
    input_sample_rate: f64,
    phase: f64,
    last_sample: f32,
    has_last_sample: bool,
    threshold: f32,
    state: VadState,
    pre_roll: VecDeque<f32>,
    speech_buffer: Vec<f32>,
    silence_samples: usize,
    samples_since_partial: usize,
}

#[wasm_bindgen]
impl VadProcessor {
    #[wasm_bindgen(constructor)]
    pub fn new(input_sample_rate: u32, threshold: f32) -> Self {
        let rate = if input_sample_rate == 0 {
            48_000.0
        } else {
            input_sample_rate as f64
        };
        Self {
            input_sample_rate: rate,
            phase: 0.0,
            last_sample: 0.0,
            has_last_sample: false,
            threshold: threshold.clamp(0.002, 0.2),
            state: VadState::Waiting,
            pre_roll: VecDeque::with_capacity(PRE_ROLL_SAMPLES + 512),
            speech_buffer: Vec::with_capacity(TARGET_SAMPLE_RATE as usize * 4),
            silence_samples: 0,
            samples_since_partial: 0,
        }
    }

    pub fn set_threshold(&mut self, threshold: f32) {
        self.threshold = threshold.clamp(0.002, 0.2);
    }

    pub fn is_speaking(&self) -> bool {
        self.state == VadState::Speaking
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.last_sample = 0.0;
        self.has_last_sample = false;
        self.state = VadState::Waiting;
        self.pre_roll.clear();
        self.speech_buffer.clear();
        self.silence_samples = 0;
        self.samples_since_partial = 0;
    }

    /// Returns a snapshot of the in-progress speech buffer every ~2.2s while speaking,
    /// allowing live partial text preview without waiting for the sentence to end.
    pub fn poll_partial(&mut self) -> Option<Float32Array> {
        if self.state != VadState::Speaking
            || self.samples_since_partial < PARTIAL_INTERVAL_SAMPLES
            || self.speech_buffer.len() < MIN_FLUSH_SAMPLES
        {
            return None;
        }
        self.samples_since_partial = 0;
        Some(Float32Array::from(self.speech_buffer.as_slice()))
    }

    /// Processes a mono `Float32Array` frame at `input_sample_rate`.
    /// Returns `Some(Float32Array)` (16kHz Mono) when a complete utterance is segmented.
    pub fn process_frame(&mut self, input: &[f32]) -> Option<Float32Array> {
        let chunk = self.process_frame_vec(input)?;
        Some(Float32Array::from(chunk.as_slice()))
    }

    /// Flushes any in-progress speech buffer when the user manually stops recording.
    pub fn flush(&mut self) -> Option<Float32Array> {
        let chunk = self.flush_vec()?;
        Some(Float32Array::from(chunk.as_slice()))
    }
}

impl VadProcessor {
    /// Linear-interpolating resampler with fractional phase continuity across frames.
    pub fn resample_to_16k(&mut self, input: &[f32]) -> Vec<f32> {
        if input.is_empty() {
            return Vec::new();
        }
        if (self.input_sample_rate - TARGET_SAMPLE_RATE as f64).abs() < 1.0 {
            self.last_sample = *input.last().unwrap_or(&0.0);
            self.has_last_sample = true;
            return input.to_vec();
        }

        let step = self.input_sample_rate / TARGET_SAMPLE_RATE as f64;
        let est_len = ((input.len() as f64) / step).ceil() as usize + 2;
        let mut out = Vec::with_capacity(est_len);

        // If phase is negative (spanning from previous frame's last sample), interpolate against last_sample
        while self.phase < input.len() as f64 {
            let idx_f = self.phase;
            let sample = if idx_f < 0.0 {
                let frac = (idx_f + 1.0) as f32;
                let prev = if self.has_last_sample {
                    self.last_sample
                } else {
                    input[0]
                };
                prev + (input[0] - prev) * frac
            } else {
                let idx = idx_f.floor() as usize;
                let frac = (idx_f - idx as f64) as f32;
                let s0 = input[idx];
                let s1 = if idx + 1 < input.len() {
                    input[idx + 1]
                } else {
                    s0
                };
                s0 + (s1 - s0) * frac
            };
            out.push(sample);
            self.phase += step;
        }

        self.phase -= input.len() as f64;
        self.last_sample = *input.last().unwrap_or(&0.0);
        self.has_last_sample = true;
        out
    }

    pub fn process_frame_vec(&mut self, input: &[f32]) -> Option<Vec<f32>> {
        if input.is_empty() {
            return None;
        }

        let rms = compute_rms(input);
        let resampled = self.resample_to_16k(input);
        if resampled.is_empty() {
            return None;
        }

        let is_voice = rms >= self.threshold;

        match self.state {
            VadState::Waiting => {
                if is_voice {
                    self.state = VadState::Speaking;
                    self.silence_samples = 0;
                    self.samples_since_partial = resampled.len();
                    self.speech_buffer.clear();
                    self.speech_buffer.extend(self.pre_roll.drain(..));
                    self.speech_buffer.extend_from_slice(&resampled);
                } else {
                    for &s in &resampled {
                        if self.pre_roll.len() >= PRE_ROLL_SAMPLES {
                            self.pre_roll.pop_front();
                        }
                        self.pre_roll.push_back(s);
                    }
                }
                None
            }
            VadState::Speaking => {
                self.speech_buffer.extend_from_slice(&resampled);
                self.samples_since_partial += resampled.len();

                if is_voice {
                    self.silence_samples = 0;
                } else {
                    self.silence_samples += resampled.len();
                }

                let reached_silence = self.silence_samples >= SILENCE_CUT_SAMPLES;
                let reached_max_len = self.speech_buffer.len() >= MAX_SPEECH_SAMPLES;

                if reached_silence || reached_max_len {
                    return Some(self.finalize_chunk(reached_silence));
                }
                None
            }
        }
    }

    pub fn flush_vec(&mut self) -> Option<Vec<f32>> {
        if self.state != VadState::Speaking || self.speech_buffer.len() < MIN_FLUSH_SAMPLES {
            self.state = VadState::Waiting;
            self.speech_buffer.clear();
            self.silence_samples = 0;
            return None;
        }
        Some(self.finalize_chunk(false))
    }

    fn finalize_chunk(&mut self, trim_silence: bool) -> Vec<f32> {
        let mut chunk = std::mem::take(&mut self.speech_buffer);
        if trim_silence && self.silence_samples > TAIL_KEEP_SAMPLES {
            let trim_amount = self.silence_samples - TAIL_KEEP_SAMPLES;
            if chunk.len() > trim_amount + MIN_FLUSH_SAMPLES {
                chunk.truncate(chunk.len() - trim_amount);
            }
        }
        self.state = VadState::Waiting;
        self.silence_samples = 0;
        self.samples_since_partial = 0;
        self.pre_roll.clear();
        chunk
    }
}

#[inline]
pub fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|&s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_48k_to_16k_exact_ratio() {
        let mut vad = VadProcessor::new(48_000, 0.02);
        let input = vec![0.1_f32; 4_800]; // 0.1s at 48kHz
        let out = vad.resample_to_16k(&input);
        assert_eq!(out.len(), 1_600); // 0.1s at 16kHz
    }

    #[test]
    fn resamples_44100_to_16k_continuous() {
        let mut vad = VadProcessor::new(44_100, 0.02);
        let mut total = 0usize;
        for _ in 0..10 {
            let input = vec![0.25_f32; 4_410]; // 0.1s each -> 1.0s total
            total += vad.resample_to_16k(&input).len();
        }
        assert!((15_995..=16_005).contains(&total));
    }

    #[test]
    fn vad_keeps_preroll_and_cuts_after_silence() {
        let mut vad = VadProcessor::new(16_000, 0.02);
        // 0.3s silence (fills 0.25s pre-roll)
        assert!(vad.process_frame_vec(&vec![0.0; 4_800]).is_none());
        assert!(!vad.is_speaking());

        // 0.5s speech
        assert!(vad.process_frame_vec(&vec![0.1; 8_000]).is_none());
        assert!(vad.is_speaking());

        // 1.3s silence triggers cut
        let chunk = vad.process_frame_vec(&vec![0.0; 20_800]);
        assert!(chunk.is_some());
        let data = chunk.unwrap();
        // Should contain 0.25s pre-roll + 0.5s speech + 0.15s tail = ~0.9s (14,400 samples)
        assert_eq!(data.len(), 4_000 + 8_000 + 2_400);
        assert!(!vad.is_speaking());
    }

    #[test]
    fn vad_cuts_at_max_15_seconds() {
        let mut vad = VadProcessor::new(16_000, 0.02);
        let mut emitted = None;
        for _ in 0..16 {
            if let Some(c) = vad.process_frame_vec(&vec![0.1; 16_000]) {
                emitted = Some(c);
                break;
            }
        }
        assert!(emitted.is_some());
        assert_eq!(emitted.unwrap().len(), MAX_SPEECH_SAMPLES);
    }
}
