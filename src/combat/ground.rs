//! Supported movement for broad, ground-bound combatants.
use super::*;

/// The collision box rides on its highest corner. The low side can span
/// multiple treads even though each individual step is small. Keep the
/// original limit on vertical movement and require ground at every corner.
pub(crate) fn walk(world: &World, feet: Vec3, delta: Vec3, half: Vec3) -> Vec3 {
    let depth = (2. * half.x.max(half.y) + 2.).clamp(18., 66.);
    super::step_supported(world, feet, delta, half, 0, depth)
}

pub(crate) struct Body<'a> {
    pub feet: &'a mut Vec3,
    pub half: Vec3,
}

impl Body<'_> {
    fn push(&mut self, world: &World, direction: Vec3, distance: f32) -> f32 {
        let next = walk(world, *self.feet, direction * distance, self.half);
        let moved = (next - *self.feet).dot(direction);
        if moved > 0. {
            *self.feet = next;
        }
        moved.max(0.)
    }
}

/// Resolve crowded groups in stable roster order. Short, supported moves
/// avoid teleporting coincident spawns or pushing a neighbour off a cliff.
pub(crate) fn separate(world: &World, bodies: &mut [Body<'_>], dt: f32) {
    if bodies.len() < 2 || !dt.is_finite() || dt <= 0. {
        return;
    }
    let limit = 240. * dt.min(1. / 30.);
    for i in 1..bodies.len() {
        let (before, after) = bodies.split_at_mut(i);
        let a = &mut after[0];
        for b in before {
            let delta = *a.feet - *b.feet;
            let span = a.half.x + b.half.x;
            if delta.z >= b.half.z * 2.
                || -delta.z >= a.half.z * 2.
                || delta.truncate().length_squared() >= span * span
            {
                continue;
            }
            let distance = delta.truncate().length();
            let dir = if distance > 0.001 {
                delta.with_z(0.) / distance
            } else {
                Vec3::X
            };
            let overlap = (span - distance).min(limit);
            let first = a.push(world, dir, overlap * 0.5);
            let second = b.push(world, -dir, overlap - first);
            if first > 0. && second < overlap * 0.5 {
                a.push(world, dir, overlap - first - second);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_body_walks_both_ways_on_stairs_but_stops_at_the_drop() {
        let stairs = (0..10)
            .map(|i| {
                let x = i as f32 * 24.;
                (vec3(x, -100., -200.), vec3(x + 24., 100., -12. * i as f32))
            })
            .collect::<Vec<_>>();
        let world = World::fixture(&stairs);
        let half = vec3(32., 32., 40.);
        let mut feet = vec3(34., 0., 0.1);
        for _ in 0..260 {
            feet = walk(&world, feet, Vec3::X, half);
        }
        assert!((205. ..211.).contains(&feet.x) && feet.z < -70., "{feet:?}");
        for _ in 0..260 {
            feet = walk(&world, feet, -Vec3::X, half);
        }
        assert!(
            (30. ..34.).contains(&feet.x) && feet.z.abs() < 0.2,
            "{feet:?}"
        );
    }

    #[test]
    fn coincident_bodies_separate_without_crossing_walls_or_moving_other_floors() {
        let world = World::fixture(&[
            (vec3(-100., -100., -20.), vec3(200., 100., 0.)),
            (vec3(-35., -100., 0.), vec3(-25., 100., 100.)),
        ]);
        let mut feet = [Vec3::Z * 0.1, Vec3::Z * 0.1, Vec3::Z * 100.];
        for _ in 0..60 {
            let mut bodies = feet.each_mut().map(|feet| Body {
                feet,
                half: vec3(24., 24., 40.),
            });
            separate(&world, &mut bodies, 1. / 120.);
        }
        assert!(
            feet[0].x >= -1. && feet[1].x - feet[0].x >= 47.99,
            "{feet:?}"
        );
        assert_eq!(feet[2], Vec3::Z * 100.);
    }
}
