//! Source positions are the integral of playback rate. Multiplying elapsed
//! time by the current speed makes a slowing clip jump backwards.
use crate::state::{BorderShadowEasing as Ease, Layer};

struct Point {
    time: f64,
    speed: f64,
    elapsed: f64,
}

// Antiderivatives of BorderShadowEasing::sample, all zero at the origin.
fn area(ease: Ease, x: f64) -> f64 {
    match ease {
        Ease::Linear => x * x * 0.5,
        Ease::EaseIn => x.powi(3) / 3.,
        Ease::EaseOut => x * x - x.powi(3) / 3.,
        Ease::EaseInOut if x < 0.5 => 2. * x.powi(3) / 3.,
        Ease::EaseInOut => x - 0.5 + 2. * (1. - x).powi(3) / 3.,
    }
}

impl Point {
    fn through(&self, next: &Point, ease: Ease, t: f64) -> f64 {
        let span = next.time - self.time;
        let x = (t - self.time) / span;
        self.elapsed + span * (self.speed * x + (next.speed - self.speed) * area(ease, x))
    }
}

pub(crate) struct SourceClock {
    keys: Vec<Point>,
    ease: Ease,
    base: f64,
    start: f64,
    initial: f64,
}

impl SourceClock {
    pub(crate) fn new(layer: &Layer) -> Self {
        let mut keys: Vec<_> = layer
            .speed_keyframes
            .iter()
            .map(|k| Point {
                time: k.time_sec.into(),
                speed: k.value.clamp(0.25, 4.).into(),
                elapsed: 0.,
            })
            .collect();
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        keys.dedup_by(|a, b| a.time == b.time);
        for i in 1..keys.len() {
            keys[i].elapsed = keys[i - 1].through(&keys[i], layer.speed_easing, keys[i].time);
        }
        let mut result = Self {
            keys,
            ease: layer.speed_easing,
            base: layer.speed.clamp(0.25, 4.).into(),
            start: layer.start_sec.into(),
            initial: 0.,
        };
        result.initial = result.at(result.start);
        result
    }

    fn at(&self, t: f64) -> f64 {
        let i = self.keys.partition_point(|k| k.time <= t);
        match (
            i.checked_sub(1).and_then(|n| self.keys.get(n)),
            self.keys.get(i),
        ) {
            (None, None) => t * self.base,
            (Some(k), None) | (None, Some(k)) => k.elapsed + (t - k.time) * k.speed,
            (Some(a), Some(b)) => a.through(b, self.ease, t),
        }
    }

    // The track stores integer milliseconds. Round the two clock readings
    // separately so adjacent trims telescope, even when a frame is 16⅔ ms.
    // This can be negative when revealing samples before the old in point.
    pub(crate) fn signed_elapsed_ms(&self, t: f64) -> f64 {
        (self.at(t) * 1000.).round() - (self.initial * 1000.).round()
    }

    pub(crate) fn elapsed(&self, t: f64) -> f64 {
        if t <= self.start {
            0.
        } else {
            self.at(t) - self.initial
        }
    }
}

pub(crate) fn source_elapsed(layer: &Layer, at: f32) -> f64 {
    SourceClock::new(layer).elapsed(at.into())
}
