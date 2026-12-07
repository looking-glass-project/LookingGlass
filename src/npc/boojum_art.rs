//! The Boojum's `death_effect` emitter (c_boojum.tik): fire9 sprites from tag_emitter_neck,
//! switched on at frame 1 of death_part01 / death_part02 and left running.
use super::*;
use crate::{boojum::Boojum, clockwork::Rig};

pub(super) struct Art {
    effect: Option<crate::particles::Attached>,
    clip: &'static str,
}
impl Art {
    pub fn new(effect: Option<&crate::particles::Attached>) -> Self {
        Self {
            effect: effect.map(|e| e.fork()),
            clip: "",
        }
    }
    pub fn fire(&mut self, b: &Boojum, data: &Data, camera: Vec3, atmosphere: &Atmosphere) {
        let Some(effect) = &mut self.effect else {
            return;
        };
        let timing = resident::boo_timing(data);
        let (clip, time, looping) = b.clip(timing);
        if self.clip != clip {
            // A new clip starts a fresh birth history; the emitter is switched on again at frame 1.
            *effect = effect.fork();
            self.clip = clip;
        }
        if b.health > 0. || b.frozen || !matches!(clip, "death_part01" | "death_part02") {
            return;
        }
        let transform = Transform {
            translation: b.feet,
            rotation: b.rotation(),
        };
        let animation = &data.clips[clip];
        let scale = 1. - ((b.time - timing.death) / 1.4).clamp(0., 1.);
        effect.draw(
            time,
            scale,
            |at, tag| {
                if let Some(tag) = tag {
                    let at = if looping { at.rem_euclid(animation.duration()) } else { at };
                    let local = data.tag(clip, at, tag);
                    Transform {
                        translation: transform.point(local.translation),
                        rotation: transform.rotation * local.rotation,
                    }
                } else {
                    transform
                }
            },
            |name, at, default| {
                data.events
                    .visual(clip, at, animation.duration(), animation.frame_time, looping)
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
