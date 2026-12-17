//! Hit blood: Sentient damage spawns the actor's tik `bloodmodel` (blood_spray,
//! blood_spray_green or blood_spray_sparks) at the hit as a short-lived effect
//! (FAKK2 Sentient::ArmorDamage posts EV_Remove 1 s after spawning it).
use crate::{
    assets::Assets, collision::World, particles::Attached, skeletal::Transform, texture,
};
use macroquad::prelude::*;
use std::collections::BTreeMap;

/// Ghidra FUN_100de6f0 posts the spray entity's remove event with delay 0x3EE66666 (0.45 s, float at
/// 0x101795e8); CE saw it gone by 0.5 s. Scale is 1.0 for Alice and for enemies.
const EMIT: f32 = 0.45;
const LINGER: f32 = 0.8;

#[derive(Default)]
pub struct Blood {
    /// Actor model -> its bloodmodel template (None: the tik bleeds nothing).
    models: BTreeMap<String, Option<String>>,
    templates: BTreeMap<String, Option<Attached>>,
    live: Vec<(Attached, Vec3, f32, f32)>,
    /// Floor decals (original blood1..6_decal, o_ and g_ variants by bloodmodel).
    textures: BTreeMap<String, Option<Texture2D>>,
    decals: Vec<Decal>,
    seed: u32,
    /// Seconds of play, and when the last hit blood spawned (native: one burst per 0.2 s).
    clock: f32,
    last: Option<f32>,
}
/// Native `FUN_100d92c0` (Sentient damage) never bleeds for fire, eyebeam, lava, gas, slime,
/// drowning, falling, lifedrain, radiation or sling damage. Everything else does, ice wand included.
pub fn bleeds(kind: crate::combat::DamageKind) -> bool {
    !matches!(kind, crate::combat::DamageKind::EyeStaff | crate::combat::DamageKind::Fire)
}
/// The actor model a level controller's enemy uses, by hit id offset from its registered base.
pub fn level_model(controller: &str, local: usize) -> Option<&'static str> {
    Some(match controller {
        "centipede1" | "centipede2" | "garden2" | "potears2" => "c_armyant",
        "grounds2" | "keep" => "cardguard_diamond",
        "hatter2" if local < 100 => "c_madhatter",
        "hatter2" => "c_clockwork",
        "rchess1" if local < 100 => "c_chess_red_king",
        "rchess1" => "c_chess_red_knight",
        "wchess1" | "wchess2" => "c_chess_knight",
        "funhouse" => "c_tweedle_dee",
        _ => return None,
    })
}
struct Decal {
    center: Vec3,
    normal: Vec3,
    radius: f32,
    spin: f32,
    life: f32,
    age: f32,
    texture: String,
    /// Native CG_ImpactMark texture axes (s, t); None uses `spin` around the normal.
    axes: Option<(Vec3, Vec3)>,
    /// Shader alphaFunc (materials::Stage::alpha_test codes).
    alpha_test: u8,
}
const MAX_DECALS: usize = 48;
/// Native decal polys (CE hook on the engine's poly add, game-clock): vertex RGBA 255,255,255,255
/// for 9 s, then alpha falls linearly to 0 over 1 s (removed ~10 s after spawn).
const FADE: f32 = 1.;
fn decal_alpha(life: f32, age: f32) -> f32 {
    ((life - age) / FADE).clamp(0., 1.)
}
/// CG_ImpactMark (cgamex86 0x3001e030) with orientation 0, as ET_DECAL passes it (0x3001bba0):
/// angles = vectoangles(-nx, -ny, nz) (0x30027370), AnglesToAxis (0x3002a090), axis[2] *= -1.
/// Texture s runs along axis[1] and t along axis[2], both `dot(p - origin, axis) * 0.5 / r + 0.5`.
fn impact_mark_axes(normal: Vec3) -> (Vec3, Vec3) {
    let v = vec3(-normal.x, -normal.y, normal.z);
    let yaw = if v.x == 0. && v.y == 0. { 0. } else { v.y.atan2(v.x) };
    let pitch = -v.z.atan2(v.x.hypot(v.y));
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    // Roll 0: axis[1] = (-sy, cy, 0), axis[2] = (sp*cy, sp*sy, cp).
    (vec3(-sy, cy, 0.), -vec3(sp * cy, sp * sy, cp))
}
#[cfg(test)]
mod decal_tests {
    use super::*;
    #[test]
    fn impact_mark_axes_match_native_floor_and_wall() {
        // Floor: vectoangles(0,0,1) = (-90, 0, 0) -> axis[1] = +Y, -axis[2] = +X.
        let (s, t) = impact_mark_axes(Vec3::Z);
        assert!(s.abs_diff_eq(Vec3::Y, 1e-5) && t.abs_diff_eq(Vec3::X, 1e-5), "{s} {t}");
        // Wall facing +X: v = (-1,0,0), yaw 180, pitch 0 -> axis[1] = -Y, -axis[2] = -Z.
        let (s, t) = impact_mark_axes(Vec3::X);
        assert!(s.abs_diff_eq(-Vec3::Y, 1e-5) && t.abs_diff_eq(-Vec3::Z, 1e-5), "{s} {t}");
    }
    /// Native CE capture: full alpha through 9 s, ~half at 9.5 s, gone at 10 s.
    #[test]
    fn alpha_matches_native_timeline() {
        assert_eq!(decal_alpha(10., 0.), 1.);
        assert_eq!(decal_alpha(10., 8.9), 1.);
        assert!((decal_alpha(10., 9.5) - 0.5).abs() < 1e-4);
        assert_eq!(decal_alpha(10., 10.), 0.);
    }
}
impl Blood {
    fn blood_model(&mut self, assets: &mut Assets, model: &str) -> Option<String> {
        self.models
            .entry(model.to_owned())
            .or_insert_with(|| {
                let text = assets.read(&format!("models/{model}.tik")).ok()?;
                String::from_utf8_lossy(&text).lines().find_map(|l| {
                    let mut w = l.split_whitespace();
                    (w.next()?.eq_ignore_ascii_case("bloodmodel"))
                        .then(|| w.next().map(|s| s.trim_end_matches(".tik").to_lowercase()))
                        .flatten()
                })
            })
            .clone()
    }
    /// Native hit blood (`FUN_100de6f0`): a spray at the hit plus a 50% floor decal, for any
    /// damage that bleeds, at most once every 0.2 s of play.
    pub fn hit(
        &mut self,
        assets: &mut Assets,
        specs: &BTreeMap<String, texture::MaterialSpec>,
        world: &World,
        model: &str,
        at: Vec3,
        kind: crate::combat::DamageKind,
        damage: f32,
    ) {
        if !bleeds(kind) || self.blood_model(assets, model).is_none() {
            return;
        }
        if self.last.is_some_and(|t| self.clock - t < 0.2) {
            return;
        }
        self.last = Some(self.clock);
        self.spawn(assets, specs, model, at);
        self.splat(assets, specs, world, model, at, 25., damage);
    }
    /// Alice hurt (CE, 8 hits): the same burst as an enemy's, spray at her origin (32 above her
    /// feet, scale 1.0) and a decal ray from there; fire, lava and other no-blood types skip it.
    pub fn alice(
        &mut self,
        assets: &mut Assets,
        specs: &BTreeMap<String, texture::MaterialSpec>,
        world: &World,
        feet: Vec3,
    ) {
        if self.last.is_some_and(|t| self.clock - t < 0.2) {
            return;
        }
        self.last = Some(self.clock);
        self.spawn(assets, specs, "alice", feet + Vec3::Z * 32.);
        self.splat(assets, specs, world, "alice", feet, 32., 0.);
    }
    pub fn spawn(
        &mut self,
        assets: &mut Assets,
        specs: &BTreeMap<String, texture::MaterialSpec>,
        model: &str,
        at: Vec3,
    ) {
        self.spawn_scaled(assets, specs, model, at, 1.);
    }
    /// A smaller burst: Alice only loses a few droplets when hurt on PC.
    pub fn spawn_scaled(
        &mut self,
        assets: &mut Assets,
        specs: &BTreeMap<String, texture::MaterialSpec>,
        model: &str,
        at: Vec3,
        scale: f32,
    ) {
        let Some(name) = self.blood_model(assets, model) else { return };
        let template = self
            .templates
            .entry(name.clone())
            .or_insert_with(|| {
                // CE/Ghidra: the blood sprites are 16 px (blood_drip, blood_spray); the engine draws a
                // sprite at texture width times scale, a quarter of this renderer's 64 px baseline.
                Attached::load(assets, &name, specs).ok().flatten().map(Attached::engine_sprite_size)
            });
        if let Some(t) = template {
            if self.live.len() >= 16 {
                self.live.remove(0);
            }
            self.live.push((t.fork(), at, 0., scale));
        }
    }
    fn roll(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }
    /// A blood decal on the floor under `at` (hit blood only).
    pub fn splat(
        &mut self,
        assets: &mut Assets,
        specs: &BTreeMap<String, texture::MaterialSpec>,
        world: &World,
        model: &str,
        at: Vec3,
        origin_above: f32,
        damage: f32,
    ) {
        let Some(name) = self.blood_model(assets, model) else { return };
        // Original hit blood (fgamex86 FUN_100de6f0) only places a floor decal when rand() > 0.5.
        if self.roll() <= 0.5 {
            return;
        }
        let prefix = if name.contains("green") {
            "g_"
        } else if name.contains("sparks") {
            "o_"
        } else {
            ""
        };
        let n = 1 + (self.roll() * 6.) as usize % 6;
        let key = format!("{prefix}blood{n}_decal");
        let loaded = self.textures.entry(key.clone()).or_insert_with(|| {
            let path = texture::resolve(assets, &key, specs)?;
            let image = texture::decode(assets, &path).ok()?;
            Some(Texture2D::from_rgba8(image.width, image.height, &image.pixels))
        });
        if loaded.is_none() {
            return;
        }
        // CE (FUN_100de6f0, hooked over 12 hits): a point trace from the entity origin along
        // d = (centroid - origin) + (crandom(20), crandom(20), -50), reaching |d| + 10 units. The
        // decal sits at the trace end on any surface it meets; nothing beyond that reach.
        let start = at + Vec3::Z * origin_above;
        let d = vec3((self.roll() * 2. - 1.) * 20., (self.roll() * 2. - 1.) * 20., -origin_above - 50.);
        let end = start + d * (1. + 10. / d.length());
        let trace = world.sweep(start, end, Vec3::splat(0.1));
        if trace.start_solid || trace.fraction >= 1. {
            return;
        }
        let center = start.lerp(end, trace.fraction);
        // Native (FUN_100de6f0 / FUN_100d94c0): s = ((clamp(entity+0xb8, 50, 250) - 50) / 200) * 6 + 10
        // scaled by clamp(damage / 30, 0.3, 2.0) when damage > 0; decal radius = s + rand() * s.
        // The entity field at +0xb8 is unidentified, so the 10..16 base takes its midpoint.
        let mut s = 13.;
        if damage > 0. {
            s *= (damage / 30.).clamp(0.3, 2.);
        }
        let radius = s + self.roll() * s;
        if self.decals.len() >= MAX_DECALS {
            self.decals.remove(0);
        }
        let spin = self.roll() * std::f32::consts::TAU;
        self.decals.push(Decal {
            center: center + trace.normal * 0.4,
            normal: trace.normal,
            radius,
            spin,
            life: 10.,
            age: 0.,
            texture: key,
            axes: None,
            alpha_test: 0,
        });
    }
    /// Native `floordecal lava_puddle1_1 24`: a radius-24 puddle on the floor under `at`.
    pub fn puddle(
        &mut self,
        assets: &mut Assets,
        specs: &BTreeMap<String, texture::MaterialSpec>,
        world: &World,
        at: Vec3,
    ) {
        let key = "lava_puddle1_1".to_string();
        let loaded = self.textures.entry(key.clone()).or_insert_with(|| {
            let path = texture::resolve(assets, &key, specs)?;
            let image = texture::decode(assets, &path).ok()?;
            Some(Texture2D::from_rgba8(image.width, image.height, &image.pixels))
        });
        if loaded.is_none() {
            return;
        }
        let start = at + Vec3::Z * 16.;
        let trace = world.sweep(start, start - Vec3::Z * 96., Vec3::splat(0.1));
        if trace.start_solid || trace.fraction >= 1. {
            return;
        }
        if self.decals.len() >= MAX_DECALS {
            self.decals.remove(0);
        }
        let center = start.lerp(start - Vec3::Z * 96., trace.fraction);
        self.decals.push(Decal {
            center: center + trace.normal * 0.4,
            normal: trace.normal,
            radius: 24.,
            spin: 0.,
            life: 10.,
            age: 0.,
            texture: key,
            axes: None,
            alpha_test: 0,
        });
    }
    /// Native PhantasmAttack mode 3 (fgamex86 0x10044720): a chain that ends on the world spawns a
    /// decal (FUN_1005e790) named `boojum_impact_decal` with radius 24 (float 0x10163278) at the
    /// trace end, oriented by the surface normal. It fades like every native decal poly.
    pub fn chain_landing(
        &mut self,
        assets: &mut Assets,
        specs: &BTreeMap<String, texture::MaterialSpec>,
        at: Vec3,
        normal: Vec3,
    ) {
        let key = "boojum_impact_decal".to_string();
        let loaded = self.textures.entry(key.clone()).or_insert_with(|| {
            let path = texture::resolve(assets, &key, specs)?;
            let image = texture::decode(assets, &path).ok()?;
            Some(Texture2D::from_rgba8(image.width, image.height, &image.pixels))
        });
        if loaded.is_none() {
            return;
        }
        let Some(normal) = normal.try_normalize().filter(|_| at.is_finite()) else { return };
        // decals.shader: ice_splotch.tga, GL_SRC_ALPHA/ONE_MINUS_SRC_ALPHA, alphaFunc GE128, so
        // the splotch edge erodes as the vertex alpha fades rather than going translucent.
        let alpha_test = specs
            .get(&key)
            .and_then(|m| m.stages.first())
            .map_or(0, |s| s.alpha_test);
        if self.decals.len() >= MAX_DECALS {
            self.decals.remove(0);
        }
        self.decals.push(Decal {
            center: at + normal * 0.4,
            normal,
            radius: 24.,
            spin: 0.,
            life: 10.,
            age: 0.,
            texture: key,
            axes: Some(impact_mark_axes(normal)),
            alpha_test,
        });
    }
    pub fn clear_decals(&mut self) {
        self.decals.clear();
    }
    pub fn update(&mut self, dt: f32) {
        self.clock += dt;
        for d in &mut self.decals {
            d.age += dt;
        }
        self.decals.retain(|d| d.age < d.life);
        for (_, _, age, _) in &mut self.live {
            *age += dt;
        }
        self.live.retain(|(_, _, age, _)| *age < EMIT + LINGER);
    }
    pub fn draw(&mut self, camera: Vec3, atmosphere: &crate::environment::Atmosphere) {
        for (effect, at, age, scale) in &mut self.live {
            let origin = Transform { translation: *at, rotation: Quat::IDENTITY };
            effect.draw(*age, *scale, |_, _| origin, |_, t, default| default && t < EMIT, camera, atmosphere);
        }
    }
    pub fn draw_decals(&self, _clock: f32) {
        for d in &self.decals {
            let Some(Some(texture)) = self.textures.get(&d.texture) else { continue };
            let (x, y) = if let Some((s, t)) = d.axes {
                (s * d.radius, t * d.radius)
            } else {
                let x = d.normal.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
                let y = d.normal.cross(x);
                let (sin, cos) = d.spin.sin_cos();
                ((x * cos + y * sin) * d.radius, (y * cos - x * sin) * d.radius)
            };
            // Native `blood*_decal` / `g_` / `o_` materials: unlit (nolightmap), GL_SRC_ALPHA /
            // GL_ONE_MINUS_SRC_ALPHA, alphagen vertex over white vertex colour. Drawing them through the
            // lit cutout fallback gave hard, shaded edges and the wrong colour.
            let fade = (decal_alpha(d.life, d.age) * 255.) as u8;
            let mesh = Mesh {
                vertices: [
                    (d.center - x - y, vec2(0., 0.)),
                    (d.center + x - y, vec2(1., 0.)),
                    (d.center + x + y, vec2(1., 1.)),
                    (d.center - x + y, vec2(0., 1.)),
                ]
                .map(|(p, uv)| {
                    Vertex::new(p.x, p.y, p.z, uv.x, uv.y, Color::from_rgba(255, 255, 255, fade))
                })
                .to_vec(),
                indices: vec![0, 1, 2, 0, 2, 3],
                texture: Some(texture.clone()),
            };
            crate::render_fx::effect_tested(&mesh, crate::materials::Blend::Alpha, d.alpha_test);
        }
    }
}
