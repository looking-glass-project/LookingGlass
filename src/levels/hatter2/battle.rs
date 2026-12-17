use super::*;
use crate::combat;
pub(super) const STEP: f32 = 1. / 120.;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Action {
    Idle,
    Ready,
    Walk,
    /// c_madhatter.st APPROACH (`walk`); `Walk` is APPROACH_CANE (`walk_cane`).
    Plain,
    Run,
    Cane,
    Slap,
    RocketDraw,
    Rocket,
    RocketBack,
    CupOpen,
    Cup,
    CupClose,
    Pain,
    Stand,
    DeathStart,
    Malfunction,
    DeathEnd,
    Gone,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Shot {
    pub at: Vec3,
    pub velocity: Vec3,
    pub age: f32,
    pub syringe: bool,
    pub id: u32,
    pub ended: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player: Option<usize>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Boss {
    #[serde(skip)]
    pub opponents: combat::Opponents,
    pub at: Vec3,
    pub yaw: f32,
    pub health: f32,
    pub action: Action,
    pub time: f32,
    pub malfunctions: u8,
    pub shots: Vec<Shot>,
    pub serial: u32,
    pub repeats: u8,
    random: u32,
    pain: f32,
    pain_wait: f32,
    /// PAIN_YAW pick: 0 pain_right, 1 pain_front, 2 pain_left.
    #[serde(default)]
    pain_side: u8,
    /// Seconds since the last 20 Hz actor think (state transitions are only evaluated on thinks).
    #[serde(default)]
    think: f32,
}
impl Boss {
    pub fn new(p: Transform) -> Self {
        Self {
            opponents: Default::default(),
            at: p.translation,
            yaw: p.rotation.to_euler(EulerRot::ZYX).0,
            health: 2600.,
            action: Action::Idle,
            time: 0.,
            malfunctions: 0,
            shots: vec![],
            serial: 0,
            repeats: 0,
            random: 0x4a77e2,
            pain: 0.,
            pain_wait: 0.,
            pain_side: 1,
            think: 0.,
        }
    }
    pub fn pose(&self) -> Transform {
        Transform {
            translation: self.at,
            rotation: Quat::from_rotation_z(self.yaw),
        }
    }
    pub fn set(&mut self, a: Action) {
        self.action = a;
        self.time = 0.;
        self.think = 0.;
    }
    fn rand(&mut self) -> f32 {
        self.random = self.random.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.random >> 8) as f32 / 16777216.
    }
    pub fn dying(&self) -> bool {
        matches!(
            self.action,
            Action::DeathStart | Action::Malfunction | Action::DeathEnd | Action::Gone
        )
    }
    pub fn clip(&self) -> &'static str {
        match self.action {
            Action::Idle | Action::Gone => "stand_base",
            Action::Ready => "ready",
            Action::Walk => "walk_cane",
            Action::Plain => "walk",
            Action::Run => "run",
            Action::Cane => "attack_cane",
            Action::Slap => "attack_bitchslap",
            Action::RocketDraw => "attack_rockets_draw",
            Action::Rocket => "attack_rockets_fire",
            Action::RocketBack => "attack_rockets_return",
            Action::CupOpen => "attack_saucer_open",
            Action::Cup => "attack_saucer_fire",
            Action::CupClose => "attack_saucer_close",
            Action::Pain => match self.pain_side {
                0 => "pain_right",
                2 => "pain_left",
                _ => "pain_front",
            },
            Action::Stand => "ready_2_stand",
            Action::DeathStart => "death_start",
            Action::Malfunction => "death_malfunction",
            Action::DeathEnd => "death_end",
        }
    }
    pub fn loops(&self) -> bool {
        matches!(
            self.action,
            Action::Idle | Action::Ready | Action::Walk | Action::Plain | Action::Run
        )
    }
    pub fn target(&self) -> Target {
        Target {
            id: BASE,
            center: self.at + Vec3::Z * 124.,
            half: vec3(36., 36., 124.),
        }
    }
    pub fn hit(&mut self, h: Hit) {
        if self.dying() || !h.damage.is_finite() || h.damage <= 0. {
            return;
        }
        self.health = (self.health - h.damage).max(0.);
        if self.health <= 100. {
            self.health = 100.;
            self.set(Action::DeathStart);
            self.shots.clear();
            return;
        }
        self.pain = (self.pain + h.damage).min(2600.);
        if self.pain >= 75. && self.pain_wait == 0. {
            self.pain = 0.;
            self.pain_wait = 1.;
            // PAIN_YAW (c_madhatter.st): angle of the blow relative to facing, < -35 right,
            // < 35 front, otherwise left. Unknown direction keeps the front clip.
            self.pain_side = 1;
            if h.knockback.truncate().length_squared() > 1e-4 {
                let from = -h.knockback;
                let rel = (from.y.atan2(from.x) - self.yaw + std::f32::consts::PI)
                    .rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                let deg = rel.to_degrees();
                self.pain_side = if deg < -35. { 0 } else if deg < 35. { 1 } else { 2 };
            }
            self.set(Action::Pain);
        }
    }
    pub fn projectile_step(
        &mut self,
        dt: f32,
        w: &World,
        eye: Vec3,
        stopped: bool,
        out: &mut Feedback,
    ) {
        let bodies = self.opponents.bodies(eye);
        let paired = self.opponents.players.is_some();
        self.shots.retain_mut(|s| {
            if stopped && !s.syringe {
                return true;
            }
            s.age += dt;
            if let Some(end) = s.ended {
                return s.age - end < 0.4;
            }
            if s.syringe {
                let target = if paired {
                    s.player.and_then(|slot| {
                        bodies
                            .iter()
                            .find(|b| combat::player_slot(b.id) == Some(slot))
                    })
                } else {
                    bodies.first()
                };
                // A fired syringe keeps its original living target. It can
                // still collide with either body if the other Alice crosses it.
                // Projectile seek (FUN_100fb4c0, rescheduled every 0.1 s): yaw and pitch toward
                // the target's origin each turn by at most `seeker` (3) degrees, then the
                // velocity is rebuilt at the projectile speed.
                let before = s.age - dt;
                if (s.age * 10.).floor() > (before * 10.).floor() {
                    if let Some(target) = target {
                        let feet = target.center - Vec3::Z * target.half.z;
                        let want = feet - s.at;
                        let angles = |v: Vec3| (v.y.atan2(v.x), v.z.atan2(v.truncate().length()));
                        let (wy, wp) = angles(want);
                        let (cy, cp) = angles(s.velocity);
                        let wrap = |d: f32| {
                            (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                                - std::f32::consts::PI
                        };
                        let step = 3_f32.to_radians();
                        let yaw = cy + wrap(wy - cy).clamp(-step, step);
                        let pitch = cp + wrap(wp - cp).clamp(-step, step);
                        s.velocity = vec3(
                            yaw.cos() * pitch.cos(),
                            yaw.sin() * pitch.cos(),
                            pitch.sin(),
                        ) * 500.;
                    }
                }
            } else {
                s.velocity.z -= 640. * dt;
            }
            let next = s.at + s.velocity * dt;
            let wall = w.sweep(s.at, next, Vec3::splat(8.));
            let hit = combat::contact_box(
                &combat::Context {
                    world: w,
                    targets: &bodies,
                },
                s.at,
                next,
                Vec3::splat(8.),
            );
            if let Some((victim, f)) = hit {
                s.at = s.at.lerp(next, f);
                s.ended = Some(s.age);
                if s.syringe {
                    // prj_syringe.tik: meansofdeath poison, so Alice gets the DrugFade view.
                    out.strike_poison(victim, 20., Vec3::ZERO);
                } else {
                    out.strike(victim, 10., Vec3::ZERO, combat::DamageKind::Other);
                }
            } else if wall.start_solid
                || wall.fraction < 1.
                || s.age >= if s.syringe { 5. } else { 3. }
            {
                s.at = s.at.lerp(next, wall.fraction);
                s.ended = Some(s.age);
            } else {
                s.at = next;
            }
            true
        });
    }
    pub fn step(
        &mut self,
        w: &World,
        eye: Vec3,
        active: bool,
        mobile: bool,
        notarget: bool,
        d: &Data,
        out: &mut Feedback,
    ) {
        if self.action == Action::Gone {
            return;
        }
        let dt = STEP;
        let clip = self.clip();
        let rig = d.boss();
        let duration = rig.duration(clip);
        let old = self.time;
        self.time += dt;
        self.pain_wait = (self.pain_wait - dt).max(0.);
        for cue in rig.audio.between(
            clip,
            crate::audio::events::Span {
                start: old,
                end: self.time,
                duration,
                frame_time: rig.frame(clip),
                looping: self.loops(),
                entered: old == 0.,
            },
        ) {
            out.cue_sounds.push((cue.path, self.at));
        }
        if self.dying() {
            if self.time >= duration {
                match self.action {
                    Action::DeathStart => self.set(Action::Malfunction),
                    Action::Malfunction => {
                        self.malfunctions += 1;
                        if self.malfunctions == 3 {
                            self.health = 0.;
                            self.set(Action::DeathEnd);
                        } else {
                            self.set(Action::Malfunction);
                        }
                    }
                    Action::DeathEnd => self.set(Action::Gone),
                    _ => {}
                }
            }
            return;
        }
        if !active {
            if self.action == Action::Idle {
                self.time = self.time % duration;
            }
            if self.action != Action::Idle && self.action != Action::Stand {
                self.set(Action::Idle);
            }
            if self.action == Action::Stand && self.time >= duration {
                self.set(Action::Idle);
            }
            return;
        }
        let (eye, notarget, victim) = self.opponents.aim(
            w,
            self.at + Vec3::Z * 110.,
            eye,
            notarget,
            matches!(
                self.action,
                Action::Cane | Action::Slap | Action::Rocket | Action::Cup
            ),
        );
        let to = eye - (self.at + Vec3::Z * 100.);
        let distance = to.truncate().length();
        let trace = w.sweep(self.at + Vec3::Z * 110., eye, Vec3::ZERO);
        let clear = !notarget && !trace.start_solid && trace.fraction >= 1.;
        // The victim's origin (feet): RANGE and the proj/melee events work from entity origins.
        let bodies = self.opponents.bodies(eye);
        let feet = bodies
            .iter()
            .find(|b| b.id == victim)
            .map_or(eye - Vec3::Z * 58., |b| b.center - Vec3::Z * b.half.z);
        let range = (feet - self.at).length();
        // Behavior Watch / GetCloseToEnemy turn toward the enemy at turnspeed 6 degrees per
        // 20 Hz think (c_madhatter.tik); only the `idle` states keep their heading.
        if clear
            && matches!(
                self.action,
                Action::Walk
                    | Action::Plain
                    | Action::Run
                    | Action::Cane
                    | Action::Slap
                    | Action::RocketDraw
                    | Action::Rocket
                    | Action::RocketBack
                    | Action::CupOpen
                    | Action::Cup
                    | Action::CupClose
            )
        {
            let yaw = to.y.atan2(to.x);
            let delta = (yaw - self.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            let turn = 6_f32.to_radians() * 20. * dt;
            self.yaw += delta.clamp(-turn, turn);
        } else if clear && matches!(self.action, Action::Idle | Action::Ready) {
            let yaw = to.y.atan2(to.x);
            let delta = (yaw - self.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            self.yaw += delta.clamp(-6. * dt, 6. * dt);
        }
        let event = match self.action {
            Action::Cane => Some(12.),
            Action::Slap => Some(14.),
            Action::Rocket => Some(1.),
            Action::Cup => Some(6.),
            _ => None,
        };
        if event.is_some_and(|f| old < f * rig.frame(clip) && self.time >= f * rig.frame(clip)) {
            if matches!(self.action, Action::Cane | Action::Slap) {
                // `melee 15 "" "" "<width length height>" 300 1` (fgamex86 Actor melee handler
                // FUN_10015440 / trace FUN_100fe6e0): a line from the actor's centre forward by
                // `length`, cut by the world, then every body touched by the box of half extents
                // (width, width, height) swept along it takes the hit. No facing or sight test.
                let (length, width, height) = if self.action == Action::Cane {
                    (128., 96., 64.)
                } else {
                    (48., 48., 48.)
                };
                let forward = vec3(self.yaw.cos(), self.yaw.sin(), 0.);
                let start = self.at + Vec3::Z * 132.5;
                let wall = w.sweep(start, start + forward * length, Vec3::ZERO);
                let end = start + forward * length * wall.fraction.min(1.);
                let half = vec3(width, width, height);
                let hit = bodies
                    .iter()
                    .filter_map(|b| {
                        combat::segment_box(start, end, b.center, b.half + half).map(|f| (b.id, f))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((id, _)) = hit {
                    out.strike(id, 15., forward * 300., combat::DamageKind::Other);
                }
            } else if self.shots.len() < 24 && !notarget {
                let syringe = self.action == Action::Rocket;
                let start = rig
                    .tag(
                        if syringe { "tag_finger" } else { "tag_saucer" },
                        clip,
                        self.time,
                        self.pose(),
                        false,
                    )
                    .translation;
                // Actor proj event (FUN_10012c90): aim at the enemy's origin. The teacup has
                // arc_bool set: time = horizontal distance / 500, vz = dz / time + 0.5 * time *
                // gravity, direction = normalize(horizontal * 500, vz); the projectile then
                // flies along it at its own speed.
                let delta = feet - start;
                let velocity = if syringe {
                    delta.normalize_or_zero() * 500.
                } else {
                    let flat = delta.truncate();
                    let h = flat.length().max(1.);
                    let t = h / 500.;
                    let vz = delta.z / t + 0.5 * t * 800.;
                    (flat / h * 500.).extend(vz).normalize_or_zero() * 600.
                };
                self.serial = self.serial.wrapping_add(1);
                self.shots.push(Shot {
                    at: start,
                    velocity,
                    age: 0.,
                    syringe,
                    id: self.serial,
                    ended: None,
                    player: combat::player_slot(victim),
                });
            }
        }
        if mobile
            && clear
            && matches!(self.action, Action::Walk | Action::Plain | Action::Run)
            && distance > 135.
        {
            use crate::ant::Timing;
            self.at = combat::walk_body(
                &d.arena,
                self.at,
                to.truncate().normalize_or_zero().extend(0.)
                    * d.speed("c_madhatter", clip).clamp(40., 240.)
                    * dt,
                vec3(36., 36., 124.),
            );
        }
        // State transitions are only evaluated on the 20 Hz actor think. ANIM_DONE is sticky
        // (true from the end of the first clip cycle until the state changes) and every CHANCE
        // is rolled on each evaluation.
        self.think += dt;
        if self.think < 0.05 {
            return;
        }
        self.think -= 0.05;
        let done = self.time >= duration;
        let ranged = |s: &mut Self| {
            if s.rand() < 0.5 {
                Action::CupOpen
            } else {
                Action::RocketDraw
            }
        };
        match self.action {
            Action::RocketDraw if done => {
                self.repeats = 0;
                self.set(Action::Rocket);
            }
            Action::CupOpen if done => {
                self.repeats = 0;
                self.set(Action::Cup);
            }
            // RANGED_*_FIRE: another shot on CHANCE 0.333, otherwise return/close. No cap.
            Action::Rocket | Action::Cup if done => {
                self.repeats = self.repeats.saturating_add(1);
                let again = self.rand() < 0.333;
                self.set(if again {
                    self.action
                } else if self.action == Action::Rocket {
                    Action::RocketBack
                } else {
                    Action::CupClose
                });
            }
            Action::Cane
            | Action::Slap
            | Action::RocketBack
            | Action::CupClose
            | Action::Pain
            | Action::Idle
            | Action::Ready
                if done || matches!(self.action, Action::Idle | Action::Ready) =>
            {
                // Attack and pain states end in APPROACH (pain via IDLE, whose HAVE_ENEMY
                // transition fires on the same think); the port's own Idle/Ready entry points
                // start the approach once the clip has played or immediately when mobile.
                if matches!(self.action, Action::Idle | Action::Ready) && !done {
                    return;
                }
                self.set(if notarget { Action::Idle } else { Action::Plain });
            }
            Action::Plain | Action::Walk | Action::Run => {
                if notarget {
                    if self.action != Action::Run || done {
                        self.set(Action::Idle);
                    }
                    return;
                }
                if !mobile {
                    // On the tower the Hatter cannot close in: he only shoots.
                    if done {
                        let next = ranged(self);
                        self.set(next);
                    }
                    return;
                }
                let melee = self.action != Action::Run && clear && range < 150.;
                if self.action != Action::Run && range >= 400. {
                    self.set(Action::Run);
                } else if melee {
                    let cane = self.rand() < 0.4;
                    self.set(if cane { Action::Cane } else { Action::Slap });
                } else if self.action == Action::Run {
                    if done && self.rand() < 0.4 {
                        let next = ranged(self);
                        self.set(next);
                    } else if done && range < 350. {
                        self.set(Action::Plain);
                    }
                } else if done && range >= 150. && self.rand() < 0.4 {
                    let next = ranged(self);
                    self.set(next);
                } else if done {
                    let switch = if self.action == Action::Plain { 0.5 } else { 0.2 };
                    if self.rand() < switch {
                        self.set(if self.action == Action::Plain {
                            Action::Walk
                        } else {
                            Action::Plain
                        });
                    }
                }
            }
            _ => {}
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.at.is_finite() && self.at.abs().max_element() < 20000. && self.yaw.is_finite(),
            "Invalid Hatter position"
        );
        for (n, t, max) in [
            ("boss", self.time, 60.),
            ("pain", self.pain, 2600.),
            ("pain wait", self.pain_wait, 1.),
            ("think", self.think, 1.),
        ] {
            state::clock(n, t, max)?;
        }
        ensure!(
            (0. ..=2600.).contains(&self.health)
                && self.malfunctions <= 3
                && self.repeats <= 255
                && self.shots.len() <= 24,
            "Invalid Hatter resources"
        );
        ensure!(
            if self.dying() {
                if matches!(self.action, Action::DeathEnd | Action::Gone) {
                    self.health == 0. && self.malfunctions == 3
                } else {
                    self.health == 100. && self.malfunctions < 3
                }
            } else {
                self.health > 100.
            },
            "Invalid death sequence"
        );
        let mut ids = std::collections::BTreeSet::new();
        for s in &self.shots {
            ensure!(
                s.at.is_finite()
                    && s.at.abs().max_element() < 100000.
                    && s.velocity.is_finite()
                    && s.velocity.length() < 5000.
                    && (0. ..=6.).contains(&s.age)
                    && s.ended
                        .is_none_or(|t| t.is_finite() && t >= 0. && t <= s.age)
                    && ids.insert(s.id),
                "Invalid Hatter projectile"
            );
            ensure!(
                s.player.is_none_or(|slot| slot < 2),
                "Invalid saved syringe player"
            );
        }
        Ok(())
    }
}
