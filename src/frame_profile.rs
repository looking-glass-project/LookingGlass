//! Optional local CPU profiling; inactive during ordinary play.
use std::{
    cell::RefCell,
    collections::BTreeMap,
    time::{Duration, Instant},
};
thread_local! { static FRAME: RefCell<BTreeMap<&'static str, f64>> = RefCell::default(); }
static LIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Time spans every frame while the on-screen counter is showing them.
pub fn set_live(on: bool) { LIVE.store(on, std::sync::atomic::Ordering::Relaxed); }
/// Milliseconds per span label since the last call.
pub fn take_frame() -> BTreeMap<&'static str, f64> { FRAME.with(|f| std::mem::take(&mut *f.borrow_mut())) }
fn live() -> bool { LIVE.load(std::sync::atomic::Ordering::Relaxed) }
thread_local! { static HITCHES: RefCell<Vec<(&'static str, f64, Instant)>> = RefCell::default(); }
/// Stage spans slower than this are logged for the detailed counter (one-off stalls hide in averages).
const HITCH_MS: f64 = 12.;
/// The newest slow spans (label, milliseconds, seconds ago), newest first.
pub fn recent_hitches() -> Vec<(&'static str, f64, f32)> {
    HITCHES.with(|h| h.borrow().iter().rev().map(|(l, ms, at)| (*l, *ms, at.elapsed().as_secs_f32())).collect())
}
thread_local! { static SAMPLES: RefCell<BTreeMap<&'static str, Vec<f64>>> = RefCell::default(); }
fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LOOKING_GLASS_FRAME_PROFILE").is_some())
}
pub struct Span {
    label: &'static str,
    start: Option<Instant>,
}
pub fn span(label: &'static str) -> Span {
    Span {
        label,
        start: (enabled() || live()).then(Instant::now),
    }
}
impl Span {
    pub fn cancel(&mut self) {
        self.start = None;
    }
}
pub fn interval_start() -> Option<Instant> {
    enabled().then(Instant::now)
}
pub fn record_interval(start: Option<Instant>) {
    drop(Span {
        label: "frame_interval",
        start,
    });
}
impl Drop for Span {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            let ms = start.elapsed().as_secs_f64() * 1000.;
            if live() {
                FRAME.with(|f| *f.borrow_mut().entry(self.label).or_default() += ms);
                if ms >= HITCH_MS && self.label != "frame_cpu" && self.label != "frame_interval" {
                    HITCHES.with(|h| {
                        let mut h = h.borrow_mut();
                        h.push((self.label, ms, Instant::now()));
                        if h.len() > 6 { h.remove(0); }
                    });
                }
            }
            if !enabled() { return; }
            SAMPLES.with(|s| {
                let mut s = s.borrow_mut();
                let v = s.entry(self.label).or_default();
                if v.len() < 10000 {
                    v.push(ms);
                }
            });
        }
    }
}
#[derive(Default)]
struct Totals {
    calls: u64,
    inclusive: Duration,
    exclusive: Duration,
}

#[derive(Default)]
struct Load {
    start: Option<Instant>,
    wall: Duration,
    accounted: Duration,
    stages: BTreeMap<&'static str, Totals>,
}

thread_local! { static LOAD: RefCell<Load> = RefCell::default(); }

pub fn begin_load() {
    if enabled() {
        LOAD.with(|s| {
            *s.borrow_mut() = Load {
                start: Some(Instant::now()),
                ..Load::default()
            }
        });
    }
}
pub fn finish_load() {
    if enabled() {
        LOAD.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(start) = s.start.take() {
                s.wall = start.elapsed();
            }
        });
    }
}

// Synchronous scopes on the loading thread. A child's exclusive time has
// already been counted by the time its parent ends, even for recursive calls.
pub struct LoadSpan(&'static str, Option<(Instant, Duration)>);
pub fn load_stage(label: &'static str) -> LoadSpan {
    let start = if enabled() {
        LOAD.with(|s| {
            let s = s.borrow();
            s.start.map(|_| (Instant::now(), s.accounted))
        })
    } else {
        None
    };
    LoadSpan(label, start)
}
impl Load {
    fn record(&mut self, label: &'static str, elapsed: Duration, before: Duration) {
        let own = elapsed.saturating_sub(self.accounted - before);
        self.accounted += own;
        let t = self.stages.entry(label).or_default();
        t.calls += 1;
        t.inclusive += elapsed;
        t.exclusive += own;
    }
}
impl Drop for LoadSpan {
    fn drop(&mut self) {
        if let Some((start, before)) = self.1 {
            LOAD.with(|s| s.borrow_mut().record(self.0, start.elapsed(), before));
        }
    }
}

fn distribution(v: &[f64]) -> serde_json::Value {
    let mut samples = v.iter().skip(30).copied().collect::<Vec<_>>();
    samples.sort_by(f64::total_cmp);
    let n = samples.len();
    let tail = &samples[n - n.div_ceil(100)..];
    let worst_one_percent =
        (!tail.is_empty()).then(|| tail.iter().sum::<f64>() / tail.len() as f64);
    serde_json::json!({"samples":n,"median_ms":samples.get(n/2),"p95_ms":samples.get(n*95/100),
        "worst_ms":samples.last(), "slowest_1pct_mean_ms":worst_one_percent})
}

pub fn report(map: &str) -> anyhow::Result<()> {
    if !enabled() {
        return Ok(());
    }
    let mut report = SAMPLES.with(|s| {
        s.borrow()
            .iter()
            .map(|(name, v)| (*name, distribution(v)))
            .collect::<BTreeMap<_, _>>()
    });
    LOAD.with(|s| {
        let s = s.borrow();
        let ms = |d: Duration| d.as_secs_f64() * 1000.;
        let stages = s.stages.iter().map(|(name,t)| (*name, serde_json::json!({
            "calls":t.calls, "inclusive_ms":ms(t.inclusive), "self_ms":ms(t.exclusive)
        }))).collect::<BTreeMap<_,_>>();
        report.insert("initial_load", serde_json::json!({
            "wall_ms":ms(s.wall), "unattributed_ms":ms(s.wall.saturating_sub(s.accounted)), "stages":stages
        }));
    });
    let dir = std::path::PathBuf::from(std::env::var_os("LOOKING_GLASS_FRAME_PROFILE").unwrap());
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join(format!("{map}.json")),
        serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_work_is_attributed_once_even_for_recursive_labels() {
        let mut load = Load::default();
        let ms = Duration::from_millis;
        load.record("read", ms(3), ms(0));
        load.record("parse", ms(5), ms(0));
        load.record("read", ms(2), ms(5));
        load.record("parse", ms(13), ms(0));
        assert_eq!(load.accounted, ms(13));
        assert_eq!(load.stages["parse"].inclusive, ms(18));
        assert_eq!(load.stages["parse"].exclusive, ms(8));
        assert_eq!(load.stages["read"].exclusive, ms(5));
    }

    #[test]
    fn pacing_uses_complete_slowest_tail_after_warmup() {
        let mut times = vec![999.; 30];
        assert!(distribution(&times)["worst_ms"].is_null());
        times.extend([10.; 99]);
        times.extend([40., 100.]);
        let report = distribution(&times);
        assert_eq!(report["samples"], 101);
        assert_eq!(report["worst_ms"], 100.);
        assert_eq!(report["slowest_1pct_mean_ms"], 70.);
    }
}
