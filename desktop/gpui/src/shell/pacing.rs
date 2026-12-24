//! Sample completed GPUI submissions without requesting animation frames.
//! A timer drives the readout only. Its own ticks never enter the FPS calculation.
use crate::theme::{palette, words};
use azdocs::labels::fill;
use gpui_kit::{
    component::h_flex,
    profiler::journal::{
        ForegroundEvent, ForegroundJournalCollector, ForegroundJournalEntry as Entry,
        IntervalBoundary as Boundary, PresentedFrame,
    },
    *,
};
use std::{collections::VecDeque, time::Duration};

#[derive(Default)]
struct Cadence {
    intervals: VecDeque<Duration>,
    elapsed: Duration,
    refresh: Option<Duration>,
    dropped: u64,
    drift: f64,
    longest: Duration,
    live: bool,
}

impl Cadence {
    fn record(&mut self, interval: Duration, refresh: Option<Duration>) {
        if interval.is_zero() {
            return;
        }
        let refresh = refresh.filter(|d| !d.is_zero());
        if self.refresh != refresh {
            // A different display has a different target. Don't attribute the
            // previous display's misses to it.
            *self = Self {
                refresh,
                ..Self::default()
            };
        }
        if !self.live {
            self.drift = 0.;
            self.intervals.clear();
            self.elapsed = Duration::ZERO;
        }
        self.live = true;
        self.intervals.push_back(interval);
        self.elapsed += interval;
        while self.intervals.len() > 1 && self.elapsed > Duration::from_secs(1) {
            if let Some(oldest) = self.intervals.pop_front() {
                self.elapsed -= oldest;
            }
        }
        self.longest = self.longest.max(interval);
        if let Some(period) = refresh {
            // Carry timing error across the burst. A delayed submission often
            // precedes a short one. Rounding each in isolation inflates misses.
            self.drift += interval.as_secs_f64() / period.as_secs_f64() - 1.;
            let missed = self.drift.round().max(0.);
            self.drift = (self.drift - missed).max(-1.);
            self.dropped = self.dropped.saturating_add(missed as u64);
        }
    }

    fn fps(&self) -> Option<f64> {
        (!self.elapsed.is_zero()).then(|| self.intervals.len() as f64 / self.elapsed.as_secs_f64())
    }
}

pub(super) struct Meter {
    journal: ForegroundJournalCollector,
    cadence: Cadence,
    previous: Option<PresentTiming>,
    input: bool,
    detailed: bool,
    draws: VecDeque<Duration>,
    frames: u64,
    _poll: Task<()>,
}

impl Meter {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let poll = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                if this
                    .update_in(cx, |meter, win, cx| meter.sample(win, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            journal: cx.foreground_journal().collector(),
            cadence: Cadence::default(),
            previous: None,
            input: false,
            detailed: false,
            draws: VecDeque::with_capacity(1000),
            frames: 0,
            _poll: poll,
        }
    }

    pub(super) fn detailed(&self) -> bool {
        self.detailed
    }

    pub(super) fn expand(&mut self, cx: &mut Context<Self>) {
        self.detailed = true;
        cx.notify();
    }

    pub(super) fn reset(&mut self, cx: &mut Context<Self>) {
        self.journal = cx.foreground_journal().collector();
        self.cadence = Cadence::default();
        self.draws.clear();
        self.previous = None;
        self.input = false;
        cx.notify();
    }

    fn interval(&mut self, frame: PresentedFrame) -> Option<Duration> {
        let input = std::mem::take(&mut self.input);
        let now = frame.presentation;
        let previous = self.previous.replace(now)?;
        if let Some(duration) = now.animation_interval {
            return Some(duration);
        }
        // Pointer-driven pans and scrolls may have no scheduled animation.
        // Only bridge submissions when input dirtied the window within one
        // refresh. A click after a pause must not turn idle time into drops.
        let dirty = frame.frame.dirty_at?;
        let period = frame.frame.refresh_interval?;
        (input && dirty.saturating_duration_since(previous.present_end) <= period).then(|| {
            now.present_end
                .saturating_duration_since(previous.present_end)
        })
    }

    fn sample(&mut self, window: &Window, cx: &mut Context<Self>) {
        let active = window.is_window_active();
        let id = window.window_handle().window_id();
        let was_live = self.cadence.live;
        let mut updated = false;
        let mut show_draw = false;
        for entry in self.journal.collect_unseen().entries {
            match entry {
                Entry::Event(ForegroundEvent::Input(event)) => {
                    self.input |= event.caused_invalidation
                }
                Entry::Boundary(Boundary::Presented(frame)) if frame.frame.window_id == id => {
                    show_draw |= self.input || self.draws.is_empty();
                    self.frames += 1;
                    if self.draws.len() == 1000 {
                        self.draws.pop_front();
                    }
                    self.draws.push_back(frame.frame.draw_duration());
                    if active && let Some(dt) = self.interval(frame) {
                        self.cadence.record(dt, frame.frame.refresh_interval);
                        updated = true;
                    }
                }
                Entry::Discontinuity { .. } | Entry::Boundary(Boundary::PowerTransition { .. }) => {
                    self.previous = None;
                    self.input = false;
                }
                _ => {}
            }
        }
        if !active {
            self.previous = None;
            self.input = false;
        }
        self.cadence.live = updated;
        // An idle status update also gets presented. Don't wake the renderer
        // again just to show the time it took to paint this readout.
        if updated || was_live || show_draw {
            cx.notify();
        }
    }
}

