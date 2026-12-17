//! Independently authored Demon Dice simulation. Original assets supply poses and event frames.
use crate::{
    assets::Assets,
    collision::World,
    combat::{self, Context, Hit, Target},
    skeletal::{Animation, Definition, Skeleton, Transform},
};
use anyhow::{ensure, Result};
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

// Stable reserved combat IDs also fit the save format's bounded numeric domain.
pub const ALICE: usize = 5_000_000;
// Separate from Duchess::ID: a player shot must reach the boss damage handler.
pub const SUMMON: usize = 4_500_000;
const STEP: f32 = 1. / 120.;
pub const MODELS: [&str; 3] = ["c_demon_lesser", "c_demon_normal", "c_demon_king"];
const IDLE: [&str; 3] = ["idle_fly1", "idle1", "idle"];
const MOVE: [&str; 3] = ["fly_fast", "walk_fast", "walk"];
const MELEE: [&str; 3] = ["melee", "attack1", "melee1a"];
const RANGED: [&str; 3] = ["ranged", "attack3", "attack2"];
/// Summon model scale: the tiki `scale` of c_demon_lesser / normal / king (1.0, 1.0, 1.4). FUN_10061030
/// never calls setScale on the new actor (only the rift is scaled, by its own pip-total factor), so
/// nothing is applied on top. The hull is the fixed tiki `setsize`.
const SIZE: [f32; 3] = [1., 1., 1.4];
/// Shield, poof and appear effects have no verified native scale; they keep their previous size.
const FX_SIZE: [f32; 3] = [1.25, 1.5, 2.8];
const HEALTH: [f32; 3] = [50., 100., 200.];
const TOSS: &str = "sound/weapon/dice/dice_toss.wav";
const OPEN: &str = "sound/weapon/dice/dice_rift_open.wav";
const CLOSE: &str = "sound/weapon/dice/dice_rift_close.wav";
pub const SOUNDS: [&str; 42] = [
    TOSS,
    OPEN,
    CLOSE,
    "sound/weapon/shared/small_drop.wav",
    "sound/character/demon/lesser/dmnlsr_attkfist.wav",
    "sound/character/demon/lesser/dmnlsr_attkltng.wav",
    "sound/character/demon/normal/dmnnrm_attk1.wav",
    "sound/character/demon/normal/dmnnrm_attk3.wav",
    "sound/character/demon/king/king_melee1.wav",
    "sound/character/demon/king/king_attack2.wav",
    "sound/character/demon/king/king_attack2.wav",
    "sound/character/demon/king/king_breath1.wav",
    "sound/character/demon/king/king_death.wav",
    "sound/character/demon/king/king_death2.wav",
    "sound/character/demon/king/king_fly.wav",
    "sound/character/demon/king/king_idle1.wav",
    "sound/character/demon/king/king_melee1.wav",
    "sound/character/demon/king/king_melee2.wav",
    "sound/character/demon/king/king_pain1.wav",
    "sound/character/demon/king/king_pain2.wav",
    "sound/character/demon/king/king_pain3.wav",
    "sound/character/demon/king/king_runattack.wav",
    "sound/character/demon/king/king_runattack_start.wav",
    "sound/character/demon/king/step1.wav",
    "sound/character/demon/king/step2.wav",
    "sound/character/demon/lesser/dmnlsr_attkfist.wav",
    "sound/character/demon/lesser/dmnlsr_attkltng.wav",
    "sound/character/demon/lesser/dmnlsr_death2.wav",
    "sound/character/demon/lesser/dmnlsr_pain1.wav",
    "sound/character/demon/lesser/dmnlsr_pain2.wav",
    "sound/character/demon/lesser/dmnlsr_pain3.wav",
    "sound/character/demon/normal/dmnnrm_attk1.wav",
    "sound/character/demon/normal/dmnnrm_attk2.wav",
    "sound/character/demon/normal/dmnnrm_attk3.wav",
    "sound/character/demon/normal/dmnnrm_death1.wav",
    "sound/character/demon/normal/dmnnrm_idle1.wav",
    "sound/character/demon/normal/dmnnrm_idle2.wav",
    "sound/character/demon/normal/dmnnrm_idle3.wav",
    "sound/character/demon/normal/dmnnrm_pain1.wav",
    "sound/character/demon/normal/dmnnrm_pain2.wav",
    "sound/character/demon/normal/dmnnrm_pain3.wav",
    "sound/character/demon/normal/dmnnrm_shield.wav",
];

