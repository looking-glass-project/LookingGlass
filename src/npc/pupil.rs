//! Native idle loop of placed insane children, reversed from the shipped game:
//! the `ai/c_insanechild.st` statemap, the `idle` behavior (fgamex86
//! `Idle::Begin` 0x1002e170 and `Idle::Evaluate` 0x1002e260) and
//! `Actor::Chatter` (0x10011460).
//!
//! * IDLE plays `Anim_Random("idle")`: `idle` or any `idleNN` (alice.exe
//!   0x434d70 matches the prefix, skips names that continue with `_`, and
//!   picks by weight). The clip loops; ANIM_DONE is a one-think pulse at each
//!   cycle end (cleared every think, fgamex86 0x10022c1d), so the state leaves
//!   at the first cycle end at or after STATE_TIME 4.
//! * Then IDLE_TICK (CHANCE 0.5) or else IDLE_SWIPE plays one cycle and
//!   returns to IDLE with a new random idle. Every state restarts the `idle`
//!   behavior, so `nexttwitch` is redrawn as now + 10 + random(30).
//! * Every think without a path: past `nexttwitch` the behavior adds 10 s to
//!   `chattime` and redraws it; otherwise it calls `Chatter("snd_idle", 1, 1,
//!   CHAN_VOICE)`. Chatter waits for `chattime`, then plays only when
//!   random(10) <= 1 (10%); a miss retries in 1 + random(2) s. A cry is a
//!   uniform pick of the `snd_idleN` aliases and holds the next try for its
//!   length + 4 + random(5) s. A model without those aliases is silent.
//!   `chattime` starts at random(20) (Actor constructor 0x1001a01f).
use super::*;

pub(super) const TICK: &str = "idle_reg_tick";
pub(super) const SWIPE: &str = "idle_reg_swipe";
const STATE_TIME: f32 = 4.;
const BLEND: f32 = 0.12;

/// What a model's TIKI gives the native idle loop.
pub(super) struct Art {
    /// `Anim_Random("idle")` candidates.
    pub idles: Vec<String>,
    /// `snd_idleN` alias targets with their lengths (`gi.SoundLength`).
    pub chatter: Vec<(String, f32)>,
}
impl Art {
    /// `Some` for a model that starts in the IDLE state of `ai/c_insanechild.st`
    /// with its AI on (not the runner, whose statemap starts in RUN_INSANE, and
    /// not the chase child, which has its own statemap).
    pub(super) fn load(assets: &mut Assets, text: &str, def: &Definition) -> Result<Option<Self>> {
        let lines = || {
            text.lines().map(|l| {
                l.split("//")
                    .next()
                    .unwrap_or("")
                    .split_whitespace()
                    .collect::<Vec<_>>()
            })
        };
        if !lines().any(|t| t == ["statemap", "ai/c_insanechild.st"])
            || lines().any(|t| t == ["ai_off"])
        {
            return Ok(None);
        }
        let idles = def
            .animations
            .iter()
            .filter(|(n, f)| {
                f.ends_with(".ska") && n.starts_with("idle") && !n[4..].starts_with('_')
            })
            .map(|(n, _)| n.clone())
            .collect::<Vec<_>>();
        ensure!(
            !idles.is_empty()
                && [TICK, SWIPE]
                    .iter()
                    .all(|n| def.animations.contains_key(*n)),
            "Insane child idle clips missing"
        );
        let mut chatter = Vec::new();
        for t in lines() {
            if let ["aliascache", alias, path] = t[..] {
                if alias
                    .strip_prefix("snd_idle")
                    .is_some_and(|r| !r.starts_with('_'))
                {
                    let path = path.replace("$insaneworkdir$", "sound/character/insane_children");
                    let length = crate::audio::length(assets, &path)?;
                    chatter.push((path, length));
                }
            }
        }
        Ok(Some(Self { idles, chatter }))
    }
    pub(super) fn clips(&self) -> impl Iterator<Item = &str> {
        self.idles.iter().map(String::as_str).chain([TICK, SWIPE])
    }
}

