//! Pure-Rust stereo audio primitives for timeline preview and offline mixing.
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AudioError {
    InvalidSampleRate,
    InvalidBuffer,
    InvalidParameter,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidSampleRate => "sample rate must be between 8 kHz and 192 kHz",
            Self::InvalidBuffer => "stereo buffer must contain an even number of samples",
            Self::InvalidParameter => "audio parameter is outside its supported range",
        })
    }
}
impl std::error::Error for AudioError {}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioBuffer {
    sample_rate: u32,
    samples: Vec<f32>,
}

impl AudioBuffer {
    pub fn new(sample_rate: u32, samples: Vec<f32>) -> Result<Self, AudioError> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        if samples.len() % 2 != 0 {
            return Err(AudioError::InvalidBuffer);
        }
        Ok(Self {
            sample_rate,
            samples,
        })
    }
    pub fn silence(sample_rate: u32, frames: usize) -> Result<Self, AudioError> {
        Self::new(
            sample_rate,
            vec![0.0; frames.checked_mul(2).ok_or(AudioError::InvalidBuffer)?],
        )
    }
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }
    pub fn samples_mut(&mut self) -> &mut [f32] {
        &mut self.samples
    }
    pub fn frame(&self, index: usize) -> Option<[f32; 2]> {
        let i = index.checked_mul(2)?;
        Some([*self.samples.get(i)?, *self.samples.get(i + 1)?])
    }
    pub fn sanitize(&mut self) {
        for sample in &mut self.samples {
            *sample = finite_sample(*sample);
        }
    }
}

/// Mix a stereo source into a destination, with a constant-power pan law.
pub fn mix_stereo(
    destination: &mut AudioBuffer,
    source: &AudioBuffer,
    start_frame: usize,
    gain: f32,
    pan: f32,
) -> Result<(), AudioError> {
    if destination.sample_rate != source.sample_rate {
        return Err(AudioError::InvalidSampleRate);
    }
    if !gain.is_finite() || !pan.is_finite() {
        return Err(AudioError::InvalidParameter);
    }
    let pan = pan.clamp(-1.0, 1.0);
    let angle = (pan + 1.0) * PI * 0.25;
    let left_gain = gain * angle.cos() * std::f32::consts::SQRT_2;
    let right_gain = gain * angle.sin() * std::f32::consts::SQRT_2;
    let start = start_frame
        .checked_mul(2)
        .ok_or(AudioError::InvalidBuffer)?;
    let count = source
        .samples
        .len()
        .min(destination.samples.len().saturating_sub(start));
    for i in (0..count).step_by(2) {
        destination.samples[start + i] =
            finite_sample(destination.samples[start + i] + source.samples[i] * left_gain);
        destination.samples[start + i + 1] =
            finite_sample(destination.samples[start + i + 1] + source.samples[i + 1] * right_gain);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GainPan {
    pub gain_db: f32,
    pub pan: f32,
}

impl Default for GainPan {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            pan: 0.0,
        }
    }
}

