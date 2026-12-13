//! Benchmark mode for the M1 acceptance checks: `QUIRE_BENCH=scroll` or `QUIRE_BENCH=zoom`.
//!
//! Drives the view with synthetic scroll or pinch events from the display link, as a trackpad
//! would, records frame timing and blank pages, prints a summary to stderr and quits.
//! `QUIRE_BENCH_SECONDS` (default 20), `QUIRE_BENCH_SPEED` (scroll, logical px/s, default
//! 3000) and `QUIRE_BENCH_ZOOM` (zoom, peak as a multiple of the starting zoom, at least 1,
//! default 3) tune it.

use quire_core::{App, Event};

use crate::stats::FrameStats;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Scroll,
    Zoom,
}

pub struct Bench {
    mode: Mode,
    seconds: f64,
    speed: f64,
    zoom_amp: f64,
    direction: f64,
    start: Option<f64>,
    last: Option<f64>,
    last_report: f64,
    stats: FrameStats,
    max_cache_mb: f64,
    base_zoom: Option<f64>,
    prev_y: Option<f64>,
    refresh_hz: f64,
}

impl Bench {
    pub fn from_env() -> Option<Self> {
        let mode = match std::env::var("QUIRE_BENCH").ok()?.as_str() {
            "scroll" => Mode::Scroll,
            "zoom" => Mode::Zoom,
            other => {
                log::error!("QUIRE_BENCH={other}: expected scroll or zoom");
                return None;
            }
        };
        let num = |k: &str, d: f64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        Some(Self {
            mode,
            seconds: num("QUIRE_BENCH_SECONDS", 20.0),
            speed: num("QUIRE_BENCH_SPEED", 3000.0),
            zoom_amp: zoom_amp(std::env::var("QUIRE_BENCH_ZOOM").ok().as_deref()),
            direction: 1.0,
            start: None,
            last: None,
            last_report: 0.0,
            stats: FrameStats::default(),
            max_cache_mb: 0.0,
            base_zoom: None,
            prev_y: None,
            refresh_hz: 60.0,
        })
    }

    /// Synthetic input for the frame at `ts` (seconds, display-link clock).
    pub fn events(&mut self, ts: f64, app: &App) -> Vec<Event> {
        let start = *self.start.get_or_insert(ts);
        let dt = self.last.map(|l| ts - l).unwrap_or(0.0);
        let Some(view) = app.focused_view() else { return vec![] };
        match self.mode {
            Mode::Scroll => {
                // Bounce between the ends: a step that did not move the view hit an end.
                if let Some(prev) = self.prev_y
                    && (view.scroll.1 - prev).abs() < 0.5
                {
                    self.direction = -self.direction;
                }
                self.prev_y = Some(view.scroll.1);
                if dt <= 0.0 {
                    return vec![];
                }
                vec![Event::Scroll { dx: 0.0, dy: -self.direction * self.speed * dt, precise: true }]
            }
            Mode::Zoom => {
                // Zoom between 100 % and `zoom_amp` × the starting zoom, at the center.
                let target = zoom_target(self.zoom_amp, ts - start);
                let start_zoom = *self.base_zoom.get_or_insert(view.zoom as f64);
                let factor = start_zoom * target / view.zoom as f64;
                let at = (view.viewport.0 / 2.0, view.viewport.1 / 3.0);
                vec![Event::Magnify { factor, at }]
            }
        }
    }

    /// Record a drawn frame. Returns true when the run is over.
    pub fn record(&mut self, ts: f64, work: f64, blank: bool, cache_mb: f64) -> bool {
        let interval = self.last.map(|l| ts - l);
        self.last = Some(ts);
        self.stats.record(interval, work, blank);
        if blank {
            log::debug!("blank page at t={:.3}s", ts - self.start.unwrap_or(ts));
        }
        if work > 0.008 {
            log::debug!("slow frame {:.1} ms at t={:.3}s", work * 1000.0, ts - self.start.unwrap_or(ts));
        }
        self.max_cache_mb = self.max_cache_mb.max(cache_mb);
        let elapsed = ts - self.start.unwrap_or(ts);
        if elapsed - self.last_report >= 2.0 {
            self.last_report = elapsed;
            let s = self.stats.summary(self.stats_period());
            eprintln!(
                "bench {:?} t={elapsed:.0}s frames={} fps={:.1} p99={:.2}ms dropped={} blank-frames={} cache={cache_mb:.0}MB",
                self.mode, s.frames, s.fps, s.p99_ms, s.dropped, s.frames_with_blank_page
            );
        }
        elapsed >= self.seconds
    }