/// Origins of placed insane children with a `target`. `Idle::Begin` paths
/// them to it, and `Idle::Evaluate` neither loops IDLE nor chatters then.
pub(super) fn pathed(map: &Bsp) -> Vec<Vec3> {
    map.entities
        .iter()
        .filter(|e| {
            e.get("model")
                .is_some_and(|m| m.starts_with("c_insanechild"))
                && e.get("target").is_some_and(|t| !t.is_empty())
        })
        .filter_map(|e| e.get("origin").and_then(|o| vector(o)))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Phase {
    Idle,
    Tick,
    Swipe,
}
/// A stretch of one clip played during an advance, in clip time.
pub(super) struct Segment {
    pub clip: String,
    pub start: f32,
    pub end: f32,
    pub entered: bool,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Idle {
    phase: Phase,
    clip: String,
    #[serde(default)]
    previous: Option<String>,
    /// Seconds of native AI time (stands in for `level.time`).
    clock: f32,
    entered: f32,
    fresh: bool,
    /// `Actor::chattime`.
    chat: f32,
    /// `Idle::nexttwitch`.
    twitch: f32,
    seed: u32,
}
impl Idle {
    pub(super) fn new(seed: u32, art: &Art) -> Self {
        let mut s = Self {
            phase: Phase::Idle,
            clip: String::new(),
            previous: None,
            clock: 0.,
            entered: 0.,
            fresh: true,
            chat: 0.,
            twitch: 0.,
            seed: seed | 1,
        };
        s.chat = s.random() * 20.;
        s.enter(Phase::Idle, art);
        s.previous = None;
        s
    }
    pub(super) fn valid(&self, art: &Art) -> bool {
        [self.clock, self.entered, self.chat, self.twitch]
            .iter()
            .all(|x| x.is_finite() && (-1. ..1e7).contains(x))
            && self.entered <= self.clock
            && self.seed != 0
            && match self.phase {
                Phase::Idle => art.idles.contains(&self.clip),
                Phase::Tick => self.clip == TICK,
                Phase::Swipe => self.clip == SWIPE,
            }
            && self
                .previous
                .as_ref()
                .is_none_or(|p| art.clips().any(|c| c == p))
    }
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / 16_777_216.
    }
    fn enter(&mut self, phase: Phase, art: &Art) {
        self.previous = Some(std::mem::take(&mut self.clip));
        self.phase = phase;
        self.entered = self.clock;
        self.fresh = true;
        self.clip = match phase {
            Phase::Idle => {
                let n = art.idles.len();
                art.idles[((self.random() * n as f32) as usize).min(n - 1)].clone()
            }
            Phase::Tick => TICK.into(),
            Phase::Swipe => SWIPE.into(),
        };
        self.twitch = self.clock + 10. + self.random() * 30.;
    }
    /// Clip, clip time, and the clip to blend from with its weight.
    pub(super) fn pose(&self) -> (&str, f32, Option<(&str, f32)>) {
        let at = self.clock - self.entered;
        let blend = self
            .previous
            .as_deref()
            .filter(|_| at < BLEND)
            .map(|p| (p, at / BLEND));
        (&self.clip, at, blend)
    }
    /// Advance by `dt`, returning the clip stretches played and any `snd_idle` cry.
    pub(super) fn advance(
        &mut self,
        dt: f32,
        art: &Art,
        duration: impl Fn(&str) -> f32,
    ) -> (Vec<Segment>, Option<String>) {
        let mut played = Vec::new();
        if !(dt > 0.) || !dt.is_finite() {
            return (played, None);
        }
        let end = self.clock + dt.min(1.);
        loop {
            let length = duration(&self.clip).max(0.01);
            let cycles = match self.phase {
                Phase::Idle => (STATE_TIME / length - 1e-4).ceil().max(1.),
                _ => 1.,
            };
            let change = self.entered + cycles * length;
            if change > end {
                break;
            }
            self.play(change, &mut played);
            let next = if self.phase != Phase::Idle {
                Phase::Idle
            } else if self.random() < 0.5 {
                Phase::Tick
            } else {
                Phase::Swipe
            };
            self.enter(next, art);
        }
        self.play(end, &mut played);
        (played, self.chatter(art))
    }
    fn play(&mut self, to: f32, played: &mut Vec<Segment>) {
        if to > self.clock {
            played.push(Segment {
                clip: self.clip.clone(),
                start: self.clock - self.entered,
                end: to - self.entered,
                entered: std::mem::take(&mut self.fresh),
            });
            self.clock = to;
        }
    }
    /// `Idle::Evaluate`'s twitch/chatter step and `Actor::Chatter`.
    fn chatter(&mut self, art: &Art) -> Option<String> {
        let now = self.clock;
        if now > self.twitch {
            self.chat += 10.;
            self.twitch = now + 10. + self.random() * 30.;
            return None;
        }
        if now < self.chat {
            return None;
        }
        if self.random() * 10. > 1. {
            self.chat = now + 1. + self.random() * 2.;
            return None;
        }
        if art.chatter.is_empty() {
            self.chat = now + 1.;
            return None;
        }
        let n = art.chatter.len();
        let (path, length) = &art.chatter[((self.random() * n as f32) as usize).min(n - 1)];
        self.chat = now + length + 4. + self.random() * 5.;
        Some(path.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires LOOKING_GLASS_TEST_DATA"]
    fn shipped_children_run_the_native_loop_with_their_tiki_sounds() {
        let base = std::env::var_os("LOOKING_GLASS_TEST_DATA").unwrap();
        let mut assets = Assets::open(std::path::Path::new(&base)).unwrap();
        for (model, cries) in [
            ("c_insanechild_brain", 3),
            ("c_insanechild_muzzle", 3),
            ("c_insanechild_spikes", 3),
            ("c_insanechild_vise", 3),
            ("c_insanechildnew", 0),
        ] {
            let d = Data::load(&mut assets, model, &[]).unwrap();
            let art = d.pupil.as_ref().unwrap();
            assert_eq!(
                art.idles,
                ["idle", "idle01", "idle02", "idle03", "idle04", "idle05", "idle06"]
            );
            assert_eq!(art.chatter.len(), cries, "{model}");
            for (path, length) in &art.chatter {
                assert!(
                    path.starts_with("sound/character/insane_children/idle")
                        && (1. ..2.5).contains(length)
                );
            }
            let mut idle = Idle::new(5, art);
            let mut heard = BTreeSet::new();
            for _ in 0..60 * 900 {
                let (played, cry) = idle.advance(1. / 60., art, |c| d.clips[c].duration());
                heard.extend(cry);
                for s in played {
                    let a = &d.clips[&s.clip];
                    for c in d.events.between(
                        &s.clip,
                        crate::animation_events::Span {
                            start: s.start,
                            end: s.end,
                            duration: a.duration(),
                            frame_time: a.frame_time,
                            looping: true,
                            entered: s.entered,
                        },
                    ) {
                        if let crate::animation_events::Command::Sound { path, volume } = c {
                            heard.insert(path.rsplit('/').next().unwrap().to_owned());
                            assert!(
                                *volume == 0.6 || (path.ends_with("swipe.wav") && *volume == 0.4)
                            );
                        }
                    }
                }
            }
            let mut expected: BTreeSet<String> = [
                "idle02",
                "idle03",
                "idle04",
                "idle05",
                "idle06",
                "idle_reg_tick",
                "idle_reg_swipe",
            ]
            .iter()
            .map(|n| format!("{n}.wav"))
            .collect();
            expected.extend(art.chatter.iter().map(|c| c.0.clone()));
            assert_eq!(heard, expected, "{model}");
        }
        for model in ["c_insanechild-runner", "c_insanechild_chase"] {
            assert!(
                Data::load(&mut assets, model, &[]).unwrap().pupil.is_none(),
                "{model}"
            );
        }
    }
    fn art(chatter: bool) -> Art {
        Art {
            idles: [
                "idle", "idle01", "idle02", "idle03", "idle04", "idle05", "idle06",
            ]
            .map(String::from)
            .into(),
            chatter: if chatter {
                vec![
                    ("a.wav".into(), 1.09),
                    ("b.wav".into(), 2.34),
                    ("c.wav".into(), 1.85),
                ]
            } else {
                vec![]
            },
        }
    }
    /// The shipped `insanechildrenew` clip lengths.
    fn length(clip: &str) -> f32 {
        match clip {
            "idle" | "idle01" | TICK | SWIPE => 1.35,
            "idle02" => 2.05,
            "idle03" => 2.2,
            "idle04" => 2.,
            "idle05" => 3.2,
            "idle06" => 2.3,
            _ => unreachable!(),
        }
    }
    #[test]
    fn idle_loops_whole_cycles_for_four_seconds_then_one_fidget() {
        let art = art(false);
        let mut idle = Idle::new(7, &art);
        let mut changes = Vec::new();
        let mut last = idle.clip.clone();
        let mut since = 0.;
        for frame in 1..=60 * 600 {
            idle.advance(1. / 60., &art, length);
            if idle.clip != last || idle.entered > since {
                changes.push((last.clone(), idle.entered - since));
                last = idle.clip.clone();
                since = idle.entered;
            }
            let _ = frame;
        }
        assert!(changes.len() > 100);
        let mut tick = 0;
        for pair in changes.windows(2) {
            let (clip, held) = &pair[0];
            let d = length(clip);
            if clip == TICK || clip == SWIPE {
                assert!((held - d).abs() < 1e-3, "{clip} held {held}");
                assert!(art.idles.contains(&pair[1].0));
                tick += usize::from(clip == TICK);
            } else {
                let cycles = held / d;
                assert!((cycles - cycles.round()).abs() < 1e-3 && *held >= STATE_TIME - 1e-3);
                assert!(*held < STATE_TIME + d, "{clip} held {held}");
                assert!(pair[1].0 == TICK || pair[1].0 == SWIPE);
            }
        }
        let fidgets = changes
            .iter()
            .filter(|(c, _)| c == TICK || c == SWIPE)
            .count();
        assert!((tick as f32 / fidgets as f32 - 0.5).abs() < 0.12);
    }
    #[test]
    fn chatter_is_rare_spaced_and_needs_aliases() {
        let quiet = art(false);
        let mut idle = Idle::new(3, &quiet);
        for _ in 0..60 * 600 {
            assert!(idle.advance(1. / 60., &quiet, length).1.is_none());
        }
        let loud = art(true);
        let mut idle = Idle::new(3, &loud);
        let mut cries = Vec::new();
        for frame in 0..60 * 3600 {
            if let Some(c) = idle.advance(1. / 60., &loud, length).1 {
                cries.push((frame as f32 / 60., c));
            }
        }
        for pair in cries.windows(2) {
            let gap = pair[1].0 - pair[0].0;
            let len = loud.chatter.iter().find(|c| c.0 == pair[0].1).unwrap().1;
            assert!(gap >= len + 4. - 0.02, "{gap}");
        }
        // Expected spacing: length + 4..9 s, then about ten 1-3 s retries.
        let mean = 3600. / cries.len() as f32;
        assert!((18. ..40.).contains(&mean), "{mean}");
        for c in ["a.wav", "b.wav", "c.wav"] {
            assert!(cries.iter().filter(|x| x.1 == c).count() > cries.len() / 6);
        }
    }
    #[test]
    fn segments_cover_time_and_mark_entries() {
        let art = art(false);
        let mut idle = Idle::new(11, &art);
        let (first, _) = idle.advance(0.5, &art, length);
        assert!(first[0].entered && first[0].start == 0.);
        let mut total = 0.5;
        for _ in 0..200 {
            let (s, _) = idle.advance(0.25, &art, length);
            let covered: f32 = s.iter().map(|s| s.end - s.start).sum();
            assert!((covered - 0.25).abs() < 1e-3);
            assert!(s.iter().skip(1).all(|s| s.entered && s.start == 0.));
            total += 0.25;
        }
        assert!((idle.clock - total).abs() < 1e-2);
        let saved: Idle = serde_json::from_str(&serde_json::to_string(&idle).unwrap()).unwrap();
        assert_eq!(saved, idle);
        assert!(idle.valid(&art));
    }
}