impl GainPan {
    pub fn process(self, buffer: &mut AudioBuffer) -> Result<(), AudioError> {
        if !self.gain_db.is_finite() || !self.pan.is_finite() {
            return Err(AudioError::InvalidParameter);
        }
        let gain = 10.0_f32.powf(self.gain_db.clamp(-120.0, 24.0) / 20.0);
        let angle = (self.pan.clamp(-1.0, 1.0) + 1.0) * PI * 0.25;
        let gains = [
            gain * angle.cos() * std::f32::consts::SQRT_2,
            gain * angle.sin() * std::f32::consts::SQRT_2,
        ];
        for frame in buffer.samples.chunks_exact_mut(2) {
            frame[0] = finite_sample(frame[0] * gains[0]);
            frame[1] = finite_sample(frame[1] * gains[1]);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FilterType {
    LowPass,
    HighPass,
    Peaking,
    LowShelf,
    HighShelf,
}

/// Stateful second-order IIR filter. Call `configure` when parameters change,
/// and keep the filter instance across adjacent audio blocks.
#[derive(Clone, Debug)]
pub struct Biquad {
    sample_rate: u32,
    kind: FilterType,
    frequency_hz: f32,
    q: f32,
    gain_db: f32,
    coefficients: [f32; 5],
    history: [[f32; 4]; 2],
}

impl Biquad {
    pub fn new(
        sample_rate: u32,
        kind: FilterType,
        frequency_hz: f32,
        q: f32,
        gain_db: f32,
    ) -> Result<Self, AudioError> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        let mut filter = Self {
            sample_rate,
            kind,
            frequency_hz,
            q,
            gain_db,
            coefficients: [1.0, 0.0, 0.0, 0.0, 0.0],
            history: [[0.0; 4]; 2],
        };
        filter.configure(kind, frequency_hz, q, gain_db)?;
        Ok(filter)
    }
    pub fn configure(
        &mut self,
        kind: FilterType,
        frequency_hz: f32,
        q: f32,
        gain_db: f32,
    ) -> Result<(), AudioError> {
        if !frequency_hz.is_finite() || !q.is_finite() || !gain_db.is_finite() {
            return Err(AudioError::InvalidParameter);
        }
        self.kind = kind;
        self.frequency_hz =
            frequency_hz.clamp(20.0, (self.sample_rate as f32 * 0.45).min(20_000.0));
        self.q = q.clamp(0.1, 20.0);
        self.gain_db = gain_db.clamp(-24.0, 24.0);
        let w = 2.0 * PI * self.frequency_hz / self.sample_rate as f32;
        let cos = w.cos();
        let alpha = w.sin() / (2.0 * self.q);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            FilterType::LowPass => (
                (1.0 - cos) * 0.5,
                1.0 - cos,
                (1.0 - cos) * 0.5,
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
            FilterType::HighPass => (
                (1.0 + cos) * 0.5,
                -(1.0 + cos),
                (1.0 + cos) * 0.5,
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
            FilterType::Peaking => {
                let a = 10.0_f32.powf(self.gain_db / 40.0);
                (
                    1.0 + alpha * a,
                    -2.0 * cos,
                    1.0 - alpha * a,
                    1.0 + alpha / a,
                    -2.0 * cos,
                    1.0 - alpha / a,
                )
            }
            FilterType::LowShelf | FilterType::HighShelf => {
                let a = 10.0_f32.powf(self.gain_db / 40.0);
                let beta = 2.0 * a.sqrt() * alpha;
                if kind == FilterType::LowShelf {
                    (
                        a * ((a + 1.0) - (a - 1.0) * cos + beta),
                        2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                        a * ((a + 1.0) - (a - 1.0) * cos - beta),
                        (a + 1.0) + (a - 1.0) * cos + beta,
                        -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                        (a + 1.0) + (a - 1.0) * cos - beta,
                    )
                } else {
                    (
                        a * ((a + 1.0) + (a - 1.0) * cos + beta),
                        -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                        a * ((a + 1.0) + (a - 1.0) * cos - beta),
                        (a + 1.0) - (a - 1.0) * cos + beta,
                        2.0 * ((a - 1.0) - (a + 1.0) * cos),
                        (a + 1.0) - (a - 1.0) * cos - beta,
                    )
                }
            }
        };
        self.coefficients = [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0];
        Ok(())
    }
    pub fn reset(&mut self) {
        self.history = [[0.0; 4]; 2];
    }
    pub fn process(&mut self, buffer: &mut AudioBuffer) -> Result<(), AudioError> {
        if buffer.sample_rate != self.sample_rate {
            return Err(AudioError::InvalidSampleRate);
        }
        let [b0, b1, b2, a1, a2] = self.coefficients;
        for frame in buffer.samples.chunks_exact_mut(2) {
            for (channel, sample) in frame.iter_mut().enumerate() {
                let h = &mut self.history[channel];
                let input = finite_sample(*sample);
                let output =
                    finite_sample(b0 * input + b1 * h[0] + b2 * h[1] - a1 * h[2] - a2 * h[3]);
                h[1] = h[0];
                h[0] = input;
                h[3] = h[2];
                h[2] = output;
                *sample = output;
            }
        }
        Ok(())
    }
}

/// Five-band stereo equalizer with RBJ biquad filters.
#[derive(Clone, Debug)]
pub struct Equalizer {
    filters: Vec<Biquad>,
}

impl Equalizer {
    pub fn new(sample_rate: u32) -> Result<Self, AudioError> {
        let filters = vec![
            Biquad::new(sample_rate, FilterType::LowShelf, 120.0, 0.707_106_77, 0.0)?,
            Biquad::new(sample_rate, FilterType::Peaking, 400.0, 1.0, 0.0)?,
            Biquad::new(sample_rate, FilterType::Peaking, 1_500.0, 1.0, 0.0)?,
            Biquad::new(sample_rate, FilterType::Peaking, 5_000.0, 1.0, 0.0)?,
            Biquad::new(
                sample_rate,
                FilterType::HighShelf,
                10_000.0,
                0.707_106_77,
                0.0,
            )?,
        ];
        Ok(Self { filters })
    }
    pub fn set_band(
        &mut self,
        index: usize,
        frequency_hz: f32,
        gain_db: f32,
        q: f32,
    ) -> Result<(), AudioError> {
        let kind = match index {
            0 => FilterType::LowShelf,
            4 => FilterType::HighShelf,
            1..=3 => FilterType::Peaking,
            _ => return Err(AudioError::InvalidParameter),
        };
        self.filters[index].configure(kind, frequency_hz, q, gain_db)
    }
    pub fn process(&mut self, buffer: &mut AudioBuffer) -> Result<(), AudioError> {
        for filter in &mut self.filters {
            filter.process(buffer)?;
        }
        Ok(())
    }
    pub fn reset(&mut self) {
        for filter in &mut self.filters {
            filter.reset();
        }
    }
}

/// Feedback delay with interpolated taps and optional ping-pong routing.
#[derive(Clone, Debug)]
pub struct Delay {
    sample_rate: u32,
    ring: Vec<[f32; 2]>,
    position: usize,
    pub time_ms: f32,
    pub feedback: f32,
    pub mix: f32,
    pub ping_pong: bool,
}

impl Delay {
    pub fn new(sample_rate: u32, max_delay_ms: u32) -> Result<Self, AudioError> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        let frames = ((u64::from(sample_rate) * u64::from(max_delay_ms.clamp(1, 5_000))) / 1_000
            + 2) as usize;
        Ok(Self {
            sample_rate,
            ring: vec![[0.0; 2]; frames],
            position: 0,
            time_ms: 250.0,
            feedback: 0.35,
            mix: 0.3,
            ping_pong: false,
        })
    }
    pub fn reset(&mut self) {
        self.ring.fill([0.0; 2]);
        self.position = 0;
    }
    pub fn process(&mut self, buffer: &mut AudioBuffer) -> Result<(), AudioError> {
        if buffer.sample_rate != self.sample_rate {
            return Err(AudioError::InvalidSampleRate);
        }
        if ![self.time_ms, self.feedback, self.mix]
            .iter()
            .all(|x| x.is_finite())
        {
            return Err(AudioError::InvalidParameter);
        }
        let delay = (self.time_ms.clamp(1.0, 5_000.0) * self.sample_rate as f32 / 1_000.0)
            .clamp(1.0, (self.ring.len() - 1) as f32);
        let whole = delay.floor() as usize;
        let frac = delay - whole as f32;
        let feedback = self.feedback.clamp(0.0, 0.95);
        let mix = self.mix.clamp(0.0, 1.0);
        for frame in buffer.samples.chunks_exact_mut(2) {
            let a = (self.position + self.ring.len() - whole % self.ring.len()) % self.ring.len();
            let b = (a + self.ring.len() - 1) % self.ring.len();
            let delayed = [
                self.ring[a][0] * (1.0 - frac) + self.ring[b][0] * frac,
                self.ring[a][1] * (1.0 - frac) + self.ring[b][1] * frac,
            ];
            let input = [finite_sample(frame[0]), finite_sample(frame[1])];
            let fb = if self.ping_pong {
                [delayed[1], delayed[0]]
            } else {
                delayed
            };
            self.ring[self.position] = [
                finite_sample(input[0] + fb[0] * feedback),
                finite_sample(input[1] + fb[1] * feedback),
            ];
            frame[0] = finite_sample(input[0] * (1.0 - mix) + delayed[0] * mix);
            frame[1] = finite_sample(input[1] * (1.0 - mix) + delayed[1] * mix);
            self.position = (self.position + 1) % self.ring.len();
        }
        Ok(())
    }
}

/// Attack/hold/release noise gate with an adjustable attenuation floor.
#[derive(Clone, Debug)]
pub struct NoiseGate {
    sample_rate: u32,
    envelope: f32,
    hold_left: u32,
    gain: f32,
    pub threshold_db: f32,
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub release_ms: f32,
    pub range_db: f32,
}

#[derive(Clone, Debug)]
struct CombLine {
    data: Vec<f32>,
    position: usize,
    damped: f32,
}
impl CombLine {
    fn new(length: usize) -> Self {
        Self {
            data: vec![0.0; length.max(1)],
            position: 0,
            damped: 0.0,
        }
    }
    fn clear(&mut self) {
        self.data.fill(0.0);
        self.position = 0;
        self.damped = 0.0;
    }
    fn run(&mut self, input: f32, feedback: f32, damping: f32) -> f32 {
        let out = self.data[self.position];
        self.damped = finite_sample(out * (1.0 - damping) + self.damped * damping);
        self.data[self.position] = finite_sample(input + self.damped * feedback);
        self.position = (self.position + 1) % self.data.len();
        out
    }
}

#[derive(Clone, Debug)]
struct AllpassLine {
    data: Vec<f32>,
    position: usize,
}
impl AllpassLine {
    fn new(length: usize) -> Self {
        Self {
            data: vec![0.0; length.max(1)],
            position: 0,
        }
    }
    fn clear(&mut self) {
        self.data.fill(0.0);
        self.position = 0;
    }
    fn run(&mut self, input: f32) -> f32 {
        let delayed = self.data[self.position];
        self.data[self.position] = finite_sample(input + delayed * 0.5);
        self.position = (self.position + 1) % self.data.len();
        finite_sample(delayed - input)
    }
}

/// Schroeder-style stereo reverb with four combs and two allpasses per channel.
#[derive(Clone, Debug)]
pub struct Reverb {
    sample_rate: u32,
    combs: [Vec<CombLine>; 2],
    allpasses: [Vec<AllpassLine>; 2],
    pub room_size: f32,
    pub damping: f32,
    pub wet: f32,
    pub dry: f32,
    pub width: f32,
}

impl Reverb {
    pub fn new(sample_rate: u32) -> Result<Self, AudioError> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        let scale = sample_rate as f32 / 44_100.0;
        let lengths = [1116.0, 1188.0, 1277.0, 1356.0];
        let combs = std::array::from_fn(|channel| {
            lengths
                .iter()
                .enumerate()
                .map(|(i, n)| CombLine::new((*n * scale) as usize + channel * 23 + i * 7))
                .collect()
        });
        let allpass = std::array::from_fn(|channel| {
            [556.0, 441.0]
                .iter()
                .enumerate()
                .map(|(i, n)| AllpassLine::new((*n * scale) as usize + channel * 19 + i * 11))
                .collect()
        });
        Ok(Self {
            sample_rate,
            combs,
            allpasses: allpass,
            room_size: 0.5,
            damping: 0.5,
            wet: 0.3,
            dry: 1.0,
            width: 1.0,
        })
    }
    pub fn reset(&mut self) {
        for c in &mut self.combs {
            for line in c {
                line.clear();
            }
        }
        for c in &mut self.allpasses {
            for line in c {
                line.clear();
            }
        }
    }
    pub fn process(&mut self, buffer: &mut AudioBuffer) -> Result<(), AudioError> {
        if buffer.sample_rate != self.sample_rate {
            return Err(AudioError::InvalidSampleRate);
        }
        if ![self.room_size, self.damping, self.wet, self.dry, self.width]
            .iter()
            .all(|x| x.is_finite())
        {
            return Err(AudioError::InvalidParameter);
        }
        let room = self.room_size.clamp(0.0, 1.0);
        let feedback = 0.28 + room * 0.68;
        let damping = self.damping.clamp(0.0, 0.95);
        let wet = self.wet.clamp(0.0, 1.0);
        let dry = self.dry.clamp(0.0, 2.0);
        let width = self.width.clamp(0.0, 1.0);
        for frame in buffer.samples.chunks_exact_mut(2) {
            let input = [finite_sample(frame[0]), finite_sample(frame[1])];
            let mut wet_signal = [0.0; 2];
            for channel in 0..2 {
                let excitation = (input[channel] + input[1 - channel] * 0.5) * 0.5;
                let mut sum = 0.0;
                for comb in &mut self.combs[channel] {
                    sum += comb.run(excitation, feedback, damping);
                }
                for allpass in &mut self.allpasses[channel] {
                    sum = allpass.run(sum);
                }
                wet_signal[channel] = sum * 0.25;
            }
            let mid = (wet_signal[0] + wet_signal[1]) * 0.5;
            let side = (wet_signal[0] - wet_signal[1]) * 0.5 * width;
            frame[0] = finite_sample(input[0] * dry + (mid + side) * wet);
            frame[1] = finite_sample(input[1] * dry + (mid - side) * wet);
        }
        Ok(())
    }
}

/// Lookahead peak limiter. It adds `lookahead_frames()` of latency.
#[derive(Clone, Debug)]
pub struct Limiter {
    sample_rate: u32,
    lookahead: usize,
    ring: Vec<[f32; 2]>,
    queue: VecDeque<(u64, f32)>,
    frame_index: u64,
    gain: f32,
    pub lookahead_ms: f32,
    pub ceiling_db: f32,
    pub release_ms: f32,
}

impl Limiter {
    pub fn new(sample_rate: u32) -> Result<Self, AudioError> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        let lookahead = (sample_rate as usize * 3 / 1000).max(1);
        Ok(Self {
            sample_rate,
            lookahead,
            ring: vec![[0.0; 2]; lookahead + 1],
            queue: VecDeque::with_capacity(lookahead + 2),
            frame_index: 0,
            gain: 1.0,
            lookahead_ms: 3.0,
            ceiling_db: -1.0,
            release_ms: 100.0,
        })
    }
    pub fn latency_frames(&self) -> usize {
        self.lookahead
    }
    pub fn reset(&mut self) {
        self.ring.fill([0.0; 2]);
        self.queue.clear();
        self.frame_index = 0;
        self.gain = 1.0;
    }
    pub fn process(&mut self, buffer: &mut AudioBuffer) -> Result<(), AudioError> {
        if buffer.sample_rate != self.sample_rate {
            return Err(AudioError::InvalidSampleRate);
        }
        if ![self.lookahead_ms, self.ceiling_db, self.release_ms]
            .iter()
            .all(|x| x.is_finite())
        {
            return Err(AudioError::InvalidParameter);
        }
        let lookahead =
            (self.lookahead_ms.clamp(0.0, 100.0) * self.sample_rate as f32 / 1000.0) as usize;
        if lookahead != self.lookahead {
            self.lookahead = lookahead.max(1);
            self.ring = vec![[0.0; 2]; self.lookahead + 1];
            self.queue = VecDeque::with_capacity(self.lookahead + 2);
            self.frame_index = 0;
            self.gain = 1.0;
        }
        let ceiling = 10.0_f32.powf(self.ceiling_db.clamp(-24.0, 0.0) / 20.0);
        let release =
            (-1.0 / (self.release_ms.clamp(1.0, 5000.0) * 0.001 * self.sample_rate as f32)).exp();
        let ring_len = self.ring.len();
        for frame in buffer.samples.chunks_exact_mut(2) {
            let index = self.frame_index;
            let input = [finite_sample(frame[0]), finite_sample(frame[1])];
            self.ring[index as usize % ring_len] = input;
            let peak = input[0].abs().max(input[1].abs());
            while self.queue.back().is_some_and(|(_, p)| *p <= peak) {
                self.queue.pop_back();
            }
            self.queue.push_back((index, peak));
            let oldest = index.saturating_sub(self.lookahead as u64);
            while self.queue.front().is_some_and(|(i, _)| *i < oldest) {
                self.queue.pop_front();
            }
            if index >= self.lookahead as u64 {
                let max_peak = self.queue.front().map_or(0.0, |(_, p)| *p);
                let target = if max_peak > ceiling {
                    ceiling / max_peak
                } else {
                    1.0
                };
                self.gain = if target < self.gain {
                    target
                } else {
                    target + release * (self.gain - target)
                };
                let delayed = self.ring[oldest as usize % ring_len];
                frame[0] = finite_sample(delayed[0] * self.gain);
                frame[1] = finite_sample(delayed[1] * self.gain);
            } else {
                frame[0] = 0.0;
                frame[1] = 0.0;
            }
            self.frame_index = self.frame_index.wrapping_add(1);
        }
        Ok(())
    }
}

