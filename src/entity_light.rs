//! Native actor lighting: the ambient cube of alice.exe `FUN_004a5ce0`.
//!
//! Entities whose flags include 0x200 (betterlighting: Alice and every actor) are not lit from the
//! lightgrid. The renderer builds a six-face colour cube in the entity's own axes from
//!   * the world `ambientlight` colour (`FUN_004a3e60`, only when the map has spherelights and a
//!     sample leaf was found; otherwise every face is white),
//!   * the world sun (`FUN_004a37a0`: `suncolor`/`sundirection`, lit only when a ray toward the sun
//!     ends on a sky surface),
//!   * the static spherelights of the leaves around the model (`FUN_004a4180` + `FUN_004a48d0` /
//!     `FUN_004a43e0`), and
//!   * with any dynamic light in the frame, per-vertex dynamic lights (`FUN_004a4fb0`),
//! and every vertex reads the cube with its absolute-normal axis weights (`FUN_004a5400`).
use crate::bsp::{Bsp, SphereLight};
use crate::collision::World;
use crate::lighting::Light;
use macroquad::prelude::*;
use std::cell::RefCell;

/// Cube face order of `DAT_0053e1d0`: +X, -X, +Y, -Y, +Z, -Z.
const FACES: [Vec3; 6] = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
/// `FUN_004a3c40` / `FUN_004a58d0`: the nine leaf sample offsets (units of the bounds radius).
const SAMPLES: [Vec3; 9] = [
    Vec3::ZERO,
    Vec3::Z,
    Vec3::X,
    Vec3::Y,
    Vec3::NEG_X,
    Vec3::NEG_Y,
    vec3(1., 1., 0.),
    vec3(-1., -1., 0.),
    Vec3::NEG_Z,
];
/// Entity flag bits read by the path (alice.exe `Entity` +4).
pub const FLAG_BETTERLIGHTING: u32 = 0x200;
pub const FLAG_MINLIGHT: u32 = 0x2_0000;
pub const FLAG_INVISIBLE: u32 = 0x800_0000;

#[derive(Clone, Debug)]
pub struct LeafTree {
    pub nodes: Vec<(Vec3, f32, [i32; 2])>,
    pub areas: Vec<i32>,
}
struct State {
    lights: Vec<SphereLight>,
    lists: Vec<Vec<u32>>,
    tree: LeafTree,
    world: Option<World>,
    ambient: Vec3,
    sun: Option<(Vec3, Vec3)>,
}
thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static DEBUG: RefCell<String> = const { RefCell::new(String::new()) };
}
/// The last human-sized actor's cube, for the debug overlay (compare with alice.exe 0x1bb8420).
pub fn debug_row() -> String {
    DEBUG.with(|d| d.borrow().clone())
}

/// `FUN_0049f8e0` (R_PointInLeaf): a point exactly on a plane goes to the back child.
fn leaf_at(tree: &LeafTree, point: Vec3) -> Option<usize> {
    if tree.nodes.is_empty() {
        return None;
    }
    let mut index = 0_i32;
    for _ in 0..tree.nodes.len() + 1 {
        if index < 0 {
            return Some((-1_i64 - index as i64) as usize);
        }
        let (normal, distance, children) = tree.nodes[index as usize];
        index = children[usize::from(point.dot(normal) - distance <= 0.)];
    }
    None
}
fn parse3(text: &str) -> Option<Vec3> {
    let mut it = text.split_whitespace().map(|v| v.parse::<f32>());
    Some(vec3(it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?))
}
/// `AngleVectors` forward for `sundirection` (pitch yaw roll).
fn forward(angles: Vec3) -> Vec3 {
    let (p, y) = (angles.x.to_radians(), angles.y.to_radians());
    vec3(p.cos() * y.cos(), p.cos() * y.sin(), -p.sin())
}

/// Installs the loaded map's static entity lights, leaf lists and world ambient/sun
/// (alice.exe `FUN_004921d0`, `FUN_00492330`, `FUN_004a5610`).
pub fn set_map(map: &Bsp) {
    let world_keys = map.entities.iter().find(|e| e.get("classname").is_some_and(|c| c == "worldspawn"));
    let key = |name: &str| world_keys.and_then(|e| e.get(name)).and_then(|v| parse3(v));
    let ambient = key("ambientlight").unwrap_or(Vec3::ZERO);
    let has_sun = world_keys.is_some_and(|e| e.contains_key("suncolor") || e.contains_key("sundirection"));
    // r_overBrightBits 0: the scale `1 << shift` is one.
    let sun = has_sun.then(|| (key("sundirection").map_or(Vec3::ZERO, forward), key("suncolor").unwrap_or(Vec3::ZERO)));
    let needs_world = sun.is_some() || map.spherelights.iter().any(|l| l.trace);
    let world = needs_world.then(|| World::light_world(map).ok()).flatten();
    let tree = map.visibility.light_tree(&map.planes);
    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            lights: map.spherelights.clone(),
            lists: map.spherelight_lists.clone(),
            tree,
            world,
            ambient,
            sun,
        })
    });
}
/// Forgets the map (menu scenes outside a map: every face is white).
pub fn clear() {
    STATE.with(|s| *s.borrow_mut() = None);
}

