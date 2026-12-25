//! Feed the native mixer one cursor per active clip. Sharing the decoded
//! samples keeps splits cheap. The hardware consumes a fixed sample rate,
//! while the cursor follows the source rate without restarting on every key.
use super::Pcm;
use rodio::{mixer::Mixer, ChannelCount, SampleRate, Source};
use std::{
    sync::{
        atomic::{AtomicU32, Ordering::Relaxed},
        Arc,
    },
    time::Duration,
};

pub(super) type Buffer = Arc<Pcm>;
pub(super) struct Output {
    mixer: Mixer,
    _device: Option<rodio::MixerDeviceSink>,
}
struct Controls {
    rate: u32,
    frame: AtomicU32,
    speed: AtomicU32,
    gain: AtomicU32,
}
pub(super) struct Voice(Arc<Controls>);
struct Cursor {
    pcm: Buffer,
    controls: Arc<Controls>,
    frame: f64,
    side: usize,
}
impl Iterator for Cursor {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let ch = usize::from(self.pcm.channels);
        let speed = self.controls.speed.load(Relaxed);
        if speed == 0 {
            return None;
        }
        let index = self.frame as usize * ch + self.side;
        let a = *self.pcm.samples.get(index)?;
        let b = self.pcm.samples.get(index + ch).copied().unwrap_or(a);
        let value = a + (b - a) * self.frame.fract() as f32;
        self.side += 1;
        if self.side == ch {
            self.side = 0;
            self.frame += f64::from(f32::from_bits(speed));
            self.controls.frame.store(self.frame as u32, Relaxed);
        }
        Some(value * f32::from_bits(self.controls.gain.load(Relaxed)))
    }
}
impl Source for Cursor {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(self.pcm.channels).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(self.pcm.rate).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
impl Output {
    pub(super) fn new() -> Result<Self, String> {
        let device = rodio::DeviceSinkBuilder::open_default_sink()
            .map_err(|e| format!("Cannot open output device. {e}"))?;
        Ok(Self {
            mixer: device.mixer().clone(),
            _device: Some(device),
        })
    }
    #[cfg(test)]
    pub(super) fn test_mixer() -> (Self, rodio::mixer::MixerSource) {
        let (mixer, output) = rodio::mixer::mixer(
            ChannelCount::new(2).unwrap(),
            SampleRate::new(44100).unwrap(),
        );
        (
            Self {
                mixer,
                _device: None,
            },
            output,
        )
    }
    pub(super) fn buffer(&self, pcm: Pcm) -> Result<Buffer, String> {
        // decode has already checked this. Keep the Source contract explicit.
        if pcm.channels == 0 || pcm.rate == 0 {
            return Err("Empty audio format".into());
        }
        Ok(Arc::new(pcm))
    }
    pub(super) fn play(
        &self,
        buf: &Buffer,
        offset: f32,
        speed: f32,
        gain: f32,
    ) -> Result<Voice, String> {
        let frame = f64::from(offset) * f64::from(buf.rate);
        let controls = Arc::new(Controls {
            rate: buf.rate,
            frame: AtomicU32::new(frame as u32),
            speed: AtomicU32::new(speed.to_bits()),
            gain: AtomicU32::new(gain.to_bits()),
        });
        self.mixer.add(Cursor {
            pcm: buf.clone(),
            controls: controls.clone(),
            frame,
            side: 0,
        });
        Ok(Voice(controls))
    }
}
impl Voice {
    pub(super) fn position(&self) -> Option<f32> {
        Some(self.0.frame.load(Relaxed) as f32 / self.0.rate as f32)
    }
    pub(super) fn volume(&self, g: f32) {
        self.0.gain.store(g.to_bits(), Relaxed)
    }
    pub(super) fn speed(&mut self, speed: f32) {
        self.0.speed.store(speed.to_bits(), Relaxed)
    }
}
impl Drop for Voice {
    fn drop(&mut self) {
        self.0.speed.store(0, Relaxed)
    }
}