impl NoiseGate {
    pub fn new(sample_rate: u32) -> Result<Self, AudioError> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        Ok(Self {
            sample_rate,
            envelope: 0.0,
            hold_left: 0,
            gain: 1.0,
            threshold_db: -50.0,
            attack_ms: 5.0,
            hold_ms: 50.0,
            release_ms: 100.0,
            range_db: 80.0,
        })
    }
    pub fn reset(&mut self) {
        self.envelope = 0.0;
        self.hold_left = 0;
        self.gain = 1.0;
    }
    pub fn process(&mut self, buffer: &mut AudioBuffer) -> Result<(), AudioError> {
        if buffer.sample_rate != self.sample_rate {
            return Err(AudioError::InvalidSampleRate);
        }
        if ![
            self.threshold_db,
            self.attack_ms,
            self.hold_ms,
            self.release_ms,
            self.range_db,
        ]
        .iter()
        .all(|v| v.is_finite())
        {
            return Err(AudioError::InvalidParameter);
        }
        let threshold = 10.0_f32.powf(self.threshold_db.clamp(-100.0, 0.0) / 20.0);
        let floor = 10.0_f32.powf(-self.range_db.clamp(0.0, 100.0) / 20.0);
        let attack =
            (-1.0 / (self.attack_ms.clamp(0.1, 500.0) * 0.001 * self.sample_rate as f32)).exp();
        let release =
            (-1.0 / (self.release_ms.clamp(1.0, 5_000.0) * 0.001 * self.sample_rate as f32)).exp();
        let hold = (self.hold_ms.clamp(0.0, 5_000.0) * self.sample_rate as f32 / 1_000.0) as u32;
        for frame in buffer.samples.chunks_exact_mut(2) {
            let peak = frame[0].abs().max(frame[1].abs());
            let pole = if peak > self.envelope {
                attack
            } else {
                release
            };
            self.envelope = peak + pole * (self.envelope - peak);
            if self.envelope >= threshold {
                self.hold_left = hold;
            } else if self.hold_left > 0 {
                self.hold_left -= 1;
            }
            let target = if self.envelope >= threshold || self.hold_left > 0 {
                1.0
            } else {
                floor
            };
            let gain_pole = if target < self.gain { attack } else { release };
            self.gain = target + gain_pole * (self.gain - target);
            frame[0] = finite_sample(frame[0] * self.gain);
            frame[1] = finite_sample(frame[1] * self.gain);
        }
        Ok(())
    }
}

