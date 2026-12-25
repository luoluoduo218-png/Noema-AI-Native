//! Fixed-rate sampling of a continuous scene. Frame numbers start at zero.
#[derive(Clone, Copy, Debug)]
pub struct FrameClock {
    pub fps: u32,
    pub frames: usize,
    duration: f64,
}

pub const EXPORT_FPS: u32 = 60;

fn snap_integer(value: f64) -> f64 {
    let nearest = value.round();
    if (value - nearest).abs() <= (4. * f64::EPSILON * value.abs()).min(0.000001) {
        nearest
    } else {
        value
    }
}

impl FrameClock {
    pub fn new(duration: f64, fps: u32) -> Result<Self, String> {
        let n = snap_integer(duration * f64::from(fps)).ceil();
        if fps == 0
            || !duration.is_finite()
            || !n.is_finite()
            || n < 1.
            || n >= usize::MAX as f64
            || n >= (1u64 << 53) as f64
        {
            return Err("invalid video duration or frame rate".into());
        }
        Ok(Self {
            fps,
            frames: n as usize,
            duration,
        })
    }
    pub fn time(self, frame: usize) -> Option<f64> {
        (frame < self.frames).then(|| frame as f64 / f64::from(self.fps))
    }
    /// The displayed sample at a continuous time, including off-grid probes.
    pub fn sample_at(self, time: f64) -> Option<usize> {
        (time >= 0. && time < self.duration).then(|| {
            (snap_integer(time * f64::from(self.fps)).floor() as usize).min(self.frames - 1)
        })
    }
    /// Lower bound in the sampled timeline. At the terminal boundary this is N.
    pub fn first_at_or_after(self, time: f64) -> usize {
        snap_integer(time * f64::from(self.fps))
            .ceil()
            .clamp(0., self.frames as f64) as usize
    }
    /// Index of the frame starting at this time. An off-grid probe has no index.
    pub fn frame_at(self, time: f64) -> Option<usize> {
        let n = snap_integer(time * f64::from(self.fps));
        (time >= 0. && time < self.duration && n.fract() == 0. && n < self.frames as f64)
            .then_some(n as usize)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_respects_boundaries_and_fractional_durations() {
        for (fps, n) in [(30, 3600), (60, 7200), (24, 2880)] {
            let c = FrameClock::new(120., fps).unwrap();
            assert_eq!(c.frames, n);
            assert_eq!(c.frame_at(50.), Some(50 * fps as usize));
            assert_eq!(c.frame_at(120.), None);
            assert_eq!(c.time(n), None);
            assert_eq!(c.frame_at(c.time(n - 1).unwrap()), Some(n - 1));
        }
        assert_eq!(FrameClock::new(0.1 + 0.2, 30).unwrap().frames, 9);
        assert_eq!(FrameClock::new(0.300001, 30).unwrap().frames, 10);
        let clock = FrameClock::new(1.001, 30).unwrap();
        assert_eq!(clock.first_at_or_after(0.1 + 0.2), 9);
        assert_eq!(clock.first_at_or_after(0.300001), 10);
        assert_eq!(clock.first_at_or_after(1.001), clock.frames);
        assert!(FrameClock::new(1., 0).is_err());
    }
}
