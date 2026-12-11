//! Frame statistics for the `QUIRE_BENCH` benchmark mode. Pure, so tested on any OS.

#[derive(Default, Debug)]
pub struct FrameStats {
    /// Seconds between consecutive frames.
    intervals: Vec<f64>,
    /// CPU seconds spent building and submitting each frame.
    work: Vec<f64>,
    pub frames_with_blank_page: usize,
    pub frames: usize,
}

#[derive(Debug, PartialEq)]
pub struct Summary {
    pub frames: usize,
    pub fps: f64,
    pub p50_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    /// Intervals longer than 1.5 refresh periods.
    pub dropped: usize,
    pub work_p99_ms: f64,
    pub frames_with_blank_page: usize,
}

impl FrameStats {
    pub fn record(&mut self, interval: Option<f64>, work: f64, blank: bool) {
        self.frames += 1;
        if let Some(i) = interval {
            self.intervals.push(i);
        }
        self.work.push(work);
        if blank {
            self.frames_with_blank_page += 1;
        }
    }

    /// `refresh` is the display's nominal frame period in seconds.
    pub fn summary(&self, refresh: f64) -> Summary {
        let pct = |v: &[f64], p: f64| -> f64 {
            if v.is_empty() {
                return 0.0;
            }
            let mut s = v.to_vec();
            s.sort_by(f64::total_cmp);
            s[((s.len() - 1) as f64 * p).round() as usize]
        };
        let total: f64 = self.intervals.iter().sum();
        Summary {
            frames: self.frames,
            fps: if total > 0.0 { self.intervals.len() as f64 / total } else { 0.0 },
            p50_ms: pct(&self.intervals, 0.5) * 1000.0,
            p99_ms: pct(&self.intervals, 0.99) * 1000.0,
            max_ms: self.intervals.iter().copied().fold(0.0, f64::max) * 1000.0,
            dropped: self.intervals.iter().filter(|&&i| i > refresh * 1.5).count(),
            work_p99_ms: pct(&self.work, 0.99) * 1000.0,
            frames_with_blank_page: self.frames_with_blank_page,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steady_120hz_has_no_dropped_frames() {
        let mut s = FrameStats::default();
        s.record(None, 0.001, false);
        for _ in 0..119 {
            s.record(Some(1.0 / 120.0), 0.001, false);
        }
        let m = s.summary(1.0 / 120.0);
        assert_eq!(m.frames, 120);
        assert!((m.fps - 120.0).abs() < 0.01, "{m:?}");
        assert!((m.p50_ms - 8.333).abs() < 0.01 && (m.p99_ms - 8.333).abs() < 0.01);
        assert_eq!(m.dropped, 0);
        assert!((m.work_p99_ms - 1.0).abs() < 1e-9);
    }

    #[test]
    fn long_intervals_count_as_dropped_and_blank_frames_are_counted() {
        let mut s = FrameStats::default();
        for i in 0..100 {
            let interval = if i % 10 == 0 { 3.0 / 120.0 } else { 1.0 / 120.0 };
            s.record(Some(interval), 0.002, i == 5);
        }
        let m = s.summary(1.0 / 120.0);
        assert_eq!(m.dropped, 10);
        assert!((m.max_ms - 25.0).abs() < 0.01);
        assert_eq!(m.frames_with_blank_page, 1);
    }

    #[test]
    fn empty_stats_do_not_divide_by_zero() {
        let m = FrameStats::default().summary(1.0 / 60.0);
        assert_eq!(m.frames, 0);
        assert!(m.fps.is_finite() && m.p99_ms.is_finite());
    }
}
