//! Bounded, local combat effects. Follow health and award changes on the
//! authoritative clock, without copying particle state into saves or packets.
use crate::{collision::World, inventory::Stats};
use macroquad::prelude::*;
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct Impacts {
    marks: Vec<Mark>,
    health: [Option<f32>; 2],
    seen: BTreeSet<usize>,
}

struct Mark {
    at: Vec3,
    normal: Vec3,
    age: f32,
    radius: f32,
}

impl Impacts {
    pub fn update(&mut self, world: &World, dt: f32, visit: &str, players: &[(&Stats, Vec3)]) {
        let first = self.health[0].is_none();
        for mark in &mut self.marks {
            mark.age += dt;
        }
        self.marks.retain(|m| m.age < 9.);
        for (slot, &(stats, feet)) in players.iter().enumerate().take(2) {
            if self.health[slot]
                .replace(stats.sanity())
                .is_some_and(|old| old > stats.sanity())
            {
                self.emit(world, feet, 7.);
            }
        }
        // Both partners receive the same defeat IDs. Only look at one roster
        // to avoid emitting twice, even if a partner has already collected.
        if let Some(loot) = players.first().and_then(|(s, _)| s.loot.get(visit)) {
            if self.seen.len() != loot.awarded.len() {
                if !first {
                    for d in loot.drops.iter().chain(loot.pending.iter().map(|(_, d)| d)) {
                        if !self.seen.contains(&d.id) {
                            self.emit(world, d.origin, 14.);
                        }
                    }
                }
                self.seen.clone_from(&loot.awarded);
            }
        }
    }

    fn emit(&mut self, world: &World, feet: Vec3, radius: f32) {
        let start = feet + Vec3::Z * 10.;
        let end = feet - Vec3::Z * 100.;
        let floor = world.sweep(start, end, Vec3::ZERO);
        if floor.start_solid || floor.fraction >= 1. || floor.normal.z < 0.65 {
            return;
        }
        let at = start.lerp(end, floor.fraction) + floor.normal * 0.2;
        if world.liquid_at(at) != 0 {
            return;
        }
        if self.marks.len() >= 32 {
            self.marks.remove(0);
        }
        self.marks.push(Mark {
            at,
            normal: floor.normal,
            age: 0.,
            radius,
        });
    }

    pub fn draw(&self, eye: Vec3) {
        if self.marks.is_empty() {
            return;
        }
        let mut mesh = Mesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            texture: None,
        };
        for m in &self.marks {
            if eye.distance_squared(m.at) > 1200. * 1200. {
                continue;
            }
            let x = m.normal.any_orthonormal_vector();
            let y = m.normal.cross(x);
            let fade = (9. - m.age).min(1.);
            let color = Color::new(0.39, 0.024, 0.035, fade * 0.86);
            let size = m.radius * (0.5 + m.age * 3.).min(1.);
            let base = mesh.vertices.len() as u16;
            let vertex = |p: Vec3| Vertex::new(p.x, p.y, p.z, 0., 0., color);
            mesh.vertices.push(vertex(m.at));
            for i in 0..16u16 {
                let a = std::f32::consts::TAU * i as f32 / 16.;
                let radial = x * a.cos() + y * a.sin();
                let r = size * (0.8 + 0.24 * (i as f32 * 8.7 + m.at.x).sin());
                mesh.vertices.push(vertex(m.at + radial * r));
                mesh.indices
                    .extend([base, base + 1 + i, base + 1 + (i + 1) % 16]);
            }
            for i in 0..7 {
                let a = i as f32 * 2.4 + m.at.y;
                let t = m.age;
                let z = 24. + (32. + 7. * i as f32) * t - 400. * t * t;
                if z <= 0. {
                    continue;
                }
                let p = m.at + m.normal * z + (x * a.cos() + y * a.sin()) * (t * 40.);
                let side = (eye - p).cross(m.normal).normalize_or_zero() * 0.85;
                let j = mesh.vertices.len() as u16;
                mesh.vertices.extend([
                    vertex(p - side),
                    vertex(p + side),
                    vertex(p + m.normal * 3.),
                ]);
                mesh.indices.extend([j, j + 1, j + 2]);
            }
        }
        if !mesh.indices.is_empty() {
            gl_use_default_material();
            draw_mesh(&mesh);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn joined_damage_is_local_to_the_hit_and_does_not_replay_on_restore() {
        let w = World::fixture(&[(vec3(-200., -200., -10.), vec3(200., 200., 0.))]);
        let mut fx = Impacts::default();
        let a = Stats::default();
        let mut b = Stats::default();
        let p = vec3(50., 0., 0.);
        fx.update(&w, 0., "visit", &[(&a, Vec3::ZERO), (&b, p)]);
        b.damage(10.);
        fx.update(&w, 0.1, "visit", &[(&a, Vec3::ZERO), (&b, p)]);
        fx.update(&w, 0., "visit", &[(&a, Vec3::ZERO), (&b, p)]);
        assert_eq!(fx.marks.len(), 1);
        assert_eq!(fx.marks[0].at.x, p.x);
        fx.update(&w, 10., "visit", &[(&a, Vec3::ZERO), (&b, p)]);
        assert!(fx.marks.is_empty());
        let mut restored = Impacts::default();
        restored.update(&w, 0., "visit", &[(&a, Vec3::ZERO), (&b, p)]);
        assert!(restored.marks.is_empty());
    }
}
