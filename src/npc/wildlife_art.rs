//! Per-actor emitter history; no shared-model clocks or render-driven damage.
use super::*;
use crate::{
    clockwork::Rig,
    wildlife::{Creature, Phase},
};
// A single batch of alternating links, built only while the simulation
// reports an unobstructed connection. No extra network or asset data.
fn draw_tether(from: Vec3, to: Vec3, camera: Vec3) {
    let Some(axis) = (to - from).try_normalize() else { return };
    let side = axis.cross(camera - from).try_normalize()
        .unwrap_or_else(|| axis.any_orthonormal_vector());
    let count = (from.distance(to) / 12.).ceil().clamp(1., 64.) as usize;
    let step = (to - from) / count as f32;
    let mut mesh = Mesh { vertices: Vec::with_capacity(count * 16),
        indices: Vec::with_capacity(count * 48), texture: None };
    for i in 0..count {
        let at = from + step * (i as f32 + 0.5);
        let width = if i % 2 == 0 { 3.2 } else { 1.8 };
        let base = mesh.vertices.len() as u16;
        for j in 0..8u16 {
            let (s, c) = (j as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let edge = step * (c * 0.65) + side * (s * width);
            let color = if s > 0. { Color::new(0.8, 0.94, 1., 1.) }
                else { Color::new(0.28, 0.52, 0.68, 1.) };
            for p in [at + edge, at + edge * 0.48] {
                mesh.vertices.push(Vertex::new(p.x, p.y, p.z, 0., 0., color));
            }
            let a = base + j * 2;
            let b = base + (j + 1) % 8 * 2;
            mesh.indices.extend([a, b, a + 1, b, b + 1, a + 1]);
        }
    }
    draw_mesh(&mesh);
}

pub(super) struct Art {
    effect: Option<crate::particles::Attached>,
    templates: BTreeMap<String, crate::particles::Attached>,
    attachments: BTreeMap<String, crate::particles::Attached>,
    phase: Option<Phase>,
    time: f32,
}
impl Art {
    pub fn new(model: &Model) -> Self {
        // The spider's poison_spit uses `randvel`/`velocity` relative to tag_mouth; read as world
        // axes it fired straight up instead of along the mouth.
        let mut effect = model.own_effect.as_ref().map(|t| t.fork());
        if let Some(e) = &mut effect {
            e.orient_velocity("poison_spit");
        }
        Self {
            effect,
            templates: model
                .effects
                .iter()
                .map(|(n, e)| (n.clone(), e.fork()))
                .collect(),
            attachments: BTreeMap::new(),
            phase: None,
            time: 0.,
        }
    }
    pub fn draw(&mut self, g: &Creature, model: &Model, camera: Vec3, atmosphere: &Atmosphere, beams: &attack_fx::Art) {
        let data = &model.data;
        if let Some(anchor) = g.web {
            gl_use_default_material();
            draw_line_3d(g.target(0).center, anchor, Color::new(0.8, 0.8, 0.8, 0.6));
        }
        for chain in &g.chains {
            beams.ice_chain(chain.from, chain.tip, camera, g.time);
        }
        if let Some(end) = g.beam {
            gl_use_default_material();
            let from = if g.kind.jabber() {
                g.feet
                    + Quat::from_rotation_z(g.yaw)
                        * data.tag(g.clip(), g.time, "tag_beam").translation
                        * g.scale
            } else if g.kind == crate::wildlife::Kind::Phantom {
                g.feet
                    + Quat::from_rotation_z(g.yaw)
                        * data.tag(g.clip(), g.time, "tag_head4").translation
                        * g.scale
            } else {
                g.target(0).center
            };
            if g.kind == crate::wildlife::Kind::Phantom {
                beams.mana_beam(from, end, camera, g.time, atmosphere);
            } else if g.kind.jabber() {
                beams.lightning(from, end, camera, (g.time-data.clips[g.clip()].frame_time).max(0.), 1000., false, atmosphere);
            } else {
                draw_tether(from, end, camera);
            }
        }
        // attack_claw: `5 swipeon textures/special/swipe_lightning tag_claw01 tag_claw02 0.3`,
        // `9 swipeoff` (c_jabberspawn.tik). The trail was never drawn.
        if g.kind.jabber() && g.clip() == "attack_claw" && !g.frozen {
            let frame = data.clips[g.clip()].frame_time;
            let point = |t: f32, tag: &str| {
                g.feet + Quat::from_rotation_z(g.yaw) * data.tag(g.clip(), t, tag).translation * g.scale
            };
            beams.swipe(
                "textures/special/swipe_lightning",
                |t| (point(t, "tag_claw01"), point(t, "tag_claw02")),
                g.time,
                5. * frame,
                9. * frame,
                0.3,
            );
        }
        if self.phase != Some(g.phase) || g.time < self.time {
            if let Some(effect) = &mut self.effect {
                *effect = effect.fork();
                effect.orient_velocity("poison_spit");
            }
            self.attachments.clear();
        }
        self.phase = Some(g.phase);
        self.time = g.time;
        if g.frozen || g.visual_scale(data) <= 0. {
            return;
        }
        let transform = Transform {
            translation: g.feet,
            rotation: Quat::from_rotation_z(g.yaw),
        };
        let clip = &data.clips[g.clip()];
        let visual = data.events.visual(
            g.clip(),
            g.time,
            clip.duration(),
            clip.frame_time,
            g.loops(),
        );
        self.attachments
            .retain(|tag, _| visual.attachments.contains_key(tag));
        for (tag, a) in visual.attachments.iter().take(8) {
            let Some(template) = self.templates.get(&a.model) else {
                continue;
            };
            let effect = self
                .attachments
                .entry(tag.clone())
                .or_insert_with(|| template.fork());
            let born = g.time - a.age;
            effect.draw(
                a.age,
                g.scale * a.scale,
                |at, child_tag| {
                    let local = data.tag(g.clip(), born + at, tag);
                    let mut pose = Transform {
                        translation: transform.point(local.translation * g.scale),
                        rotation: transform.rotation * local.rotation,
                    };
                    if let (Some(prop), Some(child_tag)) = (model.props.get(&a.model), child_tag) {
                        pose.translation = prop.point(pose, child_tag, g.scale * a.scale);
                    }
                    pose
                },
                |_, _, default| default,
                camera,
                atmosphere,
            );
        }
        let Some(effect) = &mut self.effect else {
            return;
        };
        effect.draw(
            g.time,
            g.scale,
            |at, tag| {
                if let Some(tag) = tag {
                    let local = data.tag(
                        g.clip(),
                        if g.loops() {
                            at.rem_euclid(clip.duration())
                        } else {
                            at
                        },
                        tag,
                    );
                    Transform {
                        translation: transform.point(local.translation * g.scale),
                        rotation: transform.rotation * local.rotation,
                    }
                } else {
                    transform
                }
            },
            |name, at, default| {
                data.events
                    .visual(g.clip(), at, clip.duration(), clip.frame_time, g.loops())
                    .emitters
                    .get(name)
                    .copied()
                    .unwrap_or(default)
            },
            camera,
            atmosphere,
        );
    }
}