/// Low-cost sine ring modulator for metallic/tremolo effects.
#[derive(Clone, Debug)]
pub struct RingModulator {
    sample_rate: u32,
    phase: f64,
    pub frequency_hz: f32,
}

impl RingModulator {
    pub fn new(sample_rate: u32) -> Result<Self, AudioError> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        Ok(Self {
            sample_rate,
            phase: 0.0,
            frequency_hz: 100.0,
        })
    }
    pub fn reset(&mut self) {
        self.phase = 0.0;
    }
    pub fn process(&mut self, buffer: &mut AudioBuffer) -> Result<(), AudioError> {
        if buffer.sample_rate != self.sample_rate {
            return Err(AudioError::InvalidSampleRate);
        }
        if !self.frequency_hz.is_finite() {
            return Err(AudioError::InvalidParameter);
        }
        let increment = (self.frequency_hz.clamp(0.0, self.sample_rate as f32 * 0.45) as f64
            / self.sample_rate as f64)
            * (2.0 * std::f64::consts::PI);
        for frame in buffer.samples.chunks_exact_mut(2) {
            let wave = self.phase.sin() as f32;
            frame[0] = finite_sample(frame[0] * wave);
            frame[1] = finite_sample(frame[1] * wave);
            self.phase = (self.phase + increment) % (2.0 * std::f64::consts::PI);
        }
        Ok(())
    }
}