    /// The screen's maximum refresh rate (60 Hz panels, 120 Hz ProMotion).
    pub fn set_refresh_hz(&mut self, hz: f64) {
        self.refresh_hz = hz.max(1.0);
    }

    fn stats_period(&self) -> f64 {
        1.0 / self.refresh_hz
    }

    pub fn finish(self, cache_mb: f64) {
        let s = self.stats.summary(self.stats_period());
        eprintln!("bench {:?} summary", self.mode);
        eprintln!("  frames            {}", s.frames);
        eprintln!("  fps               {:.1}", s.fps);
        eprintln!("  interval p50/p99  {:.2} / {:.2} ms (max {:.2} ms)", s.p50_ms, s.p99_ms, s.max_ms);
        eprintln!("  display           {:.0} Hz", self.refresh_hz);
        eprintln!("  dropped (>1.5 periods) {}", s.dropped);
        eprintln!("  frame work p99    {:.2} ms (120 Hz budget 8.33 ms)", s.work_p99_ms);
        eprintln!("  blank-page frames {}", s.frames_with_blank_page);
        eprintln!("  tile cache        {cache_mb:.0} MB now, {:.0} MB peak", self.max_cache_mb);
    }
}

const DEFAULT_ZOOM_AMP: f64 = 3.0;

/// Peak zoom of the zoom bench, as a multiple of the starting zoom, from `QUIRE_BENCH_ZOOM`.
/// Unset, unparsable, non-finite or below 1 gives the default.
fn zoom_amp(raw: Option<&str>) -> f64 {
    let Some(raw) = raw else { return DEFAULT_ZOOM_AMP };
    match raw.parse::<f64>() {
        Ok(amp) if amp.is_finite() && amp >= 1.0 => amp,
        _ => {
            log::warn!("QUIRE_BENCH_ZOOM={raw}: expected a number of at least 1, using {DEFAULT_ZOOM_AMP}");
            DEFAULT_ZOOM_AMP
        }
    }
}

/// Zoom target at `t` seconds into the run: from 1 up to `amp` and back with a 4 s period.
fn zoom_target(amp: f64, t: f64) -> f64 {
    1.0 + (amp - 1.0) / 2.0 * (1.0 - (std::f64::consts::TAU * t / 4.0).cos())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_amp_defaults_to_three_when_unset() {
        let raw = None;

        let amp = zoom_amp(raw);

        assert_eq!(amp, 3.0);
    }

    #[test]
    fn zoom_amp_reads_the_given_value() {
        let raw = Some("1.5");

        let amp = zoom_amp(raw);

        assert_eq!(amp, 1.5);
    }

    #[test]
    fn zoom_amp_falls_back_to_default_for_nan() {
        let raw = Some("NaN");

        let amp = zoom_amp(raw);

        assert_eq!(amp, 3.0);
    }

    #[test]
    fn zoom_amp_falls_back_to_default_for_infinity() {
        let raw = Some("inf");

        let amp = zoom_amp(raw);

        assert_eq!(amp, 3.0);
    }

    #[test]
    fn zoom_amp_falls_back_to_default_below_one() {
        let raw = Some("0.5");

        let amp = zoom_amp(raw);

        assert_eq!(amp, 3.0);
    }

    #[test]
    fn zoom_amp_falls_back_to_default_for_text() {
        let raw = Some("big");

        let amp = zoom_amp(raw);

        assert_eq!(amp, 3.0);
    }

    #[test]
    fn zoom_target_starts_at_one() {
        let amp = 3.0;

        let target = zoom_target(amp, 0.0);

        assert_eq!(target, 1.0);
    }

    #[test]
    fn zoom_target_peaks_at_amp_halfway_through_the_period() {
        let amp = 3.0;

        let target = zoom_target(amp, 2.0);

        assert!((target - amp).abs() < 1e-9, "target {target}");
    }
}
