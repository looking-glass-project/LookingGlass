//! Optional local CPU profiling; inactive during ordinary play.
use std::{cell::RefCell, collections::BTreeMap, time::Instant};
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
pub struct Span { label: &'static str, start: Option<Instant> }
pub fn span(label: &'static str) -> Span { Span { label, start: (enabled() || live()).then(Instant::now) } }
impl Span { pub fn cancel(&mut self) { self.start = None; } }
impl Drop for Span {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            let ms = start.elapsed().as_secs_f64() * 1000.;
            if live() {
                FRAME.with(|f| *f.borrow_mut().entry(self.label).or_default() += ms);
                if ms >= HITCH_MS && self.label != "frame_cpu" {
                    HITCHES.with(|h| {
                        let mut h = h.borrow_mut();
                        h.push((self.label, ms, Instant::now()));
                        if h.len() > 6 { h.remove(0); }
                    });
                }
            }
            if !enabled() { return; }
            SAMPLES.with(|s| { let mut s=s.borrow_mut(); let v=s.entry(self.label).or_default(); if v.len()<10000 {v.push(ms);} });
        }
    }
}
pub fn report(map: &str) -> anyhow::Result<()> {
    if !enabled() { return Ok(()); }
    let report = SAMPLES.with(|s| s.borrow().iter().map(|(name,v)| {
        let mut samples = v.iter().skip(30).copied().collect::<Vec<_>>();
        samples.sort_by(f64::total_cmp);
        let n=samples.len();
        (*name, serde_json::json!({"samples":n,"median_ms":samples.get(n/2),"p95_ms":samples.get(n*95/100)}))
    }).collect::<BTreeMap<_,_>>());
    let dir = std::path::PathBuf::from(std::env::var_os("LOOKING_GLASS_FRAME_PROFILE").unwrap());
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(format!("{map}.json")), serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}