#[derive(Clone, Copy)]
pub struct Timing {
    pub duration: f32,
    pub frame: f32,
}
pub struct Data {
    pub attacks: [[Timing; 2]; 3],
    clips: [std::collections::BTreeMap<String, Animation>; 3],
    skeletons: Vec<Skeleton>,
    events: Vec<crate::animation_events::Model>,
}
impl Data {
    fn timing(&self, d: &Demon) -> Timing {
        self.clips[d.kind].get(d.clip().0).map_or(
            Timing {
                duration: 1.4,
                frame: 0.05,
            },
            |c| Timing {
                duration: c.duration(),
                frame: c.frame_time,
            },
        )
    }
    fn tag(&self, d: &Demon, tag: &str) -> Transform {
        if let (Some(s), Some(c)) = (
            self.skeletons.get(d.kind),
            self.clips[d.kind].get(d.clip().0),
        ) {
            if let Some(i) = s
                .bones
                .iter()
                .position(|b| b.name.eq_ignore_ascii_case(tag))
            {
                let pose = s.global_pose(&c.sample(d.time, d.clip().1));
                let rotation = Quat::from_rotation_z(d.yaw);
                return Transform {
                    translation: d.feet + rotation * pose[i].translation * SIZE[d.kind],
                    rotation: rotation * pose[i].rotation,
                };
            }
        }
        Transform {
            translation: d.center(),
            rotation: Quat::from_rotation_z(d.yaw),
        }
    }
    fn muzzle(&self, d: &Demon, tag: &str) -> Vec3 {
        self.tag(d, tag).translation
    }
    fn speed(&self, d: &Demon) -> f32 {
        self.clips[d.kind].get(d.clip().0).map_or(110., |c| {
            (c.distance / c.duration() * SIZE[d.kind]).max(60.)
        })
    }
}
impl Data {
    pub fn load(assets: &mut Assets) -> Result<Self> {
        let mut attacks = [[Timing {
            duration: 1.,
            frame: 0.05,
        }; 2]; 3];
        let mut clips = std::array::from_fn(|_| std::collections::BTreeMap::new());
        let mut skeletons = Vec::new();
        let mut events = Vec::new();
        for k in 0..3 {
            let def = Definition::load(assets, &format!("models/{}.tik", MODELS[k]))?;
            let skeleton = Skeleton::parse(&assets.read(&format!("{}/{}", def.path, def.model))?)?;
            for (name, file) in &def.animations {
                let clip = Animation::parse(
                    &assets.read(&format!("{}/{file}", def.path))?,
                    skeleton.bones.len(),
                )?;
                if let Some(i) = [MELEE[k], RANGED[k]].iter().position(|n| *n == name) {
                    attacks[k][i] = Timing {
                        duration: clip.duration(),
                        frame: clip.frame_time,
                    };
                }
                clips[k].insert(name.clone(), clip);
            }
            skeletons.push(skeleton);
            events.push(crate::animation_events::Model::load(
                assets,
                &format!("models/{}.tik", MODELS[k]),
            )?);
        }
        Ok(Self {
            attacks,
            clips,
            skeletons,
            events,
        })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Die {
    pub position: Vec3,
    velocity: Vec3,
    pub age: f32,
    pub resting: bool,
    pub pip: u8,
    /// Position at the previous 20 Hz physics frame and how far the next one has progressed;
    /// the native client interpolates between server frames.
    #[serde(skip)]
    prev: Option<Vec3>,
    #[serde(skip)]
    blend: f32,
}
impl Die {
    pub fn shown(&self) -> Vec3 {
        self.prev
            .map_or(self.position, |p| p.lerp(self.position, self.blend.clamp(0., 1.)))
    }
}
/// fgame `sv_fps` 20: entity physics (FUN_10077790) runs once per 0.05 s server frame.
const FRAME: f32 = 0.05;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Phase {
    Appear,
    Idle,
    Move,
    Melee,
    Ranged,
    Claw,
    Ice,
    ChargeStart,
    Charge,
    ChargeHit,
    Follow,
    Recover,
    Pain,
    Dead,
    Vanish,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Demon {
    pub kind: usize,
    pub feet: Vec3,
    pub yaw: f32,
    pub health: f32,
    pub phase: Phase,
    pub time: f32,
    life: f32,
    idle: f32,
    cooldown: f32,
    target: Option<usize>,
    hostile: bool,
    fired: u8,
    #[serde(default)]
    frozen: bool,
    #[serde(default)]
    recoil: combat::Recoil,
    #[serde(default)]
    shield: f32,
    /// Seconds since the held target was last seen (Actor enemy memory, native default 30 s).
    #[serde(default)]
    unseen: f32,
    /// Emerge launch velocity (FUN_10061030): (direction x 100, 50), ballistic until it lands.
    #[serde(default)]
    hop: Vec3,
    /// Time since the last 20 Hz actor think.
    #[serde(default)]
    think: f32,
}
impl Demon {
    pub fn center(&self) -> Vec3 {
        self.feet + Vec3::Z * 40.
    }
    /// The tiki's `loopsound` for the current clip (volume 0.6, radius 256 in every demon tiki).
    pub fn loop_sound(&self) -> Option<&'static str> {
        match (self.kind, self.phase) {
            (0, Phase::Idle | Phase::Appear) => Some("sound/character/demon/lesser/dmnlsr_flynrml.wav"),
            (0, Phase::Move) => Some("sound/character/demon/lesser/dmnlsr_flyfast.wav"),
            (1, Phase::Move) => Some("sound/character/demon/normal/dmnnrm_walkfast.wav"),
            _ => None,
        }
    }
    pub fn target(&self) -> Target {
        Target {
            id: SUMMON,
            center: self.feet + Vec3::Z * 40.,
            half: vec3(32., 32., 40.),
        }
    }
    fn set(&mut self, phase: Phase) {
        self.phase = phase;
        self.time = 0.;
        self.fired = 0;
    }
    pub fn clip(&self) -> (&'static str, bool) {
        match self.phase {
            Phase::Appear | Phase::Idle => (IDLE[self.kind], true),
            Phase::Move => (MOVE[self.kind], true),
            Phase::Melee => (MELEE[self.kind], false),
            Phase::Ranged => (RANGED[self.kind], false),
            Phase::Claw => ("attack2", false),
            Phase::Ice => ("attack1", false),
            Phase::ChargeStart => ("run_attack1a", false),
            Phase::Charge => ("run_attack1b", true),
            Phase::ChargeHit => ("run_attack1c", false),
            Phase::Follow => ("melee1b", false),
            Phase::Recover => ("melee1a2", false),
            Phase::Pain => ("pain1", false),
            Phase::Dead if self.frozen => ("death_frozen", false),
            Phase::Dead => (["death2", "death", "death2"][self.kind], false),
            Phase::Vanish => ("poof", false),
        }
    }
}
/// The open rift before the summon steps out of it. `FUN_10060f80` posts event 0x101b5400
/// (`FUN_10061300`, which spawns the actor through SafeSpawn and launches it) 3.0 s after the rift
/// opens (`_DAT_1015cd54`); a failed spawn there closes the rift and refunds the will.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rift {
    /// Where the rift entity sits: the end of a point trace from 64 units above to 64 below the first
    /// die (FUN_100605b0, mask 0x6180001). It never moves.
    pub feet: Vec3,
    pub kind: usize,
    pub age: f32,
    /// Where the summon is placed when it steps out (SafeSpawn around the rift, FUN_10061030).
    #[serde(default)]
    pub spawn: Option<Vec3>,
}
/// FUN_100605b0 sends the rift `resize` (postdelay 5.0, scaletime 0.5, start 1.0, end 0.01): it keeps
/// its full size for 5 s, then shrinks to a hundredth over 0.5 s, and is removed at 10 s.
fn rift_shrink(age: f32) -> f32 {
    1. - (age - 5.).clamp(0., 0.5) / 0.5 * 0.99
}
/// Seconds between the rift opening and the summon stepping out of it.
const EMERGE: f32 = 3.;
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Bolt {
    position: Vec3,
    velocity: Vec3,
    age: f32,
    hostile: bool,
    #[serde(default)]
    ice: bool,
    #[serde(default)]
    id: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Beam {
    pub a: Vec3,
    pub b: Vec3,
    pub life: f32,
    pub kind: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    /// Derived from the player's current targeting flags, not a separate save setting.
    #[serde(skip)]
    pub notarget: bool,
    #[serde(skip)]
    pub rage: bool,
    #[serde(skip)]
    pub difficulty: crate::powerups::Difficulty,
    #[serde(default)]
    frame: f32,
    /// Seconds after the throw at which the rift opens. `DemonDice::Throw` (FUN_1005ef90) posts the
    /// rift event (0x101b5458, FUN_10060f80) after the frame time plus the length of the throw
    /// velocity scaled by 0.005, and FUN_100605b0 opens the rift at the first die wherever it is
    /// by then. Checked in the running game: an unlocked throw (1.5) opened at 1.56 s, locked
    /// ones at 2.1 to 2.4 s. Zero for saves from before this was traced.
    #[serde(default)]
    land: f32,
    #[serde(default)]
    forced_king: bool,
    #[serde(default)]
    next_id: u32,
    pub dice: Vec<Die>,
    /// Landed dice: w_throwndice's `smoke` animation hides the die and starts its smoke emitter
    /// until the projectile's 8 second life ends.
    #[serde(default)]
    pub smoke: Vec<Smoke>,
    pub demon: Option<Demon>,
    #[serde(default)]
    pub rift: Option<Rift>,
    /// The rift entity after the summon has stepped out of it. FUN_100605b0 creates it at the
    /// SafeSpawn point and it never moves or follows the actor; it stays until its own remove event
    /// 10.0 s after opening (_DAT_1015c1d8), whatever happens to the summon.
    #[serde(default)]
    pub glows: Vec<Rift>,
    bolts: Vec<Bolt>,
    #[serde(default)]
    pub beams: Vec<Beam>,
    seed: u32,
    pub cooldown: f32,
    /// Seconds since the thrown dice reappeared in Alice's hand; negative while they are away.
    #[serde(default = "no_regen")]
    regen: f32,
    time: f32,
    accumulator: f64,
    #[serde(default)]
    world_accumulator: f64,
    #[serde(skip)]
    quake: Quake,
}
/// The native earthquake globals (fgamex86 `_DAT_101cd57c` end time and `_DAT_101cd580` magnitude).
/// FUN_1006d750 sets them from the `earthquake` tiki event: the magnitude is scaled by
/// `1 - max(0, distance - 50) / radius` (nothing happens beyond the radius), the end is now plus the
/// duration, and with the decay flag a 0.1 s timer takes `magnitude / (duration * 10)` off each tick
/// (FUN_100681f0). While it runs, the per-frame player update (FUN_100b82e0) writes a random
/// `damage_angles` of x, y = rand(-1, 1) * magnitude * 2 and z = rand(-1, 1) * magnitude * 3; cgamex86
/// subtracts it from the view angles before rebuilding the view axes (checked live: pitch, yaw, roll).
#[derive(Clone, Debug, Default)]
struct Quake {
    mag: f32,
    left: f32,
    reduce: f32,
    tick: f32,
    clock: f32,
    kick: Vec3,
}
impl Quake {
    fn start(&mut self, mag: f32, duration: f32, radius: Option<f32>, decay: bool, distance: f32) {
        let mut mag = mag;
        if let Some(radius) = radius {
            let gap = (distance - 50.).max(0.);
            if radius < gap {
                return;
            }
            mag *= 1. - gap / radius;
        }
        self.mag = mag;
        self.left = duration;
        self.reduce = if decay && duration > 0. { mag / (duration * 10.) } else { 0. };
        self.tick = 0.;
    }
    fn step(&mut self, seed: &mut u32) {
        if self.left <= 0. {
            return;
        }
        self.left -= STEP;
        self.tick += STEP;
        while self.tick >= 0.1 {
            self.tick -= 0.1;
            self.mag = (self.mag - self.reduce).max(0.);
        }
        // The kick is rewritten every 20 Hz server frame.
        self.clock += STEP;
        if self.clock >= 0.05 || self.kick == Vec3::ZERO {
            self.clock = 0.;
            let mut roll = || {
                *seed = seed.wrapping_mul(214013).wrapping_add(2531011);
                ((*seed >> 16) & 0x7fff) as f32 / 32768.
            };
            self.kick = vec3(
                (roll() * 2. - 1.) * self.mag * 2.,
                (roll() * 2. - 1.) * self.mag * 2.,
                (roll() * 2. - 1.) * self.mag * 3.,
            );
        }
    }
}
fn no_regen() -> f32 {
    99.
}
impl Default for State {
    fn default() -> Self {
        Self {
            notarget: false,
            rage: false,
            difficulty: Default::default(),
            frame: 0.,
            land: 0.,
            forced_king: false,
            next_id: 0,
            dice: vec![],
            smoke: vec![],
            demon: None,
            rift: None,
            glows: vec![],
            bolts: vec![],
            beams: vec![],
            seed: 0x6d2b79f5,
            cooldown: 0.,
            regen: no_regen(),
            time: 0.,
            accumulator: 0.,
            world_accumulator: 0.,
            quake: Quake::default(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Smoke {
    pub position: Vec3,
    pub age: f32,
    pub left: f32,
}
#[derive(Default)]
pub struct Feedback {
    pub hits: Vec<Hit>,
    pub sounds: Vec<&'static str>,
    pub spatial_sounds: Vec<(&'static str, Vec3)>,
    pub refund: f32,
}
fn eligible(t: &Target) -> bool {
    t.id != SUMMON
        && t.id != ALICE
        && !(crate::interaction::SHOT_BASE..crate::encounters::BASE).contains(&t.id)
}
fn visible(world: &World, a: Vec3, b: Vec3) -> bool {
    let h = world.sweep(a, b, Vec3::splat(0.5));
    !h.start_solid && h.fraction >= 1.
}
pub fn tier(pips: &[u8]) -> usize {
    let total: u8 = pips.iter().sum();
    if pips.len() == 3 && total >= 13 {
        2
    } else if pips.len() >= 2 && total >= 9 {
        1
    } else {
        0
    }
}
impl State {
    /// Age of the hand reappearance burst, while it is still visible.
    /// Camera angle kick in degrees (pitch, yaw, roll) while an earthquake runs.
    pub fn view_kick(&self) -> Vec3 {
        if self.quake.left > 0. { self.quake.kick } else { Vec3::ZERO }
    }
    pub fn return_age(&self) -> Option<f32> {
        (0. ..1.9).contains(&self.regen).then_some(self.regen)
    }
    pub fn ready(&self) -> bool {
        self.cooldown <= 0. && self.dice.is_empty() && self.demon.is_none() && self.rift.is_none()
    }
    pub fn throw(&mut self, count: u8, origin: Vec3, direction: Vec3) -> bool {
        self.throw_at(count, origin, direction, None)
    }
    /// fgame `DemonDice::Throw` (FUN_1005ef90). Unlocked: the view forward times 300, scaled by
    /// 0.005, launched at speed 300. Locked on an enemy (the pentagram target): the offset to it
    /// plus half of sv_gravity upward, scaled by 0.005 and launched at the distance. Dice 2 and 3
    /// leave 0.2 of a speed to the left and right of the first.
    pub fn throw_at(
        &mut self,
        count: u8,
        origin: Vec3,
        direction: Vec3,
        target: Option<Vec3>,
    ) -> bool {
        if !self.ready()
            || !(1..=3).contains(&count)
            || !origin.is_finite()
            || !direction.is_finite()
        {
            return false;
        }
        self.time = 0.;
        self.forced_king = count == 3 && self.rage;
        self.cooldown = 6.;
        self.regen = -1.;
        for i in 0..count {
            // Private deterministic generator: saving mid-throw cannot reroll a summon.
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            let pip = (self.seed % 6 + 1) as u8;
            let forward = direction.normalize_or_zero();
            let (aim, speed) = match target.filter(|t| t.is_finite()) {
                Some(t) => ((t - origin + Vec3::Z * 400.) * 0.005, (t - origin).length()),
                None => (forward * 300. * 0.005, 300.),
            };
            if i == 0 {
                self.land = FRAME + aim.length();
            }
            let right = forward.cross(Vec3::Z).normalize_or_zero();
            let side = match i {
                1 => -right * 0.2,
                2 => right * 0.2,
                _ => Vec3::ZERO,
            };
            self.dice.push(Die {
                position: origin,
                velocity: (aim + side) * speed,
                age: 0.,
                resting: false,
                pip,
                prev: None,
                blend: 1.,
            });
        }
        true
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.dice.len() <= 3
                && self.bolts.len() <= 32
                && self.seed != 0
                && (0.0..=6.).contains(&self.cooldown)
                && (0.0..=9.).contains(&self.time)
                && (0.0..=30.).contains(&self.land)
                && self.accumulator.is_finite()
                && self.accumulator.abs() < 0.01
                && self.world_accumulator.is_finite()
                && self.world_accumulator.abs() < 0.01,
            "Invalid saved Demon Dice clock"
        );
        ensure!(
            self.dice.iter().all(|d| d.position.is_finite()
                && d.velocity.is_finite()
                && (0.0..=8.1).contains(&d.age)
                && (1..=6).contains(&d.pip)),
            "Invalid saved thrown dice"
        );
        ensure!(
            self.rift.as_ref().is_none_or(|r| r.feet.is_finite()
                && r.kind < 3
                && (0.0..=EMERGE + 0.5).contains(&r.age)),
            "Invalid saved Demon Dice rift"
        );
        ensure!(
            self.glows.len() <= 8
                && self.glows.iter().all(|r| r.feet.is_finite()
                    && r.kind < 3
                    && (0.0..=10.5).contains(&r.age)),
            "Invalid saved Demon Dice rift"
        );
        if let Some(d) = &self.demon {
            ensure!(
                self.dice.is_empty()
                    && d.kind < 3
                    && (d.kind == 2
                        || !matches!(
                            d.phase,
                            Phase::Ice
                                | Phase::ChargeStart
                                | Phase::Charge
                                | Phase::ChargeHit
                                | Phase::Follow
                                | Phase::Recover
                        ))
                    && (d.kind == 1 || d.phase != Phase::Claw)
                    && d.feet.is_finite()
                    && d.yaw.is_finite()
                    && (0.0..=HEALTH[d.kind]).contains(&d.health)
                    && (d.health > 0. || matches!(d.phase, Phase::Dead | Phase::Vanish))
                    && (0.0..=1e9).contains(&d.life)
                    && d.recoil.valid()
                    && d.hop.is_finite()
                    && d.hop.length_squared() <= 400_f32.powi(2)
                    && (0.0..=1.).contains(&d.shield)
                    && (0.0..=1e9).contains(&d.time)
                    && (0.0..=3.).contains(&d.cooldown)
                    && (0.0..=3.).contains(&d.idle)
                    && d.fired <= 7,
                "Invalid saved demon"
            );
        }
        ensure!(
            self.bolts.iter().all(|b| b.position.is_finite()
                && b.velocity.is_finite()
                && (0.0..=3.).contains(&b.age)),
            "Invalid saved demon projectile"
        );
        ensure!(
            self.beams.len() <= 128
                && self.beams.iter().all(|b| b.a.is_finite()
                    && b.b.is_finite()
                    && (0.0..=0.2).contains(&b.life)
                    && b.kind < 3),
            "Invalid saved demon beam"
        );
        Ok(())
    }
    #[cfg(test)]
    pub fn hurt(&mut self, damage: f32) {
        self.hit(Hit {
            id: SUMMON,
            damage,
            kind: combat::DamageKind::Other,
            knockback: Vec3::ZERO,
        });
    }
    pub fn hit(&mut self, hit: Hit) {
        if !hit.damage.is_finite() || hit.damage <= 0. {
            return;
        }
        if let Some(d) = &mut self.demon {
            if d.health <= 0. || matches!(d.phase, Phase::Appear | Phase::Vanish) {
                return;
            }
            // Sentient::Damage emits the normal demon's shield impact but still
            // applies health damage; its powerup is not blanket invulnerability.
            if d.kind == 1 {
                d.shield = 0.35;
            }
            d.recoil.hit(hit.knockback, [150., 200., 400.][d.kind]);
            d.health = (d.health - hit.damage).max(0.);
            if d.health == 0. {
                d.frozen = hit.kind.means() == combat::DamageKind::Ice;
                d.set(Phase::Dead);
            } else if hit.damage >= [35., 40., 75.][d.kind] {
                d.set(Phase::Pain);
            }
        }
    }
    pub fn dismiss(&mut self) {
        if let Some(d) = &mut self.demon {
            if !matches!(d.phase, Phase::Dead | Phase::Vanish) {
                d.set(Phase::Vanish);
            }
        }
    }
    pub fn target(&self) -> Option<Target> {
        self.demon
            .as_ref()
            .filter(|d| {
                d.health > 0. && !matches!(d.phase, Phase::Appear | Phase::Dead | Phase::Vanish)
            })
            .map(Demon::target)
    }
    pub fn ally_target(&self) -> Option<Target> {
        self.target()
            .filter(|_| self.demon.as_ref().is_some_and(|d| !d.hostile))
    }
    pub fn advance(&mut self, dt: f32, ctx: &Context<'_>, eye: Vec3, data: &Data) -> Feedback {
        self.advance_timed(dt, true, ctx, eye, data)
    }
    pub fn advance_timed(
        &mut self,
        dt: f32,
        world_active: bool,
        ctx: &Context<'_>,
        eye: Vec3,
        data: &Data,
    ) -> Feedback {
        self.advance_clocks(dt, if world_active { dt } else { 0. }, ctx, eye, data)
    }
    pub fn advance_clocks(
        &mut self,
        dt: f32,
        world_dt: f32,
        ctx: &Context<'_>,
        eye: Vec3,
        data: &Data,
    ) -> Feedback {
        let mut out = Feedback::default();
        if dt <= 0. || !dt.is_finite() {
            return out;
        }
        self.accumulator += dt.min(0.1) as f64;
        self.world_accumulator += world_dt.clamp(0., dt.min(0.1)) as f64;
        while self.accumulator + 1e-9 >= 1. / 120. || self.world_accumulator + 1e-9 >= 1. / 120. {
            let real = self.accumulator + 1e-9 >= 1. / 120.;
            let world = self.world_accumulator + 1e-9 >= 1. / 120.;
            if real {
                self.accumulator -= 1. / 120.;
            }
            if world {
                self.world_accumulator -= 1. / 120.;
            }
            self.step(real, world, ctx, eye, data, &mut out);
        }
        out
    }
    fn step(
        &mut self,
        real_active: bool,
        world_active: bool,
        ctx: &Context<'_>,
        eye: Vec3,
        data: &Data,
        out: &mut Feedback,
    ) {
        if real_active {
            self.cooldown = (self.cooldown - STEP).max(0.);
            // fx_thrownweapon: the dice return half a second before the cycle ends and the
            // reappearance burst plays on the hand, with weapon_reappear.wav.
            if self.regen < 99. && self.cooldown <= 0.5 && self.dice.is_empty() && self.demon.is_none() && self.rift.is_none()
            {
                if self.regen < 0. {
                    self.regen = 0.;
                    out.sounds.push("sound/weapon/shared/weapon_reappear.wav");
                }
                self.regen = (self.regen + STEP).min(99.);
            }
        }
        if world_active {
            self.quake.step(&mut self.seed);
            self.beams.retain_mut(|b| {
                b.life -= STEP;
                b.life > 0.
            });
        }
        let enemies = ctx
            .targets
            .iter()
            .copied()
            .filter(eligible)
            .collect::<Vec<_>>();
        let alice = Target {
            id: ALICE,
            center: eye - Vec3::Z * 22.,
            half: vec3(15., 15., 28.),
        };
        if world_active {
            self.bolts.retain_mut(|b| {
                b.age += STEP;
                let end = b.position + b.velocity * STEP;
                let targets = if b.hostile {
                    std::slice::from_ref(&alice)
                } else {
                    &enemies
                };
                let contact = combat::contact(
                    &Context {
                        world: ctx.world,
                        targets,
                    },
                    b.position,
                    end,
                    4.,
                );
                let wall = ctx.world.sweep(b.position, end, Vec3::splat(4.));
                let after = b
                    .position
                    .lerp(end, contact.map(|(_, f)| f).unwrap_or(wall.fraction));
                b.position = after;
                if let Some((id, _)) = contact {
                    out.hits.push(Hit {
                        knockback: Vec3::ZERO,
                        kind: if b.ice {
                            combat::DamageKind::DemonIce
                        } else {
                            combat::DamageKind::DemonFire
                        },
                        id,
                        damage: if b.ice { 15. } else { 25. },
                    });
                }
                contact.is_none() && !wall.start_solid && wall.fraction >= 1. && b.age < 2.
            });
        }
        if real_active {
            self.smoke.retain_mut(|s| {
                s.age += STEP;
                s.age < s.left
            });
        }
        if real_active && !self.dice.is_empty() {
            self.time += STEP;
            self.frame += STEP;
            let step = self.frame >= FRAME;
            if step {
                self.frame -= FRAME;
            }
            for die in &mut self.dice {
                die.age += STEP;
                if die.resting {
                    continue;
                }
                if !step {
                    die.blend = self.frame / FRAME;
                    continue;
                }
                die.prev = Some(die.position);
                die.blend = self.frame / FRAME;
                // FUN_10075b10: gravity (sv_gravity 800 times the entity's 1.0) is applied
                // before the move, then the move is traced with the 8 unit box.
                die.velocity.z -= 800. * FRAME;
                let end = die.position + die.velocity * FRAME;
                let hit = ctx.world.sweep(die.position, end, Vec3::splat(8.));
                die.position = die.position.lerp(end, hit.fraction);
                if hit.start_solid {
                    die.velocity = Vec3::ZERO;
                    die.resting = true;
                } else if hit.fraction < 1. {
                    if die.velocity.length() > 40. {
                        out.sounds.push(SOUNDS[3]);
                    }
                    // movetype 10 clips with an overbounce of 1.5 (FUN_10075810): the normal
                    // component reverses at half strength and tangential speed is kept; values
                    // inside (-0.1, 0.1) snap to zero.
                    let mut v = die.velocity - hit.normal * die.velocity.dot(hit.normal) * 1.5;
                    for c in [&mut v.x, &mut v.y, &mut v.z] {
                        if *c > -0.1 && *c < 0.1 {
                            *c = 0.;
                        }
                    }
                    die.velocity = v;
                    // A floor steeper than 0.7 that leaves the die rising slower than 60 stops it.
                    if hit.normal.z > 0.7 && v.z < 60. {
                        die.velocity = Vec3::ZERO;
                        die.resting = true;
                    }
                }
            }
            let landed = if self.land > 0. {
                self.time >= self.land
            } else {
                self.time >= 2. && self.dice.iter().all(|d| d.resting)
            };
            if landed || self.time >= 8. {
                let kind = if self.forced_king {
                    2
                } else {
                    tier(&self.dice.iter().map(|d| d.pip).collect::<Vec<_>>())
                };
                let at = self.dice[0].position;
                let ray = ctx
                    .world
                    .sweep(at + Vec3::Z * 64., at - Vec3::Z * 64., Vec3::ZERO);
                let spot = (at + Vec3::Z * 64.).lerp(at - Vec3::Z * 64., ray.fraction);
                self.rift = spawn(ctx.world, at, kind).map(|feet| Rift {
                    feet: spot,
                    kind,
                    age: 0.,
                    spawn: Some(feet),
                });
                if self.rift.is_none() {
                    out.refund += combat::will_cost(6, false);
                }
                // Measured in the running game: the thrown dice are removed exactly 3.0 s after the rift opens.
                let left = 3.;
                // The opener die gets the `hide` animation (no emitter); the others play `smoke`.
                // If no rift opens the first die smokes too.
                let skip = usize::from(self.rift.is_some());
                self.smoke.extend(
                    self.dice
                        .iter()
                        .skip(skip)
                        .map(|d| Smoke { position: d.position, age: 0., left }),
                );
                self.dice.clear();
                self.land = 0.;
                self.time = 0.;
                // The `idle` clip plays dice_rift_open at the rift (volume 0.4, radius 512).
                match &self.rift {
                    Some(r) => out.spatial_sounds.push((OPEN, r.feet)),
                    None => out.sounds.push(CLOSE),
                }
            }
        }
        if !world_active {
            return;
        }
        if let Some(r) = &mut self.rift {
            r.age += STEP;
            if r.age >= EMERGE {
                let (age, kind) = (r.age, r.kind);
                let feet = r.spawn.unwrap_or(r.feet);
                // An earlier rift can still be open if the last summon died quickly.
                self.glows.push(Rift { spawn: None, ..r.clone() });
                self.rift = None;
                // FUN_100605b0: direction = normalize(normalize(player - rift).xy + (cos a, sin a))
                // with a = rand/32767 * 1.5 - 0.75 rad in world axes; FUN_10061030 launches the actor at
                // (direction x 100, 50) with its ground entity cleared. Walking summons only.
                self.seed = self.seed.wrapping_mul(214013).wrapping_add(2531011);
                let angle = ((self.seed >> 16) & 0x7fff) as f32 / 32767. * 1.5 - 0.75;
                let toward = (alice.center - feet).truncate().normalize_or_zero();
                let launch = (toward + Vec2::new(angle.cos(), angle.sin())).normalize_or_zero();
                let hop = if kind == 0 {
                    Vec3::ZERO
                } else {
                    (launch * 100.).extend(50.)
                };
                // The spawn point was validated when the rift opened.
                self.demon = Some(feet).map(|feet| {
                    let center = feet + Vec3::Z * 40.;
                    // FUN_1005f730 picks the nearest visible valid actor out to a squared distance of
                    // 5.0e8; with none the summon is told `enemy` and its enemy is Alice.
                    let found = enemies
                        .iter()
                        .filter(|t| {
                            t.center.distance_squared(center) < 5.0e8
                                && visible(ctx.world, center, t.center)
                        })
                        .min_by(|a, b| {
                            a.center
                                .distance_squared(center)
                                .total_cmp(&b.center.distance_squared(center))
                        });
                    let hostile = found.is_none();
                    let first = found.map(|t| t.id).or(Some(alice.id));
                    Demon {
                        kind,
                        feet,
                        yaw: 0.,
                        health: HEALTH[kind],
                        phase: Phase::Appear,
                        time: 0.,
                        life: age,
                        idle: 0.,
                        cooldown: 0.,
                        target: first,
                        hostile,
                        fired: 0,
                        frozen: false,
                        recoil: Default::default(),
                        shield: 0.,
                        unseen: 0.,
                        hop,
                        think: 0.,
                    }
                });
            }
        }
        for g in &mut self.glows {
            let before = g.age;
            g.age += STEP;
            // FUN_100605b0 posts `dice_vortex_close` (the rift close sound, an alias of fx_rift.tik)
            // to the rift 5.0 s after it opens, so it is heard at the rift.
            if before < 5. && g.age >= 5. {
                out.spatial_sounds.push((CLOSE, g.feet));
            }
        }
        self.glows.retain(|g| g.age < 10.);
        if let Some(d) = &mut self.demon {
            d.life = (d.life + STEP).min(1e9);
            d.shield = (d.shield - STEP).max(0.);
            d.feet += d.recoil.step(STEP, ctx.world, d.target());
            if d.hop != Vec3::ZERO {
                d.hop.z -= crate::movement::GRAVITY * STEP;
                let half = d.target().half;
                let from = d.feet + Vec3::Z * half.z;
                let delta = d.hop * STEP;
                let trace = ctx.world.sweep(from, from + delta, half);
                if trace.start_solid {
                    d.hop = Vec3::ZERO;
                } else {
                    d.feet += delta * trace.fraction;
                    if trace.fraction < 1. {
                        if trace.normal.z > 0.7 {
                            d.hop = Vec3::ZERO;
                        } else {
                            d.hop -= trace.normal * d.hop.dot(trace.normal).min(0.);
                        }
                    }
                }
            }
            d.time += STEP;
            d.cooldown = (d.cooldown - STEP).max(0.);
            let timing = data.timing(d);
            if let Some(model) = data.events.get(d.kind) {
                for event in model.between(
                    d.clip().0,
                    crate::animation_events::Span {
                        start: d.time - STEP,
                        end: d.time,
                        duration: timing.duration,
                        frame_time: timing.frame,
                        looping: d.clip().1,
                        entered: d.time <= STEP,
                    },
                ) {
                    if let crate::animation_events::Command::Sound { path, .. } = event {
                        if let Some(&path) = SOUNDS.iter().find(|&&p| p == path) {
                            out.spatial_sounds.push((path, d.center()));
                        }
                    }
                    if let crate::animation_events::Command::Earthquake { magnitude, duration, radius, decay } = event {
                        self.quake.start(*magnitude, *duration, *radius, *decay, d.feet.distance(eye));
                    }
                }
            }
            if matches!(d.phase, Phase::Dead | Phase::Vanish) {
                if d.time >= timing.duration {
                    self.demon = None;
                }
                return;
            }
            if d.phase == Phase::Appear {
                if d.time >= timing.duration {
                    d.set(Phase::Idle);
                }
                return;
            }
            if d.phase == Phase::Pain {
                if d.time >= timing.duration {
                    d.set(Phase::Idle);
                }
                return;
            }
            let targets = if d.hostile && self.notarget {
                &[][..]
            } else if d.hostile {
                std::slice::from_ref(&alice)
            } else {
                &enemies
            };
            let center = d.target().center;
            let attacking = !matches!(d.phase, Phase::Idle | Phase::Move);
            // Actor think: a remembered enemy is forgotten once it has gone unseen (vision distance
            // 1200, 360 degree fov, line of sight) for the 30 s enemy memory.
            let held = targets.iter().find(|t| Some(t.id) == d.target);
            if let Some(t) = held {
                if t.center.distance(center) < 1200. && visible(ctx.world, center, t.center) {
                    d.unseen = 0.;
                } else {
                    d.unseen += STEP;
                }
            }
            let held = held.filter(|_| d.unseen <= 30.);
            let target = held.or_else(|| {
                targets
                    .iter()
                    .filter(|t| {
                        t.center.distance(center) < 1200. && visible(ctx.world, center, t.center)
                    })
                    .min_by(|a, b| {
                        a.center
                            .distance_squared(center)
                            .total_cmp(&b.center.distance_squared(center))
                    })
            });
            if held.is_none() {
                d.unseen = 0.;
            }
            if let Some(t) = target {
                d.idle = 0.;
                d.target = Some(t.id);
                let delta = t.center - center;
                let gap = (delta.abs() - d.target().half - t.half)
                    .max(Vec3::ZERO)
                    .length();
                let sees = visible(ctx.world, center, t.center);
                // Native RANGE condition (FUN_10006f90): strict 3D distance between the two
                // entity origins (feet), not the gap between hulls.
                let range = (t.center - Vec3::Z * t.half.z - d.feet).length();
                let angle = delta.y.atan2(delta.x);
                let turn = (angle - d.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                let turn_step = [15_f32, 50., 7.][d.kind].to_radians() * STEP / 0.05;
                d.yaw += turn.clamp(-turn_step, turn_step);
                if d.phase == Phase::ChargeStart {
                    if !sees {
                        d.set(Phase::Move);
                    } else if d.time >= timing.duration {
                        d.set(Phase::Charge);
                    }
                } else if d.phase == Phase::Charge {
                    if gap < 8. {
                        d.set(Phase::ChargeHit);
                    } else if !sees || !move_demon(d, ctx.world, t.center, data.speed(d).max(250.))
                    {
                        d.set(Phase::Move);
                    }
                } else if attacking {
                    let frames: &[u8] = match (d.kind, d.phase) {
                        (0, Phase::Melee) => &[8],
                        (0, Phase::Ranged) => &[9, 10, 11, 12, 13, 14, 15],
                        (1, Phase::Melee) => &[6, 7, 8, 9],
                        (1, Phase::Claw) => &[5, 6, 7, 8, 9],
                        (1, Phase::Ranged) => &[20],
                        (2, Phase::Melee) => &[12],
                        (2, Phase::Follow) => &[3],
                        (2, Phase::ChargeHit) => &[1],
                        (2, Phase::Ice) => &[11, 12, 15, 18, 21],
                        (2, Phase::Ranged) => &[10, 16, 18, 20],
                        _ => &[],
                    };
                    while (d.fired as usize) < frames.len()
                        && d.time >= frames[d.fired as usize] as f32 * timing.frame
                    {
                        d.fired += 1;
                        if !sees {
                            continue;
                        }
                        if d.kind == 1 && d.phase == Phase::Ranged || d.phase == Phase::Ice {
                            let ice = d.phase == Phase::Ice;
                            let muzzle =
                                data.muzzle(d, if ice { "tag_breath" } else { "tag_righhand" });
                            // Start at the swept tag; a wall between the body and tag cannot be bypassed.
                            let trace = ctx.world.sweep(center, muzzle, Vec3::splat(4.));
                            if !trace.start_solid && trace.fraction >= 1. {
                                self.next_id = self.next_id.wrapping_add(1).max(1);
                                self.bolts.push(Bolt {
                                    id: self.next_id,
                                    position: muzzle,
                                    velocity: (t.center - muzzle).normalize_or_zero()
                                        * if ice { 800. } else { 700. },
                                    age: 0.,
                                    hostile: d.hostile,
                                    ice,
                                });
                            }
                        } else if d.phase == Phase::Ranged {
                            let tag = data.tag(
                                d,
                                if d.fired % 2 == 1 {
                                    "tag_lefthand"
                                } else {
                                    "tag_righthand"
                                },
                            );
                            let muzzle = tag.translation;
                            let delta = t.center - muzzle;
                            let end = if d.kind == 2 {
                                t.center
                            } else {
                                // FireBeam mode 0 uses animated hand heading, target elevation,
                                // and difficulty-dependent scatter; mode 1 tracks the enemy.
                                let forward = tag.rotation * Vec3::X;
                                let mut direction = (forward * delta.length())
                                    .with_z(delta.z)
                                    .normalize_or_zero();
                                let right = direction.cross(Vec3::Z).normalize_or_zero();
                                let up = right.cross(direction).normalize_or_zero();
                                let spread = if self.difficulty as usize >= 2 {
                                    0.01
                                } else {
                                    0.05
                                };
                                for axis in [right, up] {
                                    self.seed =
                                        self.seed.wrapping_mul(214013).wrapping_add(2531011);
                                    direction += axis
                                        * ((((self.seed >> 16) & 0x7fff) as f32 / 32767.) * 2.
                                            - 1.)
                                        * spread;
                                }
                                muzzle + direction.normalize_or_zero() * 500.
                            };
                            let contact = combat::contact(
                                &Context {
                                    world: ctx.world,
                                    targets,
                                },
                                muzzle,
                                end,
                                0.,
                            );
                            let wall = ctx.world.sweep(muzzle, end, Vec3::ZERO);
                            if let Some((id, _)) = contact {
                                out.hits.push(Hit {
                                    id,
                                    damage: 2.,
                                    kind: combat::DamageKind::DemonElectric,
                                    knockback: Vec3::ZERO,
                                });
                            }
                            self.beams.push(Beam {
                                a: muzzle,
                                b: muzzle.lerp(end, contact.map_or(wall.fraction, |(_, f)| f)),
                                life: 0.1,
                                kind: d.kind,
                            });
                        } else if melee_reaches(d, ctx.world, data, t) {
                            let (damage, kick) = match (d.kind, d.phase) {
                                (0, _) => (10., 20.),
                                (1, _) => (5., 30.),
                                (_, Phase::Follow) => (20., 100.),
                                (_, Phase::ChargeHit) => (35., 150.),
                                _ => (20., 2.),
                            };
                            out.hits.push(Hit {
                                id: t.id,
                                damage,
                                kind: if d.kind == 0 {
                                    combat::DamageKind::DemonElectric
                                } else {
                                    combat::DamageKind::DemonMelee
                                },
                                knockback: delta.normalize_or_zero() * kick,
                            });
                        }
                    }
                    if d.time >= timing.duration {
                        // c_demonking.st: MELEE -> MELEE_CONTINUE needs CAN_SEE_ENEMY and RANGE 135,
                        // else MELEE_ABORT; CHARGE_ATTACK_END -> MELEE needs sight and RANGE 120;
                        // RANGE_ATTACK -> MELEE needs only RANGE 120. RANGE is origin distance.
                        let next = if d.kind == 2 && d.phase == Phase::Melee {
                            if sees && range < 135. {
                                Phase::Follow
                            } else {
                                Phase::Recover
                            }
                        } else if d.kind == 2 && d.phase == Phase::ChargeHit && sees && range < 120. {
                            Phase::Melee
                        } else if d.kind == 2 && matches!(d.phase, Phase::Ice | Phase::Ranged) && range < 120. {
                            Phase::Melee
                        } else {
                            Phase::Move
                        };
                        d.set(next);
                    }
                } else if let Some(phase) = {
                    // Actor think runs at sv_fps = 20; the .st conditions are evaluated once per
                    // think. ANIM_DONE (actor flag 6, set by the animation-done event) needs the
                    // chase clip to have completed a cycle since the state was entered.
                    d.think += STEP;
                    let thinking = d.think + 1e-6 >= 0.05;
                    if thinking {
                        d.think -= 0.05;
                    }
                    let anim_done = d.phase == Phase::Move && d.time >= timing.duration;
                    let mut roll = |p: f32| {
                        self.seed = self.seed.wrapping_mul(214013).wrapping_add(2531011);
                        (((self.seed >> 16) & 0x7fff) as f32 / 32768.) < p
                    };
                    if !thinking || !sees {
                        None
                    } else {
                        match d.kind {
                            // c_demonlesser.st CHASE / ATTACK
                            0 => {
                                if (anim_done && range < 115.) || (range < 600. && roll(0.2)) {
                                    Some(if range < 120. { Phase::Melee } else { Phase::Ranged })
                                } else {
                                    None
                                }
                            }
                            // c_demon_normal.st CHASE: CLAW (0.5), TAIL, RANGED, all ANIM_DONE
                            1 => {
                                if !anim_done {
                                    None
                                } else if range < 125. {
                                    Some(if roll(0.5) { Phase::Claw } else { Phase::Melee })
                                } else if range < 600. {
                                    Some(Phase::Ranged)
                                } else {
                                    None
                                }
                            }
                            // c_demonking.st CHASE / ATTACK
                            _ => {
                                if range < 120. {
                                    Some(Phase::Melee)
                                } else if anim_done && roll(0.6) {
                                    Some(if range >= 450. && roll(0.8) {
                                        Phase::ChargeStart
                                    } else if roll(0.666) {
                                        if roll(0.5) { Phase::Ice } else { Phase::Ranged }
                                    } else {
                                        Phase::ChargeStart
                                    })
                                } else {
                                    None
                                }
                            }
                        }
                    }
                } {
                    d.set(phase);
                    if data.events.is_empty() {
                        out.spatial_sounds.push((attack_sound(d), d.center()));
                    }
                } else {
                    if d.phase != Phase::Move {
                        d.set(Phase::Move);
                    }
                    move_demon(d, ctx.world, t.center, data.speed(d));
                }
            } else {
                d.target = None;
                d.idle += STEP;
                if d.phase != Phase::Idle {
                    d.set(Phase::Idle);
                }
                if d.idle >= 2. && d.time >= timing.duration {
                    d.set(Phase::Vanish);
                }
            }
        }
        if self.beams.len() > 128 {
            self.beams.drain(..self.beams.len() - 128);
        }
    }
}
/// Native `melee` event (fgamex86 FUN_10015440 -> FUN_100fe6e0, "MeleeAttack"). The event's vector
/// argument is (half width, reach, box height). The segment starts at the named tag or the actor
/// origin and runs `reach` along the tag axis or the facing, raised 50 units when untagged. The
/// tiki's autoaim flag (every demon melee sets it) aims it at the enemy's origin with the same
/// length. A world trace shortens it, then a box of +/-half width and -height..+height is swept
/// along it and every body it touches is hit. Which struct holds the start origin (feet or
/// centre) is not confirmed; the feet are used.
fn melee_reaches(d: &Demon, world: &World, data: &Data, t: &Target) -> bool {
    let (tag, width, reach, height) = match (d.kind, d.phase) {
        (1, Phase::Melee) => ("tag_leftarm05", 32., 32., 32.),
        (1, _) => ("", 32., 32., 32.),
        (0, _) => ("", 32., 32., 32.),
        _ => ("", 32., 125., 128.),
    };
    let (start, axis, lift) = if tag.is_empty() {
        (d.feet, Quat::from_rotation_z(d.yaw) * Vec3::X, 50.)
    } else {
        let pose = data.tag(d, tag);
        (pose.translation, pose.rotation * Vec3::X, 0.)
    };
    let length = (axis * reach + Vec3::Z * lift).length();
    // Aim within the victim's hull. Targeting the bottom of a tall hull can
    // drive the entire swing into the floor before it reaches the victim.
    let aim = (t.center - start).normalize_or_zero();
    let end = start + aim * length;
    let hit = world.sweep(start, end, Vec3::ZERO);
    let sight = world.sweep(start, t.center, Vec3::ZERO);
    if sight.start_solid || sight.fraction < 1. {
        return false;
    }
    let end = start.lerp(end, hit.fraction.clamp(0., 1.));
    let half = t.half + vec3(width, width, height);
    combat::segment_box(start, end, t.center, half).is_some()
}
fn spawn(world: &World, at: Vec3, _kind: usize) -> Option<Vec3> {
    let half = vec3(32., 32., 40.);
    for offset in [
        Vec3::ZERO,
        Vec3::X * 72.,
        -Vec3::X * 72.,
        Vec3::Y * 72.,
        -Vec3::Y * 72.,
    ] {
        let start = at + offset + Vec3::Z * (half.z + 16.);
        if !visible(world, at, start) {
            continue;
        }
        let floor = world.sweep(start, start - Vec3::Z * 192., half);
        if !floor.start_solid && floor.fraction < 1. && floor.normal.z > 0.7 {
            let feet = start - Vec3::Z * (192. * floor.fraction + half.z);
            if !world
                .sweep(feet + Vec3::Z * half.z, feet + Vec3::Z * half.z, half)
                .start_solid
            {
                return Some(feet);
            }
        }
    }
    None
}
fn move_demon(d: &mut Demon, world: &World, target: Vec3, speed: f32) -> bool {
    let half = d.target().half;
    let center = d.feet + Vec3::Z * half.z;
    let delta = if d.kind == 0 {
        target - center
    } else {
        (target - center).with_z(0.)
    };
    let before = d.feet;
    let desired = delta.normalize_or_zero();
    // Probe ahead to steer around a local obstruction before the hull is wedged.
    // A charging king commits to its line instead of swerving through obstacles.
    let angles: &[f32] = if d.phase == Phase::Charge {
        &[0.]
    } else {
        &[0., 30., -30., 60., -60., 90., -90.]
    };
    for angle in angles {
        let direction = Quat::from_rotation_z(angle.to_radians()) * desired;
        let lookahead = speed.mul_add(STEP, 24.);
        let next = if d.kind == 0 {
            let end = center + direction * lookahead;
            let trace = world.sweep(center, end, half);
            if trace.start_solid {
                continue;
            }
            // A hovering demon aims down toward shorter enemies. Slide along
            // the floor instead of rejecting every steering angle at once.
            let travel = if trace.fraction >= 1. {
                direction
            } else if trace.normal.z >= 0.65 && direction.dot(trace.normal) < 0. {
                let tangent = (direction - trace.normal * direction.dot(trace.normal)).normalize_or_zero();
                let clear = world.sweep(center, center + tangent * lookahead, half);
                if clear.start_solid || clear.fraction < 1. {
                    continue;
                }
                tangent
            } else {
                continue;
            };
            before + travel * speed * STEP
        } else {
            let probe = combat::walk_body(world, before, direction * lookahead, half);
            if probe.distance_squared(before) < 1. {
                continue;
            }
            combat::walk_body(world, before, direction * speed * STEP, half)
        };
        if next.distance_squared(before) > 0.000001 {
            d.feet = next;
            break;
        }
    }
    d.feet.distance_squared(before) > 0.000001
}

fn attack_sound(d: &Demon) -> &'static str {
    match (d.kind, d.phase) {
        (1, Phase::Claw) => "sound/character/demon/normal/dmnnrm_attk2.wav",
        (2, Phase::Ice) => "sound/character/demon/king/king_breath1.wav",
        (2, Phase::ChargeStart) => "sound/character/demon/king/king_runattack_start.wav",
        _ => SOUNDS[4 + d.kind * 2 + usize::from(d.phase == Phase::Ranged)],
    }
}

pub struct Art {
    puppets: Vec<crate::npc::Puppet>,
    shield: crate::weapons::Prop,
    ice: crate::weapons::Prop,
    rift_open: crate::weapons::Prop,
    rift_full: crate::weapons::Prop,
    flicker: Option<crate::particles::light_style::Style>,
    trails: Vec<crate::particles::Attached>,
    emitters: std::collections::BTreeMap<u32, crate::particles::Attached>,
    poof: Vec<crate::particles::Attached>,
    spawn: crate::particles::Attached,
    /// w_throwndice `smoke` originemitter (firesmoke.spr, 7/s, 2.5 s life, scale 0.5 growing 0.4/s).
    smoke: crate::particles::Attached,
    smoke_forks: Vec<crate::particles::Attached>,
    pub atmosphere: std::cell::RefCell<crate::environment::Atmosphere>,
}
impl Art {
    pub fn load(
        assets: &mut Assets,
        specs: &std::collections::BTreeMap<String, crate::texture::MaterialSpec>,
    ) -> Result<Self> {
        let mut puppets = Vec::new();
        for model in MODELS {
            let def = Definition::load(assets, &format!("models/{model}.tik"))?;
            let clips = def
                .animations
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>();
            puppets.push(crate::npc::Puppet::load(assets, model, &clips, specs)?);
        }
        let mut trails = Vec::new();
        for name in ["prj_fireball", "fx_demonking_icebreath"] {
            trails.push(
                crate::particles::Attached::load(assets, name, specs)?
                    .ok_or_else(|| anyhow::anyhow!("Missing demon particles: {name}"))?,
            );
        }
        let mut poof = Vec::new();
        for name in MODELS {
            poof.push(
                crate::particles::Attached::load_bursts(assets, name, 0.05, specs)?
                    .ok_or_else(|| anyhow::anyhow!("Missing demon poof: {name}"))?,
            );
        }
        Ok(Self {
            puppets,
            shield: crate::weapons::Prop::load_animation(
                assets,
                "fx_shield_demon_normal",
                "idle",
                specs,
            )?,
            ice: crate::weapons::Prop::load_animation(
                assets,
                "fx_demonking_icebreath",
                "idle",
                specs,
            )?,
            rift_open: crate::weapons::Prop::load_animation(assets, "fx_rift", "idle", specs)?,
            rift_full: crate::weapons::Prop::load_animation(assets, "fx_rift", "fullsize", specs)?,
            flicker: crate::particles::light_style::Style::load(
                assets,
                "gfx/light/demonportal_lighting.tga",
            )?,
            trails,
            emitters: Default::default(),
            poof,
            spawn: crate::particles::Attached::load(assets, "fx_demonspawn", specs)?
                .ok_or_else(|| anyhow::anyhow!("Missing demon spawn effect"))?,
            smoke: crate::particles::Attached::load(assets, "w_throwndice", specs)?
                .ok_or_else(|| anyhow::anyhow!("Missing thrown dice smoke"))?,
            smoke_forks: vec![],
            atmosphere: Default::default(),
        })
    }
    pub fn draw(&mut self, state: &State, fullbright: bool) {
        if let Some(d) = &state.demon {
            let growth = match d.phase {
                Phase::Appear => (d.time / 0.7).clamp(0.01, 1.),
                Phase::Vanish => (1. - d.time / 0.5 * 0.9).max(0.1),
                _ => 1.,
            };
            let (clip, looping) = d.clip();
            self.puppets[d.kind].draw(
                clip,
                d.time,
                looping,
                Transform {
                    translation: d.feet,
                    rotation: Quat::from_rotation_z(d.yaw),
                },
                growth,
                fullbright,
            );
        }
    }
    pub fn effects(&mut self, state: &State, camera: Vec3) {
        let atmosphere = self.atmosphere.borrow();
        if let Some(r) = &state.rift {
            let pose = Transform {
                translation: r.feet,
                rotation: Quat::IDENTITY,
            };
            let (prop, looping) = if r.age < 1. {
                (&mut self.rift_open, false)
            } else {
                (&mut self.rift_full, true)
            };
            for mesh in prop.meshes_at(pose, [1.25, 1.5, 2.][r.kind] * rift_shrink(r.age), true, r.age, looping) {
                crate::render_fx::effect(mesh, crate::materials::Blend::Add);
            }
        }
        // fgame FUN_100605b0: fx_rift plays `idle` (opening) then `fullsize` (posted 1.0 s later) at
        // the point where the dice landed. The entity is fixed there and removed 10.0 s after opening.
        for g in &state.glows {
            let (prop, looping) = if g.age < 1. {
                (&mut self.rift_open, false)
            } else {
                (&mut self.rift_full, true)
            };
            // The rift is scaled by its own pip-total factor (_DAT_101664d4, _DAT_1015ce58, _DAT_1015be20).
            let pose = Transform {
                translation: g.feet,
                rotation: Quat::IDENTITY,
            };
            for mesh in prop.meshes_at(pose, [1.25, 1.5, 2.][g.kind] * rift_shrink(g.age), true, g.age, looping) {
                crate::render_fx::effect(mesh, crate::materials::Blend::Add);
            }
        }
        if let Some(d) = &state.demon {
            let pose = Transform {
                translation: d.center(),
                rotation: Quat::from_rotation_z(d.yaw),
            };
            if d.shield > 0. {
                for mesh in self
                    .shield
                    .meshes_at(pose, FX_SIZE[d.kind], true, 0.35 - d.shield, false)
                {
                    for v in &mut mesh.vertices {
                        v.color[3] = (255. * (d.shield / 0.35)) as u8;
                    }
                    crate::render_fx::effect(mesh, crate::materials::Blend::AlphaAdd);
                }
            }
            // The tiki's own client emitters (lightning flares, flame jets/ball, ice breath) follow
            // their animation events and tags.
            let growth = match d.phase {
                Phase::Appear => (d.time / 0.7).clamp(0.01, 1.),
                Phase::Vanish => (1. - d.time / 0.5 * 0.9).max(0.1),
                _ => 1.,
            };
            if !matches!(d.phase, Phase::Dead) {
                let (clip, looping) = d.clip();
                self.puppets[d.kind].draw_effects(
                    clip,
                    d.time,
                    looping,
                    Transform {
                        translation: d.feet,
                        rotation: Quat::from_rotation_z(d.yaw),
                    },
                    growth,
                    camera,
                    &atmosphere,
                );
            }
            if d.phase == Phase::Vanish {
                self.poof[d.kind].draw(
                    d.time,
                    FX_SIZE[d.kind],
                    |_, _| Transform {
                        translation: d.feet,
                        ..pose
                    },
                    |_, _, _| true,
                    camera,
                    &atmosphere,
                );
            } else if d.phase == Phase::Appear {
                self.spawn.draw(
                    d.time,
                    FX_SIZE[d.kind],
                    |_, _| Transform {
                        translation: d.feet,
                        ..pose
                    },
                    |_, _, on| on,
                    camera,
                    &atmosphere,
                );
            }
        }
        while self.smoke_forks.len() < state.smoke.len() {
            self.smoke_forks.push(self.smoke.fork());
        }
        for (fork, s) in self.smoke_forks.iter_mut().zip(&state.smoke) {
            fork.draw(
                s.age,
                1.,
                |_, _| Transform {
                    translation: s.position,
                    rotation: Quat::IDENTITY,
                },
                |_, _, _| true,
                camera,
                &atmosphere,
            );
        }
        self.emitters
            .retain(|id, _| state.bolts.iter().any(|p| p.id == *id));
        for p in &state.bolts {
            let pose = Transform {
                translation: p.position,
                rotation: Quat::from_rotation_arc(Vec3::X, p.velocity.normalize_or_zero()),
            };
            if p.ice {
                for mesh in self.ice.meshes_at(pose, 1., true, p.age, true) {
                    crate::render_fx::effect(mesh, crate::materials::Blend::AlphaAdd);
                }
            }
            self.emitters
                .entry(p.id)
                .or_insert_with(|| self.trails[usize::from(p.ice)].fork())
                .draw(
                    p.age,
                    1.,
                    |t, _| Transform {
                        translation: p.position + p.velocity * (t - p.age),
                        ..pose
                    },
                    |_, _, on| on,
                    camera,
                    &atmosphere,
                );
        }
    }
}

impl Art {
    /// fx_demondice_lensflare: a 400-unit dynamic light on the rift, coloured by the
    /// `demonportal_lighting` style image at 20 Hz.
    pub fn lights(&self, state: &State) -> Vec<crate::lighting::Light> {
        let waiting = state.rift.iter().filter(|r| r.age < 4.9).map(|r| crate::lighting::Light {
            position: r.feet + Vec3::Z * 48.,
            color: self.flicker.as_ref().map_or(Vec3::ONE, |s| s.sample(r.age))
                * (r.age / 0.7).min(1.),
            radius: 400.,
            only_models: false,
            additive: false,
            flare: false,
        });
        // The lens flares on the rift are removed 4.9 s after it opens (event 0x101b8248).
        let demon = state
            .demon
            .iter()
            .filter(|d| d.phase != Phase::Dead)
            .flat_map(|d| self.puppets[d.kind].effect_lights());
        state
            .glows
            .iter()
            .filter(|r| r.age < 4.9)
            .map(|r| crate::lighting::Light {
                position: r.feet + Vec3::Z * 48.,
                color: self.flicker.as_ref().map_or(Vec3::ONE, |s| s.sample(r.age))
                    * (r.age / 0.7).min(1.),
                radius: 400.,
                only_models: false,
                additive: false,
                flare: false,
            })
            .chain(waiting)
            .chain(demon)
            .collect()
    }
}

pub fn check(assets: &mut Assets) -> Result<()> {
    let data = Data::load(assets)?;
    for (kind, phase, frames, damage) in [
        (0, Phase::Melee, 8., 10.),
        (0, Phase::Ranged, 15., 14.),
        (1, Phase::Melee, 9., 20.),
        (1, Phase::Claw, 9., 25.),
        (1, Phase::Ranged, 20., 25.),
        (2, Phase::Melee, 12., 20.),
        (2, Phase::Follow, 3., 20.),
        (2, Phase::ChargeHit, 1., 35.),
        (2, Phase::Ice, 21., 75.),
        (2, Phase::Ranged, 20., 8.),
    ] {
        let world = World::fixture(&[(vec3(-4000., -4000., -30.), vec3(4000., 4000., 0.))]);
        let mut state = State {
            demon: Some(Demon {
                kind,
                feet: Vec3::Z * 0.1,
                yaw: 0.,
                health: HEALTH[kind],
                phase,
                time: 0.,
                life: 0.,
                idle: 0.,
                cooldown: 0.,
                target: Some(42),
                hostile: false,
                fired: 0,
                frozen: false,
                recoil: Default::default(),
                shield: 0.,
                unseen: 0.,
                hop: Vec3::ZERO,
                think: 0.,
            }),
            ..Default::default()
        };
        let d = state.demon.as_ref().unwrap();
        let target = Target {
            id: 42,
            center: d.center() + Vec3::X * 100.,
            half: vec3(30., 60., 80.),
        };
        let time = data.timing(d).frame * frames + 0.3;
        let ctx = Context {
            world: &world,
            targets: &[target],
        };
        let mut total = 0.;
        for _ in 0..(time * 120.).ceil() as usize {
            total += state
                .advance(STEP, &ctx, Vec3::new(-800., 0., 60.), &data)
                .hits
                .iter()
                .map(|h| h.damage)
                .sum::<f32>();
        }
        ensure!(
            total >= damage,
            "Archive-backed demon {kind}/{phase:?}: expected at least {damage}, got {total}"
        );
        state.validate()?;
        println!(
            "PASS original demon {kind}/{phase:?}: {total} damage, original animation frame events"
        );
    }
    let catalog = crate::inventory::Catalog::load(assets)?;
    ensure!(
        catalog.weapons[6].primary == combat::will_cost(6, false)
            && catalog.weapons[6].alternate.is_none(),
        "Demon Dice resource definition changed"
    );
    let map = crate::bsp::Bsp::parse(&assets.read("maps/skool1.bsp")?)?;
    let world = World::from_bsp(&map)?;
    for hz in [30, 60, 144] {
        let mut state = State::default();
        let eye = vec3(-1888., 1752., -452.);
        let mut guard = combat::Guard::new(vec3(-1888., 1990., -504.), 0., 1.);
        ensure!(state.throw(1, eye, Vec3::Y), "Dice throw rejected");
        let mut damage = 0.;
        let mut summoned = false;
        for _ in 0..hz * 22 {
            let targets = if guard.health > 0. {
                vec![guard.target(0)]
            } else {
                vec![]
            };
            let out = state.advance(
                1. / hz as f32,
                &Context {
                    world: &world,
                    targets: &targets,
                },
                eye,
                &data,
            );
            summoned |= state.demon.is_some();
            for h in out.hits {
                ensure!(h.id == 0, "Combat summon unexpectedly attacked Alice");
                damage += h.damage;
                guard.hurt(h.damage);
            }
        }
        ensure!(
            summoned && guard.health == 0.,
            "Dice did not defeat school guard at {hz} Hz: damage={damage}, state={state:?}"
        );
        println!("PASS Demon Dice school combat at {hz} Hz: {damage} damage, guard defeated");
    }
    println!("PASS original Dice cost, three demon skeletons/attack clips, collision-aware summon and enemy damage");
    Ok(())
}

/// Explicitly staged art checks, separate from the live combat and traversal checks.
pub async fn render_check(assets: &mut Assets) -> Result<()> {
    let mut scene = crate::render::Scene::load(assets, "skool2")?;
    let mut i = crate::interaction::Interactions::load(&scene.map)?;
    i.set_entry(assets, &scene.map, "skool2", None)?;
    let mut visuals = crate::weapons::Visuals::load(assets)?;
    let material = crate::character::skin_material()?;
    let data = Data::load(assets)?;
    // Stage on the gym floor, below its rafters, with room for the largest summon.
    let start = vec3(2280., -2830., 100.);
    let end = start - Vec3::Z * 1100.;
    let floor = scene.world.sweep(start, end, Vec3::splat(2.));
    ensure!(
        !floor.start_solid && floor.fraction < 1. && floor.normal.z > 0.7,
        "Demon visual fixture needs clear supported ground"
    );
    let feet = start.lerp(end, floor.fraction) - Vec3::Z * 1.9;
    let camera = vec3(2100., -3050., feet.z + 140.);
    ensure!(
        !scene
            .world
            .sweep(camera, camera, Vec3::splat(2.))
            .start_solid,
        "Demon visual fixture camera is obstructed"
    );
    println!("Demon visual fixture: floor {feet:?}, camera {camera:?}");
    for kind in 0..3 {
        let phases = match kind {
            0 => vec![
                Phase::Appear,
                Phase::Melee,
                Phase::Ranged,
                Phase::Pain,
                Phase::Dead,
            ],
            1 => vec![
                Phase::Appear,
                Phase::Melee,
                Phase::Claw,
                Phase::Ranged,
                Phase::Pain,
                Phase::Dead,
            ],
            _ => vec![
                Phase::Appear,
                Phase::Melee,
                Phase::Follow,
                Phase::Ranged,
                Phase::Ice,
                Phase::ChargeStart,
                Phase::Charge,
                Phase::ChargeHit,
                Phase::Pain,
                Phase::Dead,
            ],
        };
        for phase in phases {
            visuals.clear();
            let delta = if matches!(
                phase,
                Phase::Melee | Phase::Claw | Phase::Follow | Phase::ChargeHit
            ) {
                vec3(-20., -65., 0.)
            } else {
                vec3(-70., -220., 0.)
            };
            visuals.dice.demon = Some(Demon {
                kind,
                feet,
                yaw: delta.y.atan2(delta.x),
                health: HEALTH[kind],
                phase,
                time: 0.,
                life: 0.,
                idle: 0.,
                cooldown: 0.,
                target: Some(0),
                hostile: false,
                fired: 0,
                frozen: false,
                recoil: Default::default(),
                shield: 0.,
                unseen: 0.,
                hop: Vec3::ZERO,
                think: 0.,
            });
            let center = visuals.dice.demon.as_ref().unwrap().center();
            ensure!(
                visible(&scene.world, camera, center),
                "Demon visual fixture is occluded"
            );
            let target = Target {
                id: 0,
                center: center + delta,
                half: Vec3::splat(24.),
            };
            ensure!(
                visible(&scene.world, center, target.center),
                "Demon visual attack is obstructed"
            );
            let time = if phase == Phase::Appear {
                0.35
            } else if phase == Phase::Melee {
                data.attacks[kind][0].frame * [8., 6., 12.][kind] + 0.035
            } else if phase == Phase::Ranged {
                data.attacks[kind][1].frame * [9., 20., 10.][kind]
                    + if kind == 1 { 0.18 } else { 0.035 }
            } else {
                data.timing(visuals.dice.demon.as_ref().unwrap()).frame
                    * match phase {
                        Phase::Claw => 6.,
                        Phase::Ice => 12.,
                        Phase::ChargeHit => 1.,
                        Phase::Follow => 3.,
                        _ => 5.,
                    }
                    + 0.035
            };
            let frames = (time * 60.).ceil() as usize;
            for frame in 0..frames {
                visuals.dice.advance(
                    1. / 60.,
                    &Context {
                        world: &scene.world,
                        targets: &[target],
                    },
                    camera,
                    &data,
                );
                clear_background(BLACK);
                set_camera(&Camera3D {
                    position: camera,
                    target: center,
                    up: Vec3::Z,
                    fovy: 75_f32.to_radians(),
                    z_near: 2.,
                    z_far: 30000.,
                    ..Default::default()
                });
                scene.draw(camera, 0., false, false, &i.transforms());
                material.atmosphere(&scene.atmosphere, camera);
                visuals.atmosphere(&scene.atmosphere, camera);
                visuals.draw_effects(&material, camera, false, false);
                crate::render::depth_read_only(|| {
                    scene.draw(camera, 0., false, true, &i.transforms())
                });
                set_default_camera();
                draw_text(
                    &format!("STAGED DEMON DICE / {} / {phase:?}", MODELS[kind]),
                    24.,
                    35.,
                    24.,
                    WHITE,
                );
                if frame + 1 == frames {
                    crate::viewer::save_capture(std::path::Path::new(&format!(
                        "private/dice-{kind}-{phase:?}.png"
                    )))?;
                }
                next_frame().await;
            }
        }
    }
    println!("PASS staged native Demon Dice models, appearance, melee and ranged poses/effects for all three tiers");
    Ok(())
}

#[cfg(test)]
mod tests {
    include!("dice_tests.rs");
    use super::*;
    fn data() -> Data {
        Data {
            clips: std::array::from_fn(|_| Default::default()),
            skeletons: Vec::new(),
            events: Vec::new(),
            attacks: [[Timing {
                duration: 1.4,
                frame: 0.05,
            }; 2]; 3],
        }
    }
    fn floor() -> World {
        World::fixture(&[(vec3(-2000., -2000., -40.), vec3(2000., 2000., 0.))])
    }
    fn demon(kind: usize) -> State {
        State {
            demon: Some(Demon {
                kind,
                feet: Vec3::Z * 0.1,
                yaw: 0.,
                health: HEALTH[kind],
                phase: Phase::Idle,
                time: 0.,
                life: 0.,
                idle: 0.,
                cooldown: 0.,
                target: None,
                hostile: false,
                fired: 0,
                frozen: false,
                recoil: Default::default(),
                shield: 0.,
                unseen: 0.,
                hop: Vec3::ZERO,
                think: 0.,
            }),
            ..State::default()
        }
    }
    fn encoded(s: &State) -> serde_json::Value {
        serde_json::to_value(s).unwrap()
    }
    #[test]
    fn earthquake_scales_by_distance_decays_and_stops_at_its_duration() {
        let mut q = Quake::default();
        // earthquake 0.5 1 2000 1 at 1050 units: 1 - 1000/2000 of the magnitude.
        q.start(0.5, 1., Some(2000.), true, 1050.);
        assert!((q.mag - 0.25).abs() < 1e-6 && (q.reduce - 0.025).abs() < 1e-6);
        let mut seed = 1;
        for _ in 0..60 {
            q.step(&mut seed);
            assert!(q.kick.x.abs() <= 0.5 + 1e-6 && q.kick.z.abs() <= 0.75 + 1e-6);
        }
        assert!(q.mag < 0.14 && q.left > 0.);
        for _ in 0..62 {
            q.step(&mut seed);
        }
        assert!(q.left <= 0.);
        // Beyond the radius nothing starts.
        let mut far = Quake::default();
        far.start(1.5, 0.5, Some(2000.), true, 2100.);
        assert!(far.left == 0.);
    }
    #[test]
    fn king_tiki_earthquake_events_parse() {
        let model = crate::animation_events::Model::parse(
            "TIKI\nanimations\n{\nrun_attack1c a.ska\n{\nserver\n{\n1 melee 35 \"\" \"impale\" \"32 125 128\" 150 1\n1 earthquake 1.5 0.5 2000 1\n}\n}\n}\n",
        )
        .unwrap();
        assert!(model.clips["run_attack1c"].iter().any(|e| e.command
            == crate::animation_events::Command::Earthquake {
                magnitude: 1.5,
                duration: 0.5,
                radius: Some(2000.),
                decay: true
            }));
    }
    #[test]
    fn watch_freezes_summons_and_their_bolts_but_thrown_dice_keep_rolling() {
        let world = floor();
        let targets = [Target {
            id: 2,
            center: vec3(400., 0., 80.),
            half: Vec3::splat(20.),
        }];
        let ctx = Context {
            world: &world,
            targets: &targets,
        };
        let eye = Vec3::Z * 60.;
        let mut s = demon(1);
        s.bolts.push(Bolt {
            position: vec3(50., 0., 80.),
            velocity: Vec3::X * 100.,
            age: 0.,
            hostile: false,
            ice: false,
            id: 1,
        });
        let before = encoded(&s);
        for _ in 0..240 {
            assert!(s
                .advance_timed(STEP, false, &ctx, eye, &data())
                .hits
                .is_empty());
        }
        assert_eq!(before["demon"], encoded(&s)["demon"]);
        assert_eq!(before["bolts"], encoded(&s)["bolts"]);
        let mut restored: State = serde_json::from_value(encoded(&s)).unwrap();
        for _ in 0..120 {
            s.advance_timed(STEP, true, &ctx, eye, &data());
            restored.advance_timed(STEP, true, &ctx, eye, &data());
        }
        assert_eq!(encoded(&s), encoded(&restored));
        assert_ne!(before["demon"], encoded(&s)["demon"]);
        assert_ne!(before["bolts"], encoded(&s)["bolts"]);
        let mut rolling = State::default();
        assert!(rolling.throw(1, eye, Vec3::X));
        let start = rolling.dice[0].position;
        rolling.advance_timed(0.1, false, &ctx, eye, &data());
        assert_ne!(start, rolling.dice[0].position);
        assert!(rolling.dice[0].age > 0.);
    }
    #[test]
    fn rolls_respect_collection_counts_and_original_tier_thresholds() {
        assert_eq!(tier(&[6]), 0);
        assert_eq!(tier(&[4, 4]), 0);
        assert_eq!(tier(&[4, 5]), 1);
        assert_eq!(tier(&[4, 4, 4]), 1);
        assert_eq!(tier(&[4, 4, 5]), 2);
        for count in 1..=3 {
            let mut s = State::default();
            assert!(s.throw(count, Vec3::Z * 60., Vec3::X));
            assert_eq!(s.dice.len(), count as usize);
            assert!(s.dice.iter().all(|d| (1..=6).contains(&d.pip)));
            assert!(!s.throw(count, Vec3::ZERO, Vec3::X));
        }
    }
    #[test]
    fn mid_roll_restart_is_deterministic_and_pause_freezes_every_timer() {
        let world = floor();
        let targets = [Target {
            id: 1,
            center: vec3(400., 0., 80.),
            half: Vec3::splat(20.),
        }];
        let ctx = Context {
            world: &world,
            targets: &targets,
        };
        let eye = Vec3::Z * 60.;
        let mut a = State::default();
        a.throw(3, eye, Vec3::X);
        a.advance(0.1, &ctx, eye, &data());
        let saved = encoded(&a);
        let mut b: State = serde_json::from_value(saved.clone()).unwrap();
        b.validate().unwrap();
        b.advance(0., &ctx, eye, &data());
        assert_eq!(saved, encoded(&b));
        for _ in 0..900 {
            let x = a.advance(STEP, &ctx, eye, &data());
            let y = b.advance(STEP, &ctx, eye, &data());
            assert_eq!(encoded(&a), encoded(&b));
            assert_eq!(
                x.hits.iter().map(|h| (h.id, h.damage)).collect::<Vec<_>>(),
                y.hits.iter().map(|h| (h.id, h.damage)).collect::<Vec<_>>()
            );
        }
        assert!(a.demon.is_some());
        let mut bad = a.clone();
        bad.demon.as_mut().unwrap().kind = 9;
        assert!(bad.validate().is_err());
        let mut bad = a;
        bad.cooldown = f32::NAN;
        assert!(bad.validate().is_err());
    }
    #[test]
    fn saves_from_the_first_dice_system_load_validate_and_keep_their_state() {
        // Written before the shield, recoil, freeze, beam, bolt-id, forced-king and world-clock
        // fields existed: a mid-air roll's clocks and a live summon must load unchanged.
        let old = serde_json::json!({
            "dice": [{"position": [10., 20., 30.], "velocity": [40., 0., -20.], "age": 0.25,
                      "resting": false, "pip": 4}],
            "demon": null,
            "bolts": [],
            "seed": 123456,
            "cooldown": 5.75,
            "time": 0.25,
            "accumulator": 0.004
        });
        let rolling: State = serde_json::from_value(old.clone()).unwrap();
        rolling.validate().unwrap();
        let saved = encoded(&rolling);
        for key in ["dice", "demon", "bolts", "seed", "accumulator"] {
            assert_eq!(saved[key], old[key], "{key}");
        }
        assert!(
            (saved["cooldown"].as_f64().unwrap() - 5.75).abs() < 1e-6
                && (saved["time"].as_f64().unwrap() - 0.25).abs() < 1e-6
        );
        assert_eq!(saved["world_accumulator"], 0.0);
        assert_eq!(saved["forced_king"], false);
        for (kind, phase) in [(0, "Idle"), (1, "Melee"), (2, "Ranged"), (2, "Vanish")] {
            let old = serde_json::json!({
                "dice": [],
                "demon": {"kind": kind, "feet": [0., 0., 0.], "yaw": 1.5, "health": 20.,
                          "phase": phase, "time": 1.25, "life": 30., "idle": 0.5,
                          "cooldown": 1., "target": 7, "hostile": kind == 1, "fired": 2},
                "bolts": [{"position": [1., 2., 3.], "velocity": [100., 0., 0.], "age": 0.5,
                           "hostile": true}],
                "seed": 9, "cooldown": 0., "time": 0., "accumulator": 0.
            });
            let s: State = serde_json::from_value(old).unwrap();
            s.validate().unwrap();
            let d = s.demon.as_ref().unwrap();
            assert_eq!((d.kind, d.health, d.time), (kind, 20., 1.25));
            assert!(!d.frozen && d.shield == 0. && d.recoil.valid());
            assert_eq!(encoded(&s)["bolts"][0]["ice"], false);
            let again: State = serde_json::from_value(encoded(&s)).unwrap();
            assert_eq!(encoded(&again), encoded(&s));
        }
    }
    #[test]
    fn all_demons_have_melee_and_ranged_contacts_at_consistent_rates() {
        let world = floor();
        for kind in 0..3 {
            for distance in [70., 400.] {
                let mut results = Vec::new();
                for hz in [30, 60, 144] {
                    let mut s = demon(kind);
                    let center = s.demon.as_ref().unwrap().target().center;
                    let target = Target {
                        id: 2,
                        center: center + Vec3::X * distance,
                        half: Vec3::splat(20.),
                    };
                    let mut damage = 0.;
                    for _ in 0..hz * 5 {
                        for hit in s
                            .advance(
                                1. / hz as f32,
                                &Context {
                                    world: &world,
                                    targets: &[target],
                                },
                                Vec3::Z * 60.,
                                &data(),
                            )
                            .hits
                        {
                            assert_eq!(hit.id, 2);
                            damage += hit.damage;
                        }
                    }
                    assert!(damage > 0., "kind {kind} distance {distance}");
                    results.push(damage);
                }
                assert_eq!(results[0], results[1]);
                assert_eq!(results[0], results[2]);
            }
        }
    }
    #[test]
    fn walls_stop_attack_damage_and_blocked_spawn_never_places_a_body_in_solid() {
        let world = World::fixture(&[
            (vec3(-2000., -2000., -40.), vec3(2000., 2000., 0.)),
            (vec3(150., -300., 0.), vec3(160., 300., 500.)),
        ]);
        let target = Target {
            id: 2,
            center: vec3(400., 0., 80.),
            half: Vec3::splat(20.),
        };
        for kind in 0..3 {
            let mut s = demon(kind);
            s.demon.as_mut().unwrap().set(Phase::Ranged);
            s.demon.as_mut().unwrap().target = Some(2);
            for _ in 0..600 {
                assert!(s
                    .advance(
                        STEP,
                        &Context {
                            world: &world,
                            targets: &[target]
                        },
                        Vec3::Z * 60.,
                        &data()
                    )
                    .hits
                    .is_empty());
            }
        }
        let sealed = World::fixture(&[
            (vec3(-500., -500., -40.), vec3(500., 500., 0.)),
            (vec3(-500., -500., 65.), vec3(500., 500., 90.)),
        ]);
        for kind in 0..3 {
            assert!(spawn(&sealed, Vec3::Z * 8., kind).is_none());
        }
    }
    #[test]
    fn empty_room_summon_turns_hostile_and_death_stops_attacks() {
        let world = floor();
        let ctx = Context {
            world: &world,
            targets: &[],
        };
        let eye = Vec3::Z * 60.;
        let mut s = State::default();
        s.throw(1, eye, Vec3::X);
        let mut damage = 0.;
        for _ in 0..2400 {
            for h in s.advance(STEP, &ctx, eye, &data()).hits {
                assert_eq!(h.id, ALICE);
                damage += h.damage;
            }
        }
        assert!(damage > 0.);
        s.hurt(1000.);
        assert!(s.target().is_none());
        let mut closes = 0;
        for _ in 0..300 {
            let feedback = s.advance(STEP, &ctx, eye, &data());
            assert!(feedback.hits.is_empty());
            closes += feedback.sounds.iter().filter(|&&s| s == CLOSE).count();
        }
        assert_eq!(closes, 0); // Killed actors use death, not the idle dismissal rift.
        assert!(s.demon.is_none() && s.ready());
    }
    #[test]
    fn emerging_walkers_hop_out_of_the_rift_and_land_unlike_fliers() {
        let world = floor();
        for kind in 0..3 {
            let mut s = demon(kind);
            let d = s.demon.as_mut().unwrap();
            if kind != 0 {
                d.hop = vec3(100., 0., 50.);
            }
            let start = d.feet;
            for _ in 0..240 {
                s.advance(
                    1. / 120.,
                    &Context { world: &world, targets: &[] },
                    Vec3::Z * 60.,
                    &data(),
                );
            }
            let d = s.demon.as_ref().unwrap();
            assert_eq!(d.hop, Vec3::ZERO, "kind {kind} never landed");
            if kind != 0 {
                assert!(d.feet.x - start.x > 5. && d.feet.x - start.x < 40.);
                assert!(d.feet.z.abs() < 1.);
            }
        }
    }
    #[test]
    fn rift_stays_where_it_opened_shrinks_at_five_seconds_and_goes_at_ten() {
        let world = floor();
        let ctx = Context { world: &world, targets: &[] };
        let eye = Vec3::Z * 60.;
        let mut s = State::default();
        s.throw(1, eye, Vec3::X);
        let mut fixed = None;
        let mut moved = 0.;
        let mut seen_after_five = false;
        let far = vec3(0., 300., 60.);
        for _ in 0..(14. / STEP) as usize {
            let out = s.advance(STEP, &ctx, far, &data());
            if let Some(r) = s.rift.as_ref().or(s.glows.last()) {
                let at = *fixed.get_or_insert(r.feet);
                assert_eq!(r.feet, at, "the rift entity never moves");
                assert!(r.age < 10.01, "removed at 10 s");
                seen_after_five |= r.age > 5.;
            }
            if let Some(d) = &s.demon {
                moved = f32::max(moved, d.feet.distance(fixed.unwrap_or(d.feet)));
            }
            let _ = out;
        }
        assert!(seen_after_five && s.glows.is_empty());
        assert!(moved > 20., "the summon walks away from the fixed rift");
        assert_eq!(rift_shrink(4.9), 1.);
        assert!((rift_shrink(5.5) - 0.01).abs() < 1e-6 && rift_shrink(7.) == rift_shrink(5.5));
    }
    #[test]
    fn notarget_removes_alice_from_hostile_demon_targets() {
        let world = floor();
        let ctx = Context {
            world: &world,
            targets: &[],
        };
        let eye = vec3(80., 0., 60.);
        let mut s = demon(0);
        s.demon.as_mut().unwrap().hostile = true;
        s.notarget = true;
        let before = s.demon.as_ref().unwrap().feet;
        for _ in 0..60 {
            assert!(s.advance(STEP, &ctx, eye, &data()).hits.is_empty());
        }
        assert_eq!(s.demon.as_ref().unwrap().feet, before);
        s.notarget = false;
        let mut hits = 0;
        for _ in 0..240 {
            hits += s.advance(STEP, &ctx, eye, &data()).hits.len();
        }
        assert!(hits > 0);
    }
    #[test]
    fn cleared_enemies_are_not_resurrected_or_replaced_with_alice() {
        let world = floor();
        let mut s = demon(0);
        let target = Target {
            id: 7,
            center: vec3(80., 0., 50.),
            half: Vec3::splat(20.),
        };
        s.advance(
            0.1,
            &Context {
                world: &world,
                targets: &[target],
            },
            Vec3::Z * 60.,
            &data(),
        );
        for _ in 0..500 {
            assert!(s
                .advance(
                    STEP,
                    &Context {
                        world: &world,
                        targets: &[]
                    },
                    Vec3::Z * 60.,
                    &data()
                )
                .hits
                .is_empty());
        }
        assert!(s.demon.is_none());
    }
}