/// Sine-wave vibrato using a fractional, modulated stereo delay line.
#[derive(Clone, Debug)]
pub struct Vibrato {
    sample_rate: u32,
    ring: Vec<[f32; 2]>,
    position: usize,
    phase: f64,
    pub rate_hz: f32,
    pub depth: f32,
}

impl Vibrato {
    pub fn new(sample_rate: u32) -> Result<Self, AudioError> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        let len = (sample_rate as usize / 10).max(8);
        Ok(Self {
            sample_rate,
            ring: vec![[0.0; 2]; len],
            position: 0,
            phase: 0.0,
            rate_hz: 5.0,
            depth: 0.3,
        })
    }
    pub fn reset(&mut self) {
        self.ring.fill([0.0; 2]);
        self.position = 0;
        self.phase = 0.0;
    }
    pub fn process(&mut self, buffer: &mut AudioBuffer) -> Result<(), AudioError> {
        if buffer.sample_rate != self.sample_rate {
            return Err(AudioError::InvalidSampleRate);
        }
        if !self.rate_hz.is_finite() || !self.depth.is_finite() {
            return Err(AudioError::InvalidParameter);
        }
        let rate = self.rate_hz.clamp(0.1, 20.0) as f64;
        let depth = self.depth.clamp(0.0, 1.0);
        for frame in buffer.samples.chunks_exact_mut(2) {
            let input = [finite_sample(frame[0]), finite_sample(frame[1])];
            self.ring[self.position] = input;
            let delay = (2.0
                + (depth * 0.045 * self.sample_rate as f32)
                    * (0.5 + 0.5 * self.phase.sin() as f32))
                .min((self.ring.len() - 2) as f32);
            let whole = delay.floor() as usize;
            let frac = delay - whole as f32;
            let a = (self.position + self.ring.len() - whole) % self.ring.len();
            let b = (a + self.ring.len() - 1) % self.ring.len();
            for c in 0..2 {
                frame[c] = finite_sample(self.ring[a][c] * (1.0 - frac) + self.ring[b][c] * frac);
            }
            self.position = (self.position + 1) % self.ring.len();
            self.phase = (self.phase + rate * 2.0 * std::f64::consts::PI / self.sample_rate as f64)
                % (2.0 * std::f64::consts::PI);
        }
        Ok(())
    }
}

