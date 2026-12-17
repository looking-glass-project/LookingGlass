//! Magma Man combat from supplied clip/cue data. Cooling time is an approximation:
//! the native MagmaMan class that drove STAGE is not present in the supplied scripts.
use crate::{
    clockwork::Rig,
    collision::World,
    combat::{self, DamageKind, Feedback, Hit, Opponents, Recoil, Target},
};
use anyhow::{ensure, Result};
use macroquad::prelude::*;
pub const MODEL: &str = "c_magmamen";
const DT: f32 = 1. / 120.;
pub const CLIPS: &[&str] = &[
    "idle1",
    "idle_2_ready",
    "ready",
    "rockready",
    "ready_scream",
    "walk_1",
    "walk_2",
    "walk_3",
    "attack_rock",
    "attack_rock2",
    "attack_firespit",
    "attack_magmapunch",
    "attack_2b",
    "pain_rock1",
    "pain_rock2",
    "pain_rock3",
    "pain_mag1",
    "pain_mag2",
    "pain_mag3",
    "death",
    "death2",
    "death_rock",
    "death_frozen",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Phase {
    Idle,
    Alert,
    Walk,
    Punch,
    Rock,
    Bash,
    Spit,
    Recover,
    Pain,
    Dead,
    /// Native SCREAM state (`ready_scream`), entered from READY with CHANCE 0.1.
    Scream,
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Magma {
    pub feet: Vec3,
    pub yaw: f32,
    pub scale: f32,
    pub health: f32,
    pub phase: Phase,
    pub time: f32,
    /// Native MagmaMan stage (+0x4f0, 1..=3) minus one; drives clips and attacks.
    pub form: u8,
    /// Seconds since the stage timer (+0x658) was last reset.
    #[serde(default)]
    pub stage_age: f32,
    /// Native lava flag (+0x654) from the previous think.
    #[serde(default)]
    pub lava: bool,
    /// Skin flag state: skin0 (none), +skin1 or +skin2. `None` follows `form` (old saves).
    #[serde(default)]
    pub skin: Option<u8>,
    /// Entity alpha (+0x1bc) consumed by the skins' `alphaGen fromEntity` crust layer.
    #[serde(default)]
    pub alpha: f32,
    /// Seconds into the current once-a-second heat/regen tick.
    #[serde(default)]
    heat_clock: f32,
    /// Native heat (+0x650, max 100, starts 0): soaks incoming damage; +5/s out of lava, -5/s in it.
    #[serde(default)]
    heat: i32,
    pub frozen: bool,
    pub variant: usize,
    pub opponents: Opponents,
    pub notarget: bool,
    pub shots: Vec<crate::snark::Shot>,
    /// A one-use source launch pad, resolved at placement creation, never on restore.
    pub launch: Option<Vec3>,
    /// Visual and hit-volume lift while standing in a pit deeper than the body.
    #[serde(default)]
    pub wade: f32,
    /// Floor decal origins (native `floordecal lava_puddle1_1 24` at the hand tags) not yet drawn.
    #[serde(skip)]
    pub puddles: Vec<Vec3>,
    velocity: Vec3,
    grounded: bool,
    launched: bool,
    cues: u8,
    cooldown: f32,
    /// `proj_accuracy` from c_magmamen.tik (0.5 at normal skill): fireball aim scatter.
    #[serde(default = "native_accuracy")]
    accuracy: f32,
    pain: f32,
    random: u32,
    serial: u32,
    recoil: Recoil,
    /// The map's authored PathNode graph (`maps/<name>.pth`): native Chase follows it when the
    /// enemy is not directly reachable, which is how Magma Man leaves a lava pit.
    #[serde(skip)]
    pub graph: Option<std::sync::Arc<(Vec<Vec3>, Vec<Vec<usize>>)>>,
    #[serde(skip)]
    route: Vec<usize>,
    #[serde(skip)]
    route_age: f32,
    #[serde(skip)]
    route_hold: f32,
}
impl Magma {
    pub fn new(feet: Vec3, yaw: f32, scale: f32, seed: usize) -> Self {
        Self {
            feet,
            yaw,
            scale,
            health: 200.,
            phase: Phase::Idle,
            time: 0.,
            form: 0,
            stage_age: 0.,
            lava: false,
            skin: None,
            alpha: 0.,
            heat_clock: 0.,
            heat: 0,
            frozen: false,
            variant: 0,
            opponents: Default::default(),
            notarget: false,
            shots: vec![],
            launch: None,
            wade: 0.,
            velocity: Vec3::ZERO,
            grounded: false,
            launched: false,
            cues: 0,
            puddles: Vec::new(),
            cooldown: 0.,
            accuracy: native_accuracy(),
            pain: 0.,
            random: seed as u32,
            serial: 0,
            recoil: Default::default(),
            graph: None,
            route: Vec::new(),
            route_age: 0.,
            route_hold: 0.,
        }
    }
    pub fn target(&self, id: usize) -> Target {
        Target {
            id,
            center: self.feet + Vec3::Z * (32. * self.scale + self.wade),
            half: vec3(44., 44., 32.) * self.scale,
        }
    }
    /// The collision hull on the pit floor, independent of the wading lift.
    fn body(&self) -> Target {
        Target {
            id: 0,
            center: self.feet + Vec3::Z * 32. * self.scale,
            half: vec3(44., 44., 32.) * self.scale,
        }
    }
    /// Where the rig is drawn: Magma Men wade with their torso above the lava.
    pub fn origin(&self) -> Vec3 {
        self.feet + Vec3::Z * self.wade
    }
    /// The rig origin is at the feet; idle is a low puddle and walk/attack poses
    /// stand ~95 units tall at scale 0.75.
    pub(crate) fn update_wade(&mut self, world: &World) {
        // Deep pits would bury the whole body; keep the legs (about 30 units at
        // scale 1) under the surface so the torso stands clear, as on PC.
        self.wade = lava_surface(world, self.feet, self.scale)
            .map_or(0., |s| (s - LEGS_UNDER_LAVA * self.scale - self.feet.z).max(0.));
    }
    pub fn place(&mut self, world: &World) {
        if !self.grounded && self.launch.is_none() {
            let b = self.body();
            if let Some(p) = world.actor_footing(self.feet, Vec3::Z * b.half.z, b.half, 1024.) {
                self.feet = p;
            }
            self.grounded = true;
        }
        self.update_wade(world);
    }
    pub fn loops(&self) -> bool {
        matches!(self.phase, Phase::Idle | Phase::Walk)
    }
    pub fn clip(&self) -> &'static str {
        if self.frozen {
            return "death_frozen";
        }
        match self.phase {
            Phase::Idle => {
                if self.form == 2 {
                    "rockready"
                } else {
                    "idle1"
                }
            }
            Phase::Alert => "idle_2_ready",
            Phase::Scream => "ready_scream",
            Phase::Walk => ["walk_1", "walk_2", "walk_3"][self.form as usize],
            Phase::Punch => "attack_magmapunch",
            Phase::Rock => "attack_rock",
            Phase::Bash => "attack_rock2",
            Phase::Spit => "attack_firespit",
            Phase::Recover => "attack_2b",
            Phase::Pain => {
                if self.form == 2 {
                    ["pain_rock1", "pain_rock2", "pain_rock3"][self.variant]
                } else {
                    ["pain_mag1", "pain_mag2", "pain_mag3"][self.variant]
                }
            }
            Phase::Dead => {
                if self.form == 2 {
                    "death_rock"
                } else {
                    ["death", "death2"][self.variant % 2]
                }
            }
        }
    }
    pub fn sample_time(&self, data: &impl Rig) -> f32 {
        if self.frozen {
            self.time.min(32. * data.frame(MODEL, self.clip()))
        } else {
            self.time
        }
    }
    pub fn visual_scale(&self, data: &impl Rig) -> f32 {
        self.scale
            * if self.health > 0. {
                1.
            } else {
                (1. - (self.time - data.duration(MODEL, self.clip())) / 1.4).clamp(0., 1.)
            }
    }
    /// The skin flag set shown now (0 base, 1 `+skin1`, 2 `+skin2`).
    pub fn skin_index(&self) -> u8 {
        self.skin.unwrap_or(self.form).min(2)
    }
    /// Put the actor straight into a stage with its fresh skin, as the native stage
    /// transition does (used for placements and checks).
    pub fn set_form(&mut self, form: u8) {
        self.form = form.min(2);
        self.skin = Some(self.form);
        self.stage_age = 0.;
        self.alpha = 0.;
    }
    /// Native `MagmaMan` think (FUN_10094220): a 10 s stage timer that is reset whenever
    /// the lava flag flips, counts stages up out of lava and down in it, and keeps the
    /// skin flags and crust alpha separate from the stage.
    fn think_stage(&mut self, lava: bool) {
        let skin = self.skin_index();
        let mut stage = self.form + 1;
        let (mut skin, mut alpha) = (skin, self.alpha);
        let toggled = self.lava != lava;
        self.lava = lava;
        self.stage_age += DT;
        if toggled {
            self.stage_age = 0.;
            if lava && stage == 3 {
                skin = 1;
                alpha = 1.;
            }
        }
        if !lava {
            if stage < 3 {
                alpha = self.stage_age / STAGE_SECONDS;
            }
        } else if stage >= 2 {
            alpha = 1. - self.stage_age / STAGE_SECONDS;
        }
        if self.stage_age > STAGE_SECONDS {
            self.stage_age = 0.;
            if !lava {
                stage = (stage + 1).min(3);
                if stage == 2 {
                    skin = 1;
                    alpha = 0.;
                } else if stage == 3 {
                    skin = 2;
                    alpha = 0.;
                }
            } else {
                stage = stage.saturating_sub(1).max(1);
                if stage == 2 {
                    skin = 0;
                    alpha = 1.;
                } else if stage == 3 {
                    skin = 1;
                    alpha = 1.;
                } else {
                    skin = 0;
                    alpha = 0.;
                }
            }
        }
        self.skin = Some(skin);
        self.alpha = alpha.clamp(0., 1.);
        let form = stage - 1;
        if form != self.form {
            self.form = form;
            if self.loops() {
                self.time = 0.;
            }
        }
        // Once a second: -5 heat out of lava is invisible, but lava heals +5 up to max.
        self.heat_clock += DT;
        while self.heat_clock >= 1. {
            self.heat_clock -= 1.;
            if lava {
                self.health = (self.health + LAVA_REGEN).min(MAX_HEALTH);
                self.heat = (self.heat - 5).max(0);
            } else {
                self.heat = (self.heat + 5).min(MAX_HEAT);
            }
        }
    }
    /// Uniform 0..1 from the actor's own generator.
    fn roll(&mut self) -> f32 {
        self.random = self.random.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.random >> 16 & 0x7fff) as f32 / 32768.
    }
    /// Native `crandom(range)`: uniform in [-range, range].
    fn crandom(&mut self, range: f32) -> f32 {
        (self.roll() * 2. - 1.) * range
    }
    pub fn set(&mut self, phase: Phase) {
        self.phase = phase;
        self.time = 0.;
        self.cues = 0;
    }
    pub fn hit(&mut self, hit: Hit) -> Option<&'static str> {
        if self.health <= 0.
            || !hit.damage.is_finite()
            || hit.damage <= 0.
            || hit.kind.means() == DamageKind::FireSword
        {
            return None;
        }
        self.opponents.demon |= hit.kind.is_demon();
        // Native damage override FUN_10094800: heat absorbs damage first (all of it when
        // heat > damage, rounded), the remainder goes to the base handler.
        let mut hit = hit;
        let absorbed = if self.heat as f32 > hit.damage { hit.damage.round() as i32 } else { self.heat };
        self.heat -= absorbed;
        hit.damage -= absorbed as f32;
        if hit.damage <= 0. {
            return None;
        }
        self.health = (self.health - hit.damage).max(0.);
        self.recoil.hit(hit.knockback, 200.);
        self.random = self.random.wrapping_mul(1664525).wrapping_add(1013904223);
        self.variant = (self.random >> 16) as usize % 3;
        if self.health == 0. {
            self.frozen = hit.kind.means() == DamageKind::Ice;
            self.set(Phase::Dead);
            return Some(if self.frozen || (self.form < 2 && self.variant % 2 == 1) {
                "sound/character/magma_man/death2.wav"
            } else if self.form == 2 {
                "sound/character/magma_man/death_rock.wav"
            } else {
                "sound/character/magma_man/death.wav"
            });
        } else if hit.damage >= 25. && self.pain == 0. {
            self.pain = 0.4;
            self.set(Phase::Pain);
            return Some(if self.form == 2 {
                [
                    "sound/character/magma_man/twitcha.wav",
                    "sound/character/magma_man/pain_rock2.wav",
                    "sound/character/magma_man/pain_rock3.wav",
                ][self.variant]
            } else {
                [
                    "sound/character/magma_man/pain_mag1.wav",
                    "sound/character/magma_man/pain_mag2.wav",
                    "sound/character/magma_man/pain_mag3.wav",
                ][self.variant]
            });
        }
        None
    }
    fn shots(&mut self, world: &World, eye: Vec3, out: &mut Feedback) {
        let targets = self.opponents.bodies(eye);
        self.shots.retain_mut(|s| {
            let end = s.position + s.direction * 700. * DT;
            let hit = combat::contact(
                &combat::Context {
                    world,
                    targets: &targets,
                },
                s.position,
                end,
                4.,
            );
            let wall = world.sweep(s.position, end, Vec3::splat(4.));
            s.position = s.position.lerp(end, hit.map_or(wall.fraction, |(_, f)| f));
            s.age += DT;
            if let Some((id, _)) = hit {
                out.strike(id, 25., s.direction * 30., DamageKind::FireSword);
            }
            hit.is_none() && !wall.start_solid && wall.fraction >= 1. && s.age < 2.
        });
    }
    /// Shortest PathNode route from the node nearest the feet to the node nearest `goal`
    /// (native Chase over the `.pth` graph); returns the next waypoint to walk to.
    fn route_toward(&mut self, goal: Vec3) -> Option<Vec3> {
        let graph = self.graph.clone()?;
        let (nodes, links) = (&graph.0, &graph.1);
        if nodes.len() < 2 {
            return None;
        }
        self.route_age += DT;
        if self.route.is_empty() || self.route_age >= 4. {
            self.route_age = 0.;
            let nearest = |p: Vec3| {
                (0..nodes.len()).min_by(|&a, &b| nodes[a].distance(p).total_cmp(&nodes[b].distance(p)))
            };
            let (start, end) = (nearest(self.feet)?, nearest(goal)?);
            if start == end {
                // Already at the node nearest the enemy: the route is done, walk directly.
                self.route.clear();
                return None;
            }
            let mut dist = vec![f32::INFINITY; nodes.len()];
            let mut prev = vec![usize::MAX; nodes.len()];
            let mut open = vec![start];
            dist[start] = 0.;
            while let Some(k) = (0..open.len()).min_by(|&a, &b| dist[open[a]].total_cmp(&dist[open[b]])) {
                let u = open.swap_remove(k);
                if u == end {
                    break;
                }
                for &v in links.get(u).into_iter().flatten() {
                    let nd = dist[u] + nodes[u].distance(nodes[v]);
                    if nd < dist[v] {
                        dist[v] = nd;
                        prev[v] = u;
                        if !open.contains(&v) {
                            open.push(v);
                        }
                    }
                }
            }
            if dist[end].is_infinite() {
                self.route.clear();
                return None;
            }
            let mut path = vec![end];
            while prev[*path.last()?] != usize::MAX {
                path.push(prev[*path.last()?]);
            }
            path.reverse();
            self.route = path;
        }
        // Waypoints already reached are dropped, including the last: then the route ends.
        while !self.route.is_empty() {
            let n = nodes[self.route[0]];
            if self.feet.truncate().distance(n.truncate()) < 40. && (self.feet.z - n.z).abs() < 80. {
                self.route.remove(0);
            } else {
                break;
            }
        }
        let n = nodes[*self.route.first()?];
        Some(n)
    }
    fn fall(&mut self, world: &World) {
        if !self.launched {
            if let Some(v) = self.launch {
                self.velocity = v;
            }
            self.launched = true;
        }
        self.velocity.z = (self.velocity.z - 800. * DT).max(-800.);
        let b = self.body();
        let delta = self.velocity * DT;
        let t = world.sweep(b.center, b.center + delta, b.half);
        if !t.start_solid {
            self.feet += delta * t.fraction;
        }
        if t.start_solid {
            self.velocity = Vec3::ZERO;
        } else if t.fraction < 1. {
            self.velocity -= t.normal * self.velocity.dot(t.normal).min(0.);
            if t.normal.z > 0.65 {
                self.velocity = Vec3::ZERO;
            }
        }
    }
    /// Walk client frame commands: `sound step1..6.wav` (walk_1 0/13, walk_2 0/17, walk_3 0/18).
    fn footsteps(&mut self, old: f32, data: &impl Rig, out: &mut Feedback) {
        if self.phase != Phase::Walk {
            return;
        }
        let steps: [(f32, &'static str); 2] = match self.form {
            0 => [(0., "step1"), (13., "step2")],
            1 => [(0., "step3"), (17., "step4")],
            _ => [(0., "step5"), (18., "step6")],
        };
        let clip = self.clip();
        let (period, frame) = (data.duration(MODEL, clip), data.frame(MODEL, clip));
        if period <= 0. {
            return;
        }
        for (f, name) in steps {
            let t = f * frame;
            let (a, b) = (old % period, self.time % period);
            let crossed = if b >= a { a <= t && t < b || old == 0. && t == 0. } else { t >= a || t < b };
            if crossed {
                out.volume_sounds.push((
                    match name {
                        "step1" => "sound/character/magma_man/step1.wav",
                        "step2" => "sound/character/magma_man/step2.wav",
                        "step3" => "sound/character/magma_man/step3.wav",
                        "step4" => "sound/character/magma_man/step4.wav",
                        "step5" => "sound/character/magma_man/step5.wav",
                        _ => "sound/character/magma_man/step6.wav",
                    },
                    self.feet,
                    0.9,
                ));
            }
        }
    }
    /// walk_1 / walk_2 server frame commands: `floordecal lava_puddle1_1 24 tag_hand_left|right`.
    fn drop_puddles(&mut self, old: f32, data: &impl Rig) {
        if self.phase != Phase::Walk || self.form > 1 {
            return;
        }
        let events: [(f32, &str); 2] = if self.form == 0 {
            [(0., "tag_hand_left"), (12., "tag_hand_right")]
        } else {
            [(0., "tag_hand_left"), (17., "tag_hand_right")]
        };
        let clip = self.clip();
        let (period, frame) = (data.duration(MODEL, clip), data.frame(MODEL, clip));
        if period <= 0. {
            return;
        }
        for (f, tag) in events {
            let t = f * frame;
            let (a, b) = (old % period, self.time % period);
            let crossed = if b >= a { a <= t && t < b || old == 0. && t == 0. } else { t >= a || t < b };
            if crossed {
                let local = data.tag(clip, t, tag).translation;
                self.puddles
                    .push(self.feet + Quat::from_rotation_z(self.yaw) * local * self.scale);
            }
        }
    }
    pub fn step(&mut self, world: &World, eye: Vec3, data: &impl Rig, out: &mut Feedback) {
        self.shots(world, eye, out);
        if self.health <= 0. {
            self.time = (self.time + DT).min(data.duration(MODEL, self.clip()) + 3.);
            return;
        }
        self.fall(world);
        let old_time = self.time;
        self.time += DT;
        if self.loops() && self.time > 3600. {
            self.time = 0.;
        }
        self.cooldown = (self.cooldown - DT).max(0.);
        self.pain = (self.pain - DT).max(0.);
        self.think_stage(in_lava(world, self.feet, self.scale));
        self.drop_puddles(old_time, data);
        self.footsteps(old_time, data, out);
        let recoil = self.recoil.step(DT, world, self.body());
        self.feet = combat::walk_body_liquids(world, self.feet, recoil, self.body().half, 8);
        self.update_wade(world);
        let b = self.target(0);
        let (aim, notarget, _) = self.opponents.aim(
            world,
            b.center,
            eye,
            self.notarget,
            !self.loops() && self.phase != Phase::Pain,
        );
        let delta = aim - b.center;
        let distance = delta.length();
        // Sight comes from head height: a low puddle in a sunken pool would otherwise be
        // hidden behind the bank and never notice anyone standing at its edge.
        let sight = b.center + Vec3::Z * 40. * self.scale;
        let trace = world.sweep(sight, aim, Vec3::splat(0.5));
        let visible = !notarget && distance < 800. && !trace.start_solid && trace.fraction >= 1.;
        let routed = self.phase == Phase::Walk && !self.route.is_empty();
        if visible && !routed && matches!(self.phase, Phase::Idle | Phase::Walk | Phase::Alert) {
            let angle = (delta.y.atan2(delta.x) - self.yaw + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            self.yaw =
                (self.yaw + angle.clamp(-2.5 * DT, 2.5 * DT)).rem_euclid(std::f32::consts::TAU);
        }
        let facing = delta.truncate().length_squared() < 1.
            || vec2(self.yaw.cos(), self.yaw.sin()).dot(delta.truncate().normalize_or_zero()) > 0.8;
        let duration = data.duration(MODEL, self.clip());
        if old_time == 0. {
            if let Some(sound) = match self.phase {
                Phase::Rock => Some("sound/character/magma_man/attack_rock.wav"),
                Phase::Bash => Some("sound/character/magma_man/attack_rock2.wav"),
                Phase::Recover => Some("sound/character/magma_man/attack_2b.wav"),
                _ => None,
            } {
                out.sounds.push(sound);
            }
        }
        if self.phase == Phase::Scream && old_time == 0. {
            out.volume_sounds
                .push(("sound/character/magma_man/ready_scream.wav", b.center, 0.9));
        }
        if self.phase == Phase::Spit {
            let cue = 2. * data.frame(MODEL, self.clip());
            if old_time < cue && self.time >= cue {
                out.sounds
                    .push("sound/character/magma_man/attack_firespit.wav");
            }
        }
        match self.phase {
            Phase::Idle => {
                if visible {
                    self.set(Phase::Alert);
                }
            }
            Phase::Alert | Phase::Pain | Phase::Recover | Phase::Scream => {
                if self.time >= duration {
                    // Native READY (c_magmamen.st): each evaluation tests !HAVE_ENEMY, then
                    // CHANCE 0.1 (CHANCE = rand()/32768 < value, FUN @1000d6b0) -> SCREAM, else
                    // APPROACH. SCREAM ends at ANIM_DONE back in READY, so it can repeat.
                    // Only Alert and Scream lead into READY; Pain/Recover go to the approach.
                    let ready = matches!(self.phase, Phase::Alert | Phase::Scream);
                    if ready && visible && self.roll() < 0.1 {
                        self.set(Phase::Scream);
                    } else {
                        self.set(Phase::Walk);
                        self.cooldown = 0.25;
                    }
                }
            }
            Phase::Walk => {
                if !visible {
                    self.set(Phase::Idle);
                    return;
                }
                if facing
                    && self.cooldown == 0.
                    && distance < if self.form == 2 { 120. } else { 150. } * self.scale
                {
                    self.set(if self.form == 2 {
                        Phase::Rock
                    } else {
                        Phase::Punch
                    });
                } else if self.form < 2 && facing && self.cooldown == 0. && self.time >= duration {
                    // Native c_magmamen.st ANIM_DONE: 30% punch, else 50% spit beyond 250.
                    if self.roll() < 0.3 {
                        self.set(Phase::Punch);
                    } else if distance > 250. && self.roll() < 0.5 {
                        self.set(Phase::Spit);
                    } else {
                        self.time = 0.;
                    }
                } else {
                    let speed = data.speed(MODEL, self.clip()).min(320.) * self.scale * DT;
                    let half = self.target(0).half;
                    // Native walks forward along its facing and turns toward its Chase goal at a
                    // limited rate, so it never steps backwards or sideways while it turns. Natively the walk
                    // never stops for the turn (heading stays within ~25 degrees of facing in a CE log),
                    // so a misaligned body keeps walking forward on an arc at reduced speed.
                    let turn = |yaw: &mut f32, heading: Vec3| -> f32 {
                        let want = heading.y.atan2(heading.x);
                        let err = (want - *yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                            - std::f32::consts::PI;
                        *yaw = (*yaw + err.clamp(-2.5 * DT, 2.5 * DT)).rem_euclid(std::f32::consts::TAU);
                        err - err.clamp(-2.5 * DT, 2.5 * DT)
                    };
                    let direct = delta.with_z(0.).normalize_or_zero();
                    let forward = |yaw: f32, heading: Vec3| {
                        let f = vec3(yaw.cos(), yaw.sin(), 0.);
                        f * speed * f.dot(heading).max(0.35)
                    };
                    let motion = forward(self.yaw, direct);
                    let mut next = combat::walk_body_slope(world, self.feet, motion, half, 8, 16., true, 0.5);
                    // Native Chase follows its Path until the path ends: once a PathNode route is
                    // started it is walked to its last node, never alternated with direct steps.
                    if self.route.is_empty() {
                        if next == self.feet && in_lava(world, self.feet, self.scale) {
                            // Pit walls are taller than a stair: climb out of the lava directly.
                            next = combat::walk_body_lift(world, self.feet, motion, half, 8, 64., false);
                        }
                        if next == self.feet && motion != Vec3::ZERO {
                            // Still blocked: start a route toward the enemy.
                            self.route_age = 0.;
                            let _ = self.route_toward(aim - Vec3::Z * 40. * self.scale);
                        }
                    }
                    if !self.route.is_empty() {
                        if let Some(way) = self.route_toward(aim - Vec3::Z * 40. * self.scale) {
                            let toward = (way - self.feet).with_z(0.).normalize_or_zero();
                            if toward != Vec3::ZERO {
                                turn(&mut self.yaw, toward);
                                let step = forward(self.yaw, toward);
                                next = combat::walk_body_slope(world, self.feet, step, half, 8, 16., true, 0.5);
                                if next == self.feet && step != Vec3::ZERO {
                                    next = combat::walk_body_lift(world, self.feet, step, half, 8, 64., false);
                                }
                            }
                        }
                    }
                    self.feet = next;
                }
            }
            Phase::Punch | Phase::Rock | Phase::Bash => {
                let phase = self.phase;
                let events: &[(f32, f32, f32, f32)] = match phase {
                    Phase::Rock => &[(11., 112., 10., 15.)],
                    Phase::Bash => &[(13., 145., 145., 40.)],
                    _ => &[
                        (10., 64., 24., 10.),
                        (11., 128., 24., 10.),
                        (12., 256., 24., 10.),
                        (13., 384., 24., 10.),
                        (14., 512., 24., 10.),
                        (15., 768., 24., 10.),
                        (16., 800., 24., 10.),
                    ],
                };
                for (i, &(frame, range, width, damage)) in events.iter().enumerate() {
                    if self.cues & (1 << i) != 0
                        || self.time < frame * data.frame(MODEL, self.clip())
                    {
                        continue;
                    }
                    self.cues |= 1 << i;
                    if i == 0 && phase == Phase::Punch {
                        out.sounds
                            .push("sound/character/magma_man/attack_magmapunch.wav");
                    }
                    let direction = vec3(self.yaw.cos(), self.yaw.sin(), 0.);
                    let targets = self.opponents.bodies(eye);
                    let hits = if phase == Phase::Bash {
                        targets
                            .iter()
                            .filter(|t| {
                                t.center.distance(b.center) < range * self.scale && {
                                    let tr = world.sweep(b.center, t.center, Vec3::splat(0.5));
                                    !tr.start_solid && tr.fraction >= 1.
                                }
                            })
                            .map(|t| t.id)
                            .collect::<Vec<_>>()
                    } else {
                        melee_hit(
                            world,
                            &targets,
                            self.origin(),
                            direction,
                            range,
                            width,
                            if phase == Phase::Punch { 64. } else { 10. },
                        )
                        .into_iter()
                        .collect()
                    };
                    for id in hits {
                        out.strike(
                            id,
                            damage,
                            Vec3::ZERO,
                            if phase == Phase::Punch {
                                DamageKind::Fire
                            } else {
                                DamageKind::Other
                            },
                        );
                        if phase == Phase::Punch {
                            self.set(Phase::Recover);
                            break;
                        }
                    }
                    if self.phase != phase {
                        break;
                    }
                }
                if self.phase == phase && self.time >= duration {
                    self.set(if phase == Phase::Punch {
                        Phase::Recover
                    } else {
                        Phase::Walk
                    });
                    self.cooldown = 0.25;
                }
            }
            Phase::Spit => {
                let frame = 10. * data.frame(MODEL, self.clip());
                if self.cues == 0 && self.time >= frame {
                    self.cues = 1;
                    let position = self.origin()
                        + Quat::from_rotation_z(self.yaw)
                            * data.tag(self.clip(), frame, "tag_mouth").translation
                            * self.scale;
                    let scatter = (1. - self.accuracy) * 64.;
                    let target = aim
                        + vec3(
                            self.crandom(scatter),
                            self.crandom(scatter),
                            self.crandom(scatter),
                        );
                    let direction = (target - position).normalize_or_zero();
                    let muzzle = world.sweep(b.center, position, Vec3::splat(4.));
                    if !notarget
                        && direction.length_squared() > 0.5
                        && !muzzle.start_solid
                        && muzzle.fraction >= 1.
                        && self.shots.len() < 4
                    {
                        self.serial = self.serial.wrapping_add(1);
                        self.shots.push(crate::snark::Shot {
                            serial: self.serial,
                            position,
                            direction,
                            age: 0.,
                        });
                    }
                }
                if self.time >= duration {
                    self.set(Phase::Walk);
                    self.cooldown = 0.35;
                }
            }
            Phase::Dead => {}
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.feet.is_finite()
                && self.yaw.is_finite()
                && (0.01..=10.).contains(&self.scale)
                && (0. ..=200.).contains(&self.health)
                && (0. ..=86400.).contains(&self.time)
                && self.form < 3
                && (0. ..=STAGE_SECONDS).contains(&self.stage_age)
                && (0. ..=1.).contains(&self.alpha)
                && self.skin.is_none_or(|k| k < 3)
                && (0. ..=1.).contains(&self.heat_clock)
                && (0..=MAX_HEAT).contains(&self.heat)
                && self.variant < 3
                && (0. ..=0.4).contains(&self.cooldown)
                && (0. ..=0.4).contains(&self.pain)
                && self.recoil.valid()
                && self.velocity.is_finite()
                && self.velocity.length() <= 4000.
                && self
                    .launch
                    .is_none_or(|v| v.is_finite() && v.length() <= 4000.)
                && self.shots.len() <= 4,
            "Invalid Magma Man state"
        );
        ensure!(
            (self.health == 0.) == (self.phase == Phase::Dead)
                && (!self.frozen || self.health == 0.),
            "Invalid Magma death"
        );
        let mut ids = std::collections::BTreeSet::new();
        for s in &self.shots {
            ensure!(
                ids.insert(s.serial)
                    && s.position.is_finite()
                    && s.direction.is_finite()
                    && (s.direction.length() - 1.).abs() < 0.01
                    && (0. ..=2.).contains(&s.age),
                "Invalid Magma fireball"
            );
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests;

const MAX_HEAT: i32 = 100;
/// Native `melee` event (FUN_10015440 -> FUN_100fe6e0): a point test from the entity origin
/// (feet) to origin + forward * reach, rising 50, is cut short at the first world hit
/// ("MeleeAttack - World test"); a (width, width, height) box centred on that segment then
/// hits any damageable entity along it. Reach, width and height are not scaled by the model.
fn melee_hit(
    world: &World,
    targets: &[Target],
    start: Vec3,
    direction: Vec3,
    reach: f32,
    width: f32,
    height: f32,
) -> Option<usize> {
    let mut end = start + direction * reach + Vec3::Z * 50.;
    // The punch starts at the rig origin, often less than 0.1 above the floor.
    let wall = world.sweep(start, end, Vec3::ZERO);
    if wall.start_solid {
        return None;
    }
    if wall.fraction < 1. {
        end = start.lerp(end, wall.fraction);
    }
    targets
        .iter()
        .filter_map(|t| {
            let f = combat::segment_box(start, end, t.center, t.half + vec3(width, width, height))?;
            // The inflated contact box can extend through a thin wall.
            let sight = world.sweep(start, t.center, Vec3::ZERO);
            (!sight.start_solid && sight.fraction >= 1.).then_some((t.id, f))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}
fn native_accuracy() -> f32 {
    0.5
}
/// Native stage length (double at 0x1015caa0 and float at 0x1015c1d8 are both 10).
const STAGE_SECONDS: f32 = 10.;
/// Native in-lava health regen per second (double at 0x1015c338), capped at max health.
const LAVA_REGEN: f32 = 5.;
const MAX_HEALTH: f32 = 200.;
/// Lava depth left over the legs when a deep pit lifts the drawn rig.
const LEGS_UNDER_LAVA: f32 = 6.;
/// The original MagmaMan think tests the actor's watertype (contents bit 8) over
/// its body column, like Quake's waterlevel, not just the floor point. Pit lava
/// brushes need not reach the floor, so sample up the 64-unit hull.
fn lava_start(world: &World, feet: Vec3, scale: f32) -> Option<f32> {
    (0..=8)
        .map(|i| feet.z + (1. + i as f32 * 8.) * scale)
        .find(|&z| world.liquid_at(vec3(feet.x, feet.y, z)) & 8 != 0)
}
fn in_lava(world: &World, feet: Vec3, scale: f32) -> bool {
    // FUN_1000b800 sets watertype from the contents at the origin (feet) point alone;
    // the head and mid-body probes only set the water level, never the lava flag.
    world.liquid_at(feet + Vec3::Z * scale) & 8 != 0
}
/// Height of the lava surface over the actor, if any part of its body is in lava.
fn lava_surface(world: &World, feet: Vec3, scale: f32) -> Option<f32> {
    let start = lava_start(world, feet, scale)?;
    let point = vec3(feet.x, feet.y, start);
    let lava = |z: f32| world.liquid_at(vec3(point.x, point.y, z)) & 8 != 0;
    let (mut low, mut high) = (point.z, point.z + 8.);
    while lava(high) {
        low = high;
        high += 8.;
        if high - point.z > 1024. {
            return None;
        }
    }
    for _ in 0..6 {
        let mid = (low + high) * 0.5;
        if lava(mid) { low = mid } else { high = mid }
    }
    Some(low)
}