/// Where an entity sits for `FUN_004a3c40`: the model origin and axes plus the bounds centre and
/// the half-radius (`_DAT_01bb8480`) it samples around.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub origin: Vec3,
    pub rotation: Quat,
    pub center: Vec3,
    pub radius: f32,
}
struct DLight {
    position: Vec3,
    color: Vec3,
    radius: f32,
}
/// The entity's cube, plus the per-vertex dynamic lights when the frame has any.
pub struct Shading {
    cube: [Vec3; 6],
    dlights: Option<Vec<DLight>>,
    inverse: Quat,
}

fn normalize_color(c: Vec3) -> Vec3 {
    // FUN_004217a0 (NormalizeColor): divide by the largest channel, black stays black.
    let max = c.max_element();
    if max == 0. { Vec3::ZERO } else { c / max }
}

/// Builds the cube for one entity (`FUN_004a5ce0` ambient-cube branch). `fullbright` is r_fullbright.
pub fn shade(frame: &Frame, flags: u32, fullbright: bool, dynamic: &[Light]) -> Shading {
    let white = Vec3::splat(255.);
    let base = if flags & FLAG_MINLIGHT != 0 { Vec3::splat(32.) } else { Vec3::ZERO };
    let inverse = frame.rotation.inverse();
    let plain = |face: Vec3| Shading { cube: [face; 6], dlights: None, inverse };
    STATE.with(|state| {
        let state = state.borrow();
        let Some(state) = state.as_ref() else {
            return plain(white + base);
        };
        if fullbright || state.lights.is_empty() {
            return plain(white + base);
        }
        // FUN_004a58d0: up to four distinct leaves among the nine sample points.
        let mut leaves: Vec<usize> = Vec::new();
        for offset in SAMPLES {
            let Some(leaf) = leaf_at(&state.tree, frame.center + offset * frame.radius) else {
                continue;
            };
            if state.tree.areas.get(leaf).is_some_and(|a| *a != -1) && !leaves.contains(&leaf) && leaves.len() < 4 {
                leaves.push(leaf);
            }
        }
        if leaves.is_empty() {
            return plain(white + base);
        }
        // FUN_004a3e60: every face starts at the world ambient (plus minlight).
        let mut cube = [state.ambient + base; 6];
        // FUN_004a37a0: the sun, when the ray toward it ends on sky.
        if let Some((direction, color)) = state.sun {
            let lit = state.world.as_ref().is_some_and(|w| {
                let (_, sky) = w.light_ray(frame.center, frame.center + direction * 16384.);
                sky
            });
            if lit {
                let local = inverse * direction;
                for (i, face) in FACES.iter().enumerate() {
                    let d = local.dot(*face);
                    if d > 0. {
                        cube[i] += color * d;
                    }
                }
            }
        }
        // FUN_004a4180: the lights of those leaves, each once; a map without leaf lists uses all.
        let mut gathered: Vec<usize> = Vec::new();
        if state.lists.is_empty() {
            gathered.extend(0..state.lights.len());
        } else {
            for &leaf in &leaves {
                for &light in state.lists.get(leaf).map_or(&[][..], |l| l.as_slice()) {
                    if !gathered.contains(&(light as usize)) {
                        gathered.push(light as usize);
                    }
                }
            }
        }
        // FUN_004a5ac0: with any dynamic light in the frame the vertices light themselves; the
        // lights within reach of the bounds are the ones they read.
        let dlights = (!dynamic.is_empty()).then(|| {
            dynamic
                .iter()
                .filter(|l| l.position.distance(frame.center) <= l.radius + frame.radius)
                .take(32)
                .map(|l| DLight { position: l.position, color: l.color, radius: l.radius })
                .collect::<Vec<_>>()
        });
        for &index in &gathered {
            static_light(&mut cube, frame, flags, state, &state.lights[index], inverse);
        }
        if dlights.is_none() {
            // FUN_004a4c70: no channel of a face may exceed 255; the face keeps its hue.
            for face in &mut cube {
                if face.max_element() > 255. {
                    *face = normalize_color(*face) * 255.;
                }
            }
        }
        if (30. ..40.).contains(&frame.radius) {
            DEBUG.with(|d| {
                *d.borrow_mut() = format!(
                    "cube r{:.1} c({:.0},{:.0},{:.0}) dl{} {}",
                    frame.radius, frame.center.x, frame.center.y, frame.center.z,
                    dlights.as_ref().map_or(0, Vec::len),
                    cube.iter().map(|f| format!("{:.0},{:.0},{:.0}", f.x, f.y, f.z)).collect::<Vec<_>>().join(" | ")
                )
            });
        }
        Shading { cube, dlights, inverse }
    })
}