/// Linked-stereo feed-forward compressor with a smoothed peak envelope.
#[derive(Clone, Debug)]
pub struct Compressor {
    sample_rate: u32,
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
    envelope: f32,
}

impl Compressor {
    pub fn new(sample_rate: u32) -> Result<Self, AudioError> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(AudioError::InvalidSampleRate);
        }
        Ok(Self {
            sample_rate,
            threshold_db: -18.0,
            ratio: 4.0,
            attack_ms: 10.0,
            release_ms: 100.0,
            makeup_db: 0.0,
            envelope: 0.0,
        })
    }
    pub fn reset(&mut self) {
        self.envelope = 0.0;
    }
    pub fn process(&mut self, buffer: &mut AudioBuffer) -> Result<(), AudioError> {
        if buffer.sample_rate != self.sample_rate {
            return Err(AudioError::InvalidSampleRate);
        }
        if ![
            self.threshold_db,
            self.ratio,
            self.attack_ms,
            self.release_ms,
            self.makeup_db,
        ]
        .iter()
        .all(|x| x.is_finite())
        {
            return Err(AudioError::InvalidParameter);
        }
        let threshold = self.threshold_db.clamp(-80.0, 0.0);
        let ratio = self.ratio.clamp(1.0, 40.0);
        let attack =
            (-1.0 / (self.attack_ms.clamp(0.1, 500.0) * 0.001 * self.sample_rate as f32)).exp();
        let release =
            (-1.0 / (self.release_ms.clamp(1.0, 5000.0) * 0.001 * self.sample_rate as f32)).exp();
        let makeup = 10.0_f32.powf(self.makeup_db.clamp(-24.0, 24.0) / 20.0);
        for frame in buffer.samples.chunks_exact_mut(2) {
            let peak = frame[0].abs().max(frame[1].abs());
            let pole = if peak > self.envelope {
                attack
            } else {
                release
            };
            self.envelope = peak + pole * (self.envelope - peak);
            let level = 20.0 * self.envelope.max(1e-9).log10();
            let compressed = if level > threshold {
                threshold + (level - threshold) / ratio
            } else {
                level
            };
            let gain = 10.0_f32.powf((compressed - level) / 20.0) * makeup;
            frame[0] = finite_sample(frame[0] * gain);
            frame[1] = finite_sample(frame[1] * gain);
        }
        Ok(())
    }
}

