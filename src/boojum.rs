//! Independently authored flying enemy and swept scream projectiles.
use crate::{
    assets::Assets,
    collision::World,
    combat::{self, Feedback, Target},
    skeletal::{Animation, Definition, Skeleton, Transform},
};
use anyhow::Result;
use macroquad::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum State {
    Fly,
    Scream,
    Pain,
    Dead,
}
/// Client-side `fx_cone` / `fx_wave` entity spawned by `tagspawn` at the mouth tag.
#[derive(Clone)]
struct Cone {
    origin: Vec3,
    rotation: Quat,
    velocity: Vec3,
    age: f32,
    alpha: f32,
    scale: f32,
    rate: f32,
    wave: bool,
}
/// attack_scream client frames: five cones + one cone at 16..26, the wave at 30.
pub const FX_FRAMES: [f32; 7] = [16., 18., 20., 22., 24., 26., 30.];
pub struct Fx {
    cone: crate::weapons::Prop,
    wave: crate::weapons::Prop,
}
thread_local! {
    static FX: std::cell::RefCell<Option<Fx>> = const { std::cell::RefCell::new(None) };
}
impl Fx {
    pub fn install(
        assets: &mut Assets,
        specs: &std::collections::BTreeMap<String, crate::texture::MaterialSpec>,
    ) -> Result<()> {
        if FX.with(|f| f.borrow().is_some()) {
            return Ok(());
        }
        let fx = Fx {
            cone: crate::weapons::Prop::load_animation(assets, "fx_cone", "idle1", specs)?,
            wave: crate::weapons::Prop::load_animation(assets, "fx_wave", "idle", specs)?,
        };
        FX.with(|f| *f.borrow_mut() = Some(fx));
        Ok(())
    }
}
/// Behaviour mode while the `fly` clip plays (c_boojum.st states).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    /// IDLE: `idle_base`, behaviour `Land`.
    #[default]
    Idle,
    /// START_APPROACH: `idle_to_fly`.
    Start,
    /// APPROACH: FlyCloseToEnemy.
    Approach,
    /// START_ATTACK: FlyCloseToEnemy until RANGE 200.
    StartAttack,
    /// END_ATTACK: FlyWander "fly" 200 10 10 1.
    EndAttack,
}
/// FlyToPoint state (vtable 0x101628bc): replans its heading every 0.3-0.6 s.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Flight {
    plan_at: f32,
    stuck: u32,
    goal: Vec3,
    detour: Option<Vec3>,
    /// Heading wanted at the last replan (degrees, pitch positive down).
    aim_pitch: f32,
    aim_yaw: f32,
    /// Per-think turn result the rendered angles ease toward.
    next_pitch: f32,
    next_yaw: f32,
    speed: f32,
    /// FlyCloseToEnemy goal refresh (0.1 s) / FlyWander goal timer.
    owner_at: f32,
    wander_goal: Vec3,
}
fn wrap180(a: f32) -> f32 {
    (a + 180.).rem_euclid(360.) - 180.
}
fn turn_toward(cur: f32, want: f32, max: f32) -> f32 {
    cur + wrap180(want - cur).clamp(-max, max)
}
/// Quake `vectoangles` as (pitch, yaw) in degrees, pitch positive looking down.
fn angles_of(v: Vec3) -> (f32, f32) {
    (-v.z.atan2(v.truncate().length()).to_degrees(), v.y.atan2(v.x).to_degrees())
}
fn forward(pitch: f32, yaw: f32) -> Vec3 {
    let (p, y) = (pitch.to_radians(), yaw.to_radians());
    vec3(p.cos() * y.cos(), p.cos() * y.sin(), -p.sin())
}
fn seed() -> u32 {
    0x2545_f491
}
#[derive(Clone, Copy)]
pub struct Timing {
    pub frame: f32,
    pub attack: f32,
    pub pain: f32,
    pub death: f32,
    /// Duration of `fly` (ANIM_DONE for its loop) and `idle_to_fly` (START_APPROACH).
    pub fly: f32,
    pub start: f32,
    /// `tag_emitter_mouth` (model space) at each scream frame 16,18..26; zero = unknown.
    pub mouth: [Vec3; 7],
    pub mouth_rot: [Quat; 7],
}
impl Timing {
    pub fn load(assets: &mut Assets) -> Result<Self> {
        let d = Definition::load(assets, "models/c_boojum.tik")?;
        let skeleton = Skeleton::parse(&assets.read(&format!("{}/{}", d.path, d.model))?)?;
        let mut read = |n: &str| {
            Animation::parse(
                &assets.read(&format!("{}/{}", d.path, d.animations[n]))?,
                skeleton.bones.len(),
            )
        };
        let attack = read("attack_scream")?;
        Ok(Self {
            frame: attack.frame_time,
            attack: attack.duration(),
            pain: read("pain1")?.duration(),
            death: read("death_part01")?.duration(),
            fly: read("fly")?.duration(),
            start: read("idle_to_fly")?.duration(),
            mouth: [Vec3::ZERO; 7],
            mouth_rot: [Quat::IDENTITY; 7],
        })
    }
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Wave {
    pub position: Vec3,
    pub direction: Vec3,
    pub age: f32,
    speed: f32,
    damage: f32,
    /// Projectile `seeker` degrees per 0.1 s (fx_boojum_wave.tik: 2); 0 for the scream shots.
    #[serde(default)]
    seeker: f32,
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Boojum {
    #[serde(default, skip_serializing_if = "crate::electric::inactive")]
    pub electric: f32,
    #[serde(default)]
    pub opponents: combat::Opponents,
    #[serde(default)]
    pub frozen: bool,
    #[serde(default)]
    pub recoil: combat::Recoil,
    pub notarget: bool,
    pub feet: Vec3,
    pub yaw: f32,
    pub health: f32,
    pub state: State,
    pub time: f32,
    pub active: bool,
    pub waves: Vec<Wave>,
    pub attacks: u32,
    pub shots: u32,
    home: Vec3,
    wait: f32,
    #[serde(default)]
    pub mode: Mode,
    #[serde(default)]
    pub pitch: f32,
    #[serde(default)]
    engaged: bool,
    #[serde(default)]
    blocked: bool,
    #[serde(default)]
    clock: f32,
    #[serde(default)]
    think: f32,
    #[serde(default)]
    mode_time: f32,
    #[serde(default = "seed")]
    rng: u32,
    #[serde(default)]
    flight: Flight,
    #[serde(skip)]
    cones: Vec<Cone>,
    // Cone events consume the same random stream as flight. Replaying them
    // on load would change subsequent steering and attack decisions.
    #[serde(default)]
    next_fx: usize,
    next_shot: usize,
    accumulator: f64,
    fall: f32,
}
impl Boojum {
    pub fn body_scale(&self, timing: Timing) -> f32 {
        if self.frozen {
            (2.5 - self.time).clamp(0., 1.)
        } else if self.health <= 0. {
            1. - ((self.time - timing.death) / 1.4).clamp(0., 1.)
        } else {
            1.
        }
    }

    pub fn validate_save(&self) -> Result<()> {
        anyhow::ensure!(
            (0.0..=1000.).contains(&self.health)
                && self.time >= 0.
                && self.next_shot <= 6
                && self.next_fx <= FX_FRAMES.len()
                && self.accumulator.abs() < 0.01
                && self.waves.len() <= 256
                && self.feet.is_finite()
                && self.recoil.valid()
                && (0. ..=crate::electric::LIFE).contains(&self.electric)
                && (!self.frozen || self.health == 0.)
                && self.home.is_finite()
                && self.pitch.is_finite()
                && self.flight.goal.is_finite()
                && ((self.state == State::Dead) == (self.health == 0.)),
            "Invalid saved Boojum"
        );
        anyhow::ensure!(
            self.waves.iter().all(|w| w.age >= 0.
                && w.speed > 0.
                && w.speed <= 5000.
                && (0.0..=1000.).contains(&w.damage)
                && w.position.is_finite()
                && w.direction.is_finite()
                && w.direction.length_squared() <= 1.01),
            "Invalid saved Boojum projectile"
        );
        Ok(())
    }
    pub fn new(feet: Vec3, delay: f32) -> Self {
        Self {
            opponents: Default::default(),
            frozen: false,
            recoil: combat::Recoil::default(),
            electric: 0.,
            notarget: false,
            feet,
            yaw: 0.,
            health: 70.,
            state: State::Fly,
            time: 0.,
            active: false,
            waves: Vec::new(),
            attacks: 0,
            shots: 0,
            home: feet,
            wait: delay,
            mode: Mode::Idle,
            pitch: 0.,
            engaged: false,
            blocked: false,
            clock: 0.,
            think: 0.,
            mode_time: 0.,
            rng: seed(),
            flight: Flight::default(),
            cones: Vec::new(),
            next_fx: 0,
            next_shot: 0,
            accumulator: 0.,
            fall: 0.,
        }
    }
    pub fn target(&self, id: usize) -> Target {
        Target {
            id,
            center: self.feet + Vec3::Z * 36.,
            half: vec3(24., 24., 28.),
        }
    }
    fn state(&mut self, s: State) {
        self.state = s;
        self.time = 0.;
        self.next_shot = 0;
        self.next_fx = 0;
        self.flight.speed = 0.;
    }
    /// Enter a c_boojum.st fly-clip state; the legs animation restarts.
    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.time = 0.;
        self.mode_time = 0.;
        self.flight = Flight { speed: 0., goal: self.flight.goal, wander_goal: self.flight.wander_goal, ..Flight::default() };
    }
    fn rand(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((self.rng >> 16) & 0x7fff) as f32 / 32768.
    }
    /// Entity orientation: yaw about Z, pitch (positive down) about Y.
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_z(self.yaw) * Quat::from_rotation_y(self.pitch.to_radians())
    }
    /// A scripted ambush already has a target. Attack transitions still require sight.
    pub fn ambush(&mut self) {
        self.active = true;
        self.engaged = true;
    }
    pub fn hit_attack(&mut self, hit: combat::Hit) -> Option<&'static str> {
        if self.health > 0. && hit.damage.is_finite() && hit.damage > 0. && self.active {
            self.recoil.hit(hit.knockback, 200.);
            crate::electric::hit(&mut self.electric, hit);
        }
        let was_alive = self.health > 0.;
        let sound = self.hit(hit.damage);
        if was_alive && self.health == 0. && hit.kind == combat::DamageKind::Ice {
            self.frozen = true;
            Some("sound/character/shared/freeze_death.wav")
        } else {
            sound
        }
    }
    pub fn hit(&mut self, damage: f32) -> Option<&'static str> {
        if !self.active || self.health <= 0. || !damage.is_finite() || damage <= 0. {
            return None;
        }
        self.health = (self.health - damage).max(0.);
        if self.health == 0. {
            self.state(State::Dead);
            Some("sound/character/boojum/death.wav")
        } else {
            self.engaged = true;
            if self.state != State::Pain {
                self.state(State::Pain);
            }
            Some("sound/character/boojum/pain01.wav")
        }
    }
    pub fn clip(&self, timing: Timing) -> (&'static str, f32, bool) {
        if self.frozen {
            return ("death_frozen", self.time.min(timing.frame * 6.), false);
        }
        match self.state {
            State::Fly => match self.mode {
                Mode::Idle => ("idle_base", self.time, true),
                Mode::Start => ("idle_to_fly", self.time, false),
                _ => ("fly", self.time, true),
            },
            State::Scream => ("attack_scream", self.time, false),
            State::Pain => ("pain1", self.time, false),
            State::Dead if self.time < timing.death => ("death_part01", self.time, false),
            State::Dead => ("death_part02", self.time - timing.death, true),
        }
    }
    pub fn advance(&mut self, dt: f32, world: &World, eye: Vec3, timing: Timing) -> Feedback {
        let mut f = Feedback::default();
        if !self.active || !dt.is_finite() || dt <= 0. {
            return f;
        }
        self.accumulator += dt.min(0.1) as f64;
        while self.accumulator + 1e-9 >= 1. / 120. {
            self.accumulator -= 1. / 120.;
            self.step(1. / 120., world, eye, timing, &mut f);
        }
        f
    }
    fn step(&mut self, dt: f32, world: &World, eye: Vec3, timing: Timing, out: &mut Feedback) {
        self.electric = (self.electric - dt).max(0.);
        for c in &mut self.cones {
            c.age += dt;
        }
        self.cones.retain(|c| c.age < 1.);
        self.feet += self.recoil.step(dt, world, self.target(0));
        self.time += dt;
        self.wait = (self.wait - dt).max(0.);
        let player = self.opponents.bodies(eye);
        self.waves.retain_mut(|w| {
            // FUN_100fb4c0: every 0.1 s turn yaw and pitch toward the enemy origin by at most
            // `seeker` degrees, then rebuild the velocity at projectile speed.
            if w.seeker > 0. && (w.age * 10.).floor() < ((w.age + dt) * 10.).floor() {
                if let Some(t) = player.first() {
                    let want = t.center - Vec3::Z * t.half.z - w.position;
                    let angles = |v: Vec3| (v.y.atan2(v.x), v.z.atan2(v.truncate().length()));
                    let (wy, wp) = angles(want);
                    let (cy, cp) = angles(w.direction);
                    let wrap = |d: f32| {
                        (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                            - std::f32::consts::PI
                    };
                    let step = w.seeker.to_radians();
                    let yaw = cy + wrap(wy - cy).clamp(-step, step);
                    let pitch = cp + wrap(wp - cp).clamp(-step, step);
                    w.direction =
                        vec3(yaw.cos() * pitch.cos(), yaw.sin() * pitch.cos(), pitch.sin());
                }
            }
            let next = w.position + w.direction * w.speed * dt;
            let ctx = combat::Context {
                world,
                targets: &player,
            };
            if let Some((id, _)) = combat::contact(&ctx, w.position, next, 5.) {
                out.strike(
                    id,
                    w.damage,
                    w.direction * if w.damage >= 7. { 300. } else { 80. },
                    combat::DamageKind::Other,
                );
                return false;
            }
            let hit = world.sweep(w.position, next, Vec3::splat(5.));
            w.position = w.position.lerp(next, hit.fraction);
            w.age += dt;
            !hit.start_solid && hit.fraction >= 1. && w.age < 1.
        });
        if self.state == State::Dead {
            self.fall = (self.fall + 400. * dt).min(400.);
            let center = self.target(0).center;
            let end = center - Vec3::Z * self.fall * dt;
            let t = world.sweep(center, end, self.target(0).half);
            if !t.start_solid {
                self.feet -= Vec3::Z * self.fall * dt * t.fraction;
            }
            if t.fraction < 1. {
                self.fall = 0.;
            }
            return;
        }
        let center = self.target(0).center;
        let (eye, notarget, _) = self.opponents.aim(
            world,
            center,
            eye,
            self.notarget,
            self.state == State::Scream,
        );
        self.clock += dt;
        self.mode_time += dt;
        self.think += dt;
        if self.wait > 0. {
            self.wait = (self.wait - dt).max(0.);
            return;
        }
        // The enemy's origin is its feet: projectiles, goals and RANGE all use it.
        let enemy = player
            .iter()
            .min_by(|a, b| {
                (a.center - eye)
                    .length_squared()
                    .total_cmp(&(b.center - eye).length_squared())
            })
            .map(|t| t.center - Vec3::Z * t.half.z)
            .unwrap_or(eye - Vec3::Z * 64.);
        let delta = enemy - self.feet;
        let distance = delta.length();
        let sight = world.sweep(center, eye, Vec3::splat(0.5));
        let facing = wrap180(delta.y.atan2(delta.x).to_degrees() - self.yaw.to_degrees()).abs();
        let sees = !notarget
            && !sight.start_solid
            && sight.fraction >= 1.
            && distance < 3000.
            && facing <= 135.;
        if notarget {
            self.engaged = false;
        } else if sees {
            self.engaged = true;
        }
        if notarget && self.state == State::Scream {
            self.state(State::Fly);
            self.set_mode(Mode::Idle);
        }
        let think = self.think + 1e-6 >= 0.05;
        if think {
            self.think = (self.think - 0.05).max(0.);
        }
        // ---- 20 Hz think: c_boojum.st transitions, then the active behaviour.
        if think {
            match self.state {
                State::Pain => {
                    if self.time >= timing.pain {
                        self.state(State::Fly);
                        self.set_mode(if self.engaged { Mode::Start } else { Mode::Idle });
                    }
                }
                State::Scream => {
                    // Watch: turnspeed 360 snaps the facing to the enemy each think.
                    if self.engaged || !notarget {
                        self.yaw = delta.y.atan2(delta.x);
                    }
                    if self.time >= timing.attack {
                        self.state(State::Fly);
                        self.set_mode(if self.engaged { Mode::EndAttack } else { Mode::Idle });
                    }
                }
                State::Fly => {
                    let done_after = match self.mode {
                        Mode::Start => timing.start,
                        _ => timing.fly,
                    };
                    let anim_done = self.mode_time >= done_after;
                    match self.mode {
                        Mode::Idle => {
                            if self.engaged {
                                self.set_mode(Mode::Start);
                            }
                        }
                        Mode::Start => {
                            if anim_done {
                                self.set_mode(Mode::Approach);
                            }
                        }
                        Mode::Approach => {
                            if sees && distance < 300. && (distance < 150. || self.rand() < 0.5) {
                                self.set_mode(Mode::StartAttack);
                            } else if anim_done && !self.engaged {
                                self.set_mode(Mode::Idle);
                            }
                        }
                        Mode::StartAttack => {
                            if !sees {
                                self.set_mode(Mode::Approach);
                            } else if distance < 200. {
                                self.start_scream(out);
                            }
                        }
                        Mode::EndAttack => {
                            if anim_done {
                                if distance < 100. && sees {
                                    self.start_scream(out);
                                } else {
                                    self.set_mode(Mode::Approach);
                                }
                            }
                        }
                    }
                    match self.mode {
                        Mode::Approach | Mode::StartAttack => self.fly_close(world, enemy),
                        Mode::EndAttack => self.fly_wander(world),
                        _ => {}
                    }
                }
                State::Dead => {}
            }
        }
        match self.state {
            State::Scream => {
                // c_boojum.tik client block: tagspawn fx_cone at 16..26, fx_wave at 30.
                while self.next_fx < 7 && self.time >= timing.frame * FX_FRAMES[self.next_fx] {
                    let i = self.next_fx;
                    let rot = self.rotation() * timing.mouth_rot[i];
                    let origin = self.feet + self.rotation() * timing.mouth[i];
                    let (speed, spread, alpha, rate, scale, wave) = if i == 6 {
                        (900., 0., 0.5, 4., 3., true)
                    } else {
                        (
                            [400., 450., 500., 550., 600., 650.][i],
                            if i < 2 { 30. } else { 50. },
                            0.04 + 0.02 * i as f32,
                            if i == 5 { 4.5 } else { 4. },
                            1.,
                            false,
                        )
                    };
                    let lateral = vec3(0., (self.rand() * 2. - 1.) * spread, (self.rand() * 2. - 1.) * spread);
                    self.cones.push(Cone {
                        origin,
                        rotation: rot,
                        velocity: rot * (vec3(speed, 0., 0.) + lateral),
                        age: 0.,
                        alpha,
                        scale,
                        rate,
                        wave,
                    });
                    self.next_fx += 1;
                }
                // Reviewed source model events: five small screams, then one wave.
                while self.next_shot < 6
                    && self.time >= timing.frame * (16. + 2. * self.next_shot as f32)
                {
                    let big = self.next_shot == 5;
                    let local = timing.mouth[self.next_shot];
                    // Native: projectile origin is the animated tag_emitter_mouth and the
                    // projectile is aimed at the enemy's origin.
                    let muzzle = if local == Vec3::ZERO {
                        center + Vec3::Z * 15.
                    } else {
                        self.feet + self.rotation() * local
                    };
                    self.next_shot += 1;
                    let path = world.sweep(center, muzzle, Vec3::splat(5.));
                    if path.start_solid || path.fraction < 1. {
                        continue;
                    }
                    self.waves.push(Wave {
                        position: muzzle,
                        direction: (enemy - muzzle).normalize_or_zero(),
                        age: 0.,
                        speed: if big { 900. } else { 600. },
                        damage: if big { 7. } else { 2. },
                        seeker: if big { 2. } else { 0. },
                    });
                    self.shots += 1;
                }
            }
            State::Fly => self.fly_move(dt, world),
            _ => {}
        }
    }
    fn start_scream(&mut self, out: &mut Feedback) {
        self.state(State::Scream);
        self.attacks += 1;
        out.sounds.push("sound/character/boojum/attack.wav");
    }
    /// FlyCloseToEnemy (vtable 0x10162914): goal = enemy origin + 3 up, refreshed every 0.1 s;
    /// FlyToPoint at 480 u/s, 10 degrees per think, no wobble.
    fn fly_close(&mut self, world: &World, enemy: Vec3) {
        if self.flight.owner_at <= self.clock {
            self.flight.goal = enemy + Vec3::Z * 3.;
            self.flight.owner_at = self.clock + 0.1;
        }
        self.fly_to_point(world, 480., 10., false);
    }
    /// FlyWander "fly" 200 10 10 1 (0x1002b6d0): new goal every 10 s or within 100 units,
    /// up to five random traces +-5000 in x/y and -250..+750 in z, keeping the farthest.
    fn fly_wander(&mut self, world: &World) {
        let origin = self.feet;
        if self.flight.owner_at <= self.clock
            || (self.flight.wander_goal - origin).length() < 100.
        {
            let mut best = 0.;
            for _ in 0..5 {
                let target = origin
                    + vec3(
                        self.rand() * 10000. - 5000.,
                        self.rand() * 10000. - 5000.,
                        self.rand() * 1000. - 250.,
                    );
                let center = self.target(0).center;
                let trace = world.sweep(center, center + (target - origin), self.target(0).half);
                let end = origin + (target - origin) * trace.fraction;
                let length = (end - origin).length();
                if length > best {
                    best = length;
                    self.flight.wander_goal = end;
                    if length > 1000. {
                        break;
                    }
                }
            }
            self.flight.goal = self.flight.wander_goal;
            self.flight.owner_at = self.clock + 10.;
        }
        self.fly_to_point(world, 200., 10., true);
    }
    /// FlyToPoint::Think (0x100330d0).
    fn fly_to_point(&mut self, world: &World, speed: f32, turn: f32, wobble: bool) {
        let half = self.target(0).half;
        self.flight.stuck = if self.blocked { self.flight.stuck + 1 } else { 0 };
        self.blocked = false;
        if self.flight.stuck > 2 || self.flight.plan_at <= self.clock {
            let mut interval = self.rand() * 0.3 + 0.3;
            self.flight.detour = None;
            let goal = self.flight.goal;
            let center = self.target(0).center;
            let trace = world.sweep(center, center + (goal - self.feet), half);
            if trace.fraction < 0.5 || self.flight.stuck > 2 {
                let (point, left) = self.choose_direction(world, interval);
                self.flight.detour = Some(point);
                interval = left;
                self.flight.stuck = 0;
            } else {
                self.flight.goal = self.feet + (goal - self.feet) * trace.fraction;
            }
            self.flight.plan_at = self.clock + interval;
            let aim = match self.flight.detour {
                Some(point) => point - self.feet,
                None => self.flight.goal - self.feet,
            };
            let (mut pitch, mut yaw) = angles_of(aim);
            if aim.length() > 150. && wobble && self.flight.detour.is_none() {
                yaw += self.rand() * 20. - 10.;
                pitch += self.rand() * 20. - 10.;
            }
            self.flight.aim_pitch = pitch;
            self.flight.aim_yaw = yaw;
        }
        let (yaw, pitch) = (self.yaw.to_degrees(), self.pitch);
        let aligned = wrap180(self.flight.aim_yaw - yaw).abs() < 0.01
            && wrap180(self.flight.aim_pitch - pitch).abs() < 0.01;
        self.flight.speed = if aligned { speed } else { speed * 0.8 };
        let next_yaw = turn_toward(yaw, self.flight.aim_yaw, turn);
        let next_pitch = turn_toward(pitch, self.flight.aim_pitch, turn);
        if wrap180(next_yaw - yaw).abs() > 0.5 || wrap180(next_pitch - pitch).abs() > 0.5 {
            self.flight.stuck = 0;
        }
        self.flight.next_yaw = next_yaw;
        self.flight.next_pitch = next_pitch;
    }
    /// Chase::ChooseRandomDirection with the detour fan (0x1002c2d0, mode 1): nine 45 degree
    /// headings from a random start, three pitches each (0/+-22), keep the longest clear run.
    fn choose_direction(&mut self, world: &World, interval: f32) -> (Vec3, f32) {
        const PITCH: [f32; 8] = [0., 22., -22., 0., 22., 0., 0., 0.];
        let speed = if self.flight.speed == 0. || self.flight.speed == 1. {
            100.
        } else {
            self.flight.speed
        };
        let reach = interval * speed;
        let base = self.rand() * 360.;
        let yaw0 = self.yaw.to_degrees();
        let center = self.target(0).center;
        let half = self.target(0).half;
        let mut best = (-1_f32, self.feet);
        for k in 0..9 {
            let yaw = yaw0 + (k as f32 * 45. + base).trunc();
            let start = (self.rand() * 5.) as usize;
            for pitch in &PITCH[start..start + 3] {
                let trace = world.sweep(center, center + forward(*pitch, yaw) * reach, half);
                if trace.start_solid || trace.all_solid {
                    continue;
                }
                let end = self.feet + forward(*pitch, yaw) * reach * trace.fraction;
                if trace.fraction > best.0 && end != best.1 {
                    best = (trace.fraction, end);
                    if trace.fraction > 0.9 {
                        return (end, interval * trace.fraction);
                    }
                }
            }
        }
        if best.0 <= 0. {
            (self.feet, 0.)
        } else {
            (best.1, interval * best.0)
        }
    }
    /// Per-frame flight: ease the angles toward the last think, move along the facing.
    fn fly_move(&mut self, dt: f32, world: &World) {
        let flying = matches!(self.mode, Mode::Approach | Mode::StartAttack | Mode::EndAttack);
        if !flying {
            return;
        }
        // 10 degrees per 0.05 s think.
        let rate = 200. * dt;
        let yaw = turn_toward(self.yaw.to_degrees(), self.flight.next_yaw, rate);
        self.yaw = yaw.to_radians();
        self.pitch = turn_toward(self.pitch, self.flight.next_pitch, rate);
        let velocity = forward(self.pitch, yaw) * self.flight.speed;
        if velocity == Vec3::ZERO {
            return;
        }
        let center = self.target(0).center;
        let half = self.target(0).half;
        let t = world.sweep(center, center + velocity * dt, half);
        if !t.start_solid {
            self.feet += velocity * dt * t.fraction;
            if t.fraction < 1. {
                self.blocked = true;
                let along = velocity - t.normal * velocity.dot(t.normal).min(0.);
                let a = self.target(0).center;
                let hit = world.sweep(a, a + along * dt * (1. - t.fraction), half);
                if !hit.start_solid {
                    self.feet += along * dt * (1. - t.fraction) * hit.fraction;
                }
            }
        } else {
            self.blocked = true;
        }
    }
    /// Native client entities: `fx_cone` (alpha .04-.14) per scream and one `fx_wave`
    /// (alpha .5); each flies along its tag-relative velocity, grows `scale + rate*age`
    /// and fades over its 1 s life. The server projectiles themselves are hidden.
    pub fn draw_waves(&self) {
        FX.with(|f| {
            let mut f = f.borrow_mut();
            let Some(fx) = f.as_mut() else { return };
            for c in &self.cones {
                let pose = Transform {
                    translation: c.origin + c.velocity * c.age,
                    rotation: c.rotation,
                };
                let prop = if c.wave { &mut fx.wave } else { &mut fx.cone };
                for mesh in prop.meshes_at(pose, c.scale + c.rate * c.age, true, c.age, true) {
                    crate::render_fx::skin_effect(mesh, c.age, c.alpha * (1. - c.age));
                }
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn screams_target_demons_even_when_alice_is_notarget() {
        let world = World::fixture(&[]);
        let mut b = Boojum::new(Vec3::ZERO, 0.);
        b.active = true;
        b.notarget = true;
        b.opponents.summon = Some(Target {
            id: crate::dice::SUMMON,
            center: vec3(220., 0., 60.),
            half: vec3(40., 40., 50.),
        });
        let mut damage = 0.;
        for _ in 0..120 * 5 {
            let f = b.advance(1. / 120., &world, vec3(-700., 0., 60.), timing());
            assert_eq!(f.damage, 0.);
            damage += f.summon_hits.iter().map(|h| h.damage).sum::<f32>();
        }
        assert!(damage > 0. && b.opponents.demon);
    }
    fn timing() -> Timing {
        Timing {
            frame: 0.05,
            attack: 1.8,
            pain: 0.4,
            death: 0.7,
            fly: 1.,
            start: 1.,
            mouth: [Vec3::ZERO; 7],
            mouth_rot: [Quat::IDENTITY; 7],
        }
    }
    #[test]
    fn dormant_paused_pain_and_dead_states_do_not_attack() {
        let world = World::fixture(&[]);
        let eye = vec3(220., 0., 50.);
        let mut b = Boojum::new(Vec3::ZERO, 0.);
        assert!(b.hit(35.).is_none());
        b.advance(1., &world, eye, timing());
        assert_eq!(b.time, 0.);
        b.active = true;
        b.advance(0., &world, eye, timing());
        assert_eq!(b.attacks, 0);
        assert!(b.hit(35.).is_some());
        assert_eq!(b.state, State::Pain);
        b.advance(0.1, &world, eye, timing());
        assert_eq!(b.shots, 0);
        assert!(b.hit(35.).is_some());
        assert_eq!(b.state, State::Dead);
        assert!(b.hit(35.).is_none());
        for _ in 0..50 {
            b.advance(0.1, &world, eye, timing());
        }
        assert_eq!(b.shots, 0);
        assert_eq!(b.health, 0.);
    }
    #[test]
    fn scripted_ambush_pursues_from_cover_without_firing_through_it() {
        let world = World::fixture(&[(vec3(150., -1000., -1000.), vec3(160., 1000., 1000.))]);
        let mut b = Boojum::new(Vec3::ZERO, 0.);
        b.ambush();
        let mut advanced = false;
        for _ in 0..360 {
            b.advance(1. / 120., &world, vec3(240., 0., 50.), timing());
            advanced |= b.feet.x > 20.;
        }
        assert!(advanced);
        assert_eq!((b.attacks, b.shots), (0, 0));
    }
    #[test]
    fn notarget_stops_pursuit_turning_and_unreleased_screams_then_resumes() {
        let world = World::fixture(&[]);
        let mut b = Boojum::new(Vec3::ZERO, 0.);
        b.active = true;
        b.notarget = true;
        b.state(State::Scream);
        for _ in 0..240 {
            assert_eq!(
                b.advance(1. / 120., &world, vec3(0., 240., 50.), timing())
                    .damage,
                0.
            );
        }
        assert_eq!((b.feet, b.yaw, b.shots), (Vec3::ZERO, 0., 0));
        b.notarget = false;
        for _ in 0..600 {
            b.advance(1. / 120., &world, vec3(240., 0., 50.), timing());
        }
        assert!(b.attacks > 0 && b.shots > 0);
    }
    #[test]
    fn six_screams_collide_and_damage_independent_of_display_rate() {
        let world = World::fixture(&[]);
        let eye = vec3(240., 0., 50.);
        let mut results = Vec::new();
        for fps in [30, 60, 144] {
            let mut b = Boojum::new(Vec3::ZERO, 0.);
            b.active = true;
            let mut damage = 0.;
            let mut impulse = Vec3::ZERO;
            for _ in 0..fps * 3 {
                let f = b.advance(1. / fps as f32, &world, eye, timing());
                damage += f.damage;
                impulse += f.impulse;
            }
            assert_eq!(b.attacks, 1);
            assert_eq!(b.shots, 6);
            assert_eq!(damage, 17.);
            assert!(
                impulse.x > 600.,
                "The large wave and five smaller screams must push Alice"
            );
            results.push((b.feet, damage));
        }
        for r in &results[1..] {
            assert!(r.0.distance(results[0].0) < 0.01);
            assert_eq!(r.1, results[0].1);
        }
    }
    #[test]
    fn restoring_mid_scream_preserves_flight_and_attack_decisions() {
        let world = World::fixture(&[]);
        let eye = vec3(180., 0., 50.);
        let mut b = Boojum::new(Vec3::ZERO, 0.);
        b.active = true;
        b.state(State::Scream);
        for _ in 0..124 {
            b.advance(1. / 120., &world, eye, timing());
        }
        assert!((1..7).contains(&b.next_fx));
        let mut restored: Boojum = serde_json::from_value(serde_json::to_value(&b).unwrap()).unwrap();
        for _ in 0..240 {
            b.advance(1. / 120., &world, eye, timing());
            restored.advance(1. / 120., &world, eye, timing());
        }
        assert_eq!(b.rng, restored.rng);
        assert_eq!(b.feet, restored.feet);
        assert_eq!(b.shots, restored.shots);
    }
    #[test]
    fn walls_stop_screams_and_flight_while_a_moving_player_can_dodge() {
        let wall = World::fixture(&[(vec3(90., -200., -200.), vec3(100., 200., 200.))]);
        let eye = vec3(240., 0., 50.);
        let mut b = Boojum::new(Vec3::ZERO, 0.);
        b.active = true;
        b.state(State::Scream);
        let mut damage = 0.;
        for _ in 0..600 {
            damage += b.advance(1. / 120., &wall, eye, timing()).damage;
        }
        assert_eq!(damage, 0.);
        assert!(b.feet.x < 66.1);
        let empty = World::fixture(&[]);
        let mut b = Boojum::new(Vec3::ZERO, 0.);
        b.active = true;
        for _ in 0..600 {
            b.advance(1. / 120., &empty, eye, timing());
        }
        assert!(b.shots > 0);
        b.hit(70.);
        let mut damage = 0.;
        for _ in 0..240 {
            damage += b
                .advance(1. / 120., &empty, eye + Vec3::Y * 200., timing())
                .damage;
        }
        assert_eq!(damage, 0.);
    }
}