/// `FUN_004a48d0` for one spherelight.
fn static_light(cube: &mut [Vec3; 6], frame: &Frame, flags: u32, state: &State, light: &SphereLight, inverse: Quat) {
    let invisible = flags & FLAG_INVISIBLE != 0;
    let s = light.intensity;
    // Positive lights light normal entities; negative ones only entities with 0x8000000.
    if (s > 0. && invisible) || (s < 0. && !invisible) {
        return;
    }
    if light.trace {
        let Some(world) = &state.world else {
            return;
        };
        if world.light_ray(frame.center, light.origin).0 < 1. {
            return;
        }
    }
    if light.plane {
        plane_light(cube, frame, light, inverse);
        return;
    }
    let to_light = inverse * (light.origin - frame.center);
    let inv = 1. / to_light.length();
    let mut f = s.abs() * 30000. * inv * inv;
    if f < 1. {
        return;
    }
    if light.cap != 0. && light.cap < f {
        f = light.cap;
    }
    for (i, face) in FACES.iter().enumerate() {
        let toward = (to_light + frame.radius * *face).normalize_or_zero();
        let d = toward.dot(*face);
        if d >= 0. {
            cube[i] += light.color * (d * f);
        }
    }
}

/// `FUN_004a43e0`: a light that is a disc on a plane.
fn plane_light(cube: &mut [Vec3; 6], frame: &Frame, light: &SphereLight, inverse: Quat) {
    let n = light.normal;
    let (position, slope) = if light.extent >= 0. {
        (light.origin, light.extent)
    } else {
        let t = light.origin.dot(n) - frame.center.dot(n);
        let projected = frame.center + n * t;
        let mut d = projected - light.origin;
        if light.extent * light.extent < d.length_squared() {
            d *= -light.extent / d.length();
        }
        (light.origin + d, 1.25)
    };
    let v = inverse * (position - frame.center);
    let inv = 1. / v.length();
    let f = light.intensity * 30000. * inv * inv;
    if f < 1. {
        return;
    }
    let local_n = inverse * n;
    let depth = -local_n.dot(v);
    if -frame.radius > depth {
        return;
    }
    for (i, face) in FACES.iter().enumerate() {
        if -face.dot(local_n) < 0. || depth < 0. {
            continue;
        }
        let across = (v + local_n * depth).length();
        let reach = depth * slope;
        if !(reach > across) {
            continue;
        }
        let soft = if reach - 32. < across { (reach - across) * 0.03125 } else { 1. };
        let weight = -local_n.dot(*face) * f * soft;
        if weight > 0. {
            cube[i] += light.color * weight;
        }
    }
}

impl Shading {
    /// The colour bytes for one vertex (`FUN_004a5400` without dynamic lights, `FUN_004a4fb0` with).
    pub fn vertex(&self, position: Vec3, normal: Vec3) -> [u8; 3] {
        let mut local = self.inverse * normal;
        // EXPERIMENT (not from alice.exe, which does not renormalise): skinned normals that two
        // bones blend down to a few tenths of a unit (the lip corners) are restored to unit length,
        // otherwise those vertices go dark and read as a smile.
        let length = local.length();
        if length > 1e-4 && length < 1. {
            local /= length;
        }
        let weight = local.abs();
        let face = |axis: usize| 2 * axis + usize::from(local[axis] < 0.);
        let mut c = self.cube[face(0)] * weight.x + self.cube[face(1)] * weight.y + self.cube[face(2)] * weight.z;
        c = c.min(Vec3::splat(255.));
        let Some(dlights) = &self.dlights else {
            let byte = |v: f32| v.round().clamp(0., 255.) as u8;
            return [byte(c.x), byte(c.y), byte(c.z)];
        };
        // FUN_004a4fb0: truncated bytes, each light adds colour * radius * 30000 * cos / d^2.
        let mut rgb = c.floor();
        for light in dlights {
            let d = light.position - position;
            let dot = d.dot(normal);
            if dot >= 0. {
                let inv = 1. / d.length();
                let f = light.radius * 30000. * inv * inv * inv * dot;
                rgb = (rgb + light.color * f).floor();
            }
        }
        if rgb.max_element() > 255. {
            rgb = (rgb * (255. / rgb.max_element())).floor();
        }
        [rgb.x as u8, rgb.y as u8, rgb.z as u8]
    }
}