fn finite_sample(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0e6, 1.0e6)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_pan_preserves_stereo_level() {
        let mut output = AudioBuffer::silence(48_000, 1).unwrap();
        let input = AudioBuffer::new(48_000, vec![0.25, -0.25]).unwrap();
        mix_stereo(&mut output, &input, 0, 1.0, 0.0).unwrap();
        assert!((output.samples()[0] - 0.25).abs() < 1e-6);
        assert!((output.samples()[1] + 0.25).abs() < 1e-6);
    }

    #[test]
    fn filters_and_compressor_keep_samples_finite() {
        let samples = (0..256).flat_map(|_| [1.5, -1.5]).collect();
        let mut audio = AudioBuffer::new(48_000, samples).unwrap();
        let mut filter = Biquad::new(48_000, FilterType::LowPass, 8_000.0, 0.707, 0.0).unwrap();
        filter.process(&mut audio).unwrap();
        let mut compressor = Compressor::new(48_000).unwrap();
        compressor.process(&mut audio).unwrap();
        assert!(audio.samples().iter().all(|s| s.is_finite()));
    }

    #[test]
    fn delay_limiter_and_reverb_process_blocks() {
        let mut audio = AudioBuffer::new(48_000, vec![0.0; 512]).unwrap();
        audio.samples_mut()[0] = 0.8;
        let mut delay = Delay::new(48_000, 500).unwrap();
        delay.process(&mut audio).unwrap();
        let mut reverb = Reverb::new(48_000).unwrap();
        reverb.process(&mut audio).unwrap();
        let mut limiter = Limiter::new(48_000).unwrap();
        limiter.process(&mut audio).unwrap();
        assert!(audio.samples().iter().all(|s| s.is_finite()));
    }
}