impl Render for Meter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let w = &words(cx).gpui;
        let stats = &self.cadence;
        let mut row = h_flex()
            .id("frame-pacing")
            .test_support()
            .flex_none()
            .gap_3()
            .text_color(p.accent);
        if let Some(fps) = stats.fps() {
            let rate = if stats.live {
                &w.frame_rate
            } else {
                &w.last_frame_rate
            };
            row = row.child(fill(rate, &[("rate", &format_args!("{fps:.1}"))]));
            row = row.child(match stats.refresh {
                Some(period) => fill(
                    &w.frame_drops,
                    &[
                        ("count", &stats.dropped),
                        ("hz", &format_args!("{:.0}", 1. / period.as_secs_f64())),
                    ],
                ),
                None => w.frame_unknown.clone(),
            });
            if self.detailed {
                let ms = stats.longest.as_secs_f64() * 1000.;
                row = row.child(fill(&w.frame_gap, &[("ms", &format_args!("{ms:.1}"))]));
            }
        } else {
            row = row.child(w.frame_waiting.clone());
        }
        if let Some(last) = self.draws.back() {
            let ms = |time: Duration| format!("{:.1}", time.as_secs_f64() * 1000.);
            row = row.child(
                div()
                    .text_color(p.text)
                    .child(fill(&w.frame_draw, &[("ms", &ms(*last))])),
            );
            if self.detailed {
                let mut sorted: Vec<_> = self.draws.iter().copied().collect();
                sorted.sort_unstable();
                let percentile = |pct: usize| ms(sorted[(pct * sorted.len()).div_ceil(100) - 1]);
                row = row.child(div().text_color(p.secondary).child(fill(
                    &w.frame_detail,
                    &[
                        ("p90", &percentile(90)),
                        ("p99", &percentile(99)),
                        ("max", &percentile(100)),
                        ("frames", &self.frames),
                    ],
                )));
            }
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::{Cadence, Duration};

    const PERIOD: Duration = Duration::from_millis(10);

    #[test]
    fn unit_fps_uses_elapsed_time_when_a_frame_stalls() {
        let mut c = Cadence::default();
        for ticks in [1, 1, 3, 1] {
            c.record(PERIOD * ticks, Some(PERIOD));
        }
        assert_eq!(c.fps().unwrap().round(), 67.);
        assert_eq!(c.dropped, 2);
        assert_eq!(c.longest, PERIOD * 3);
    }

    #[test]
    fn unit_jitter_does_not_count_as_a_drop_at_120_hz() {
        let mut c = Cadence::default();
        for us in [8300, 8600, 8100] {
            c.record(
                Duration::from_micros(us),
                Some(Duration::from_nanos(8_333_333)),
            );
        }
        assert_eq!(c.dropped, 0);
        assert_eq!(c.fps(), Some(120.));
    }

    #[test]
    fn unit_fps_recovers_after_one_second_but_remembers_the_stall() {
        let mut c = Cadence::default();
        c.record(PERIOD * 10, Some(PERIOD));
        for _ in 0..100 {
            c.record(PERIOD, Some(PERIOD));
        }
        assert_eq!(c.fps(), Some(100.));
        assert_eq!(c.dropped, 9);
    }

    #[test]
    fn unit_new_burst_excludes_idle_time_and_retains_misses() {
        let mut c = Cadence::default();
        c.record(PERIOD * 4, Some(PERIOD));
        c.live = false;
        c.record(PERIOD, Some(PERIOD));
        assert_eq!(c.fps(), Some(100.));
        assert_eq!(c.dropped, 3);
    }

    #[test]
    fn unit_alternating_submission_jitter_does_not_accumulate_drops() {
        let mut c = Cadence::default();
        for _ in 0..50 {
            c.record(Duration::from_millis(4), Some(PERIOD));
            c.record(Duration::from_millis(16), Some(PERIOD));
        }
        assert_eq!(c.dropped, 0);
    }

    #[test]
    fn unit_refresh_change_starts_a_new_measurement() {
        let mut c = Cadence::default();
        c.record(PERIOD * 2, Some(PERIOD));
        c.record(PERIOD * 2, Some(PERIOD * 2));
        assert_eq!(c.dropped, 0);
        assert_eq!(c.fps(), Some(50.));
    }

    #[test]
    fn unit_unknown_refresh_still_reports_fps() {
        let mut c = Cadence::default();
        c.record(Duration::ZERO, None);
        assert!(c.fps().is_none());
        c.record(PERIOD, Some(Duration::ZERO));
        assert_eq!(c.refresh, None);
        assert_eq!(c.fps(), Some(100.));
    }
}
