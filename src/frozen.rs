//! Original iceblock secondary shaders, shared across actors and the water shell.
use crate::{assets::Assets, render_fx, texture};
use anyhow::{Context, Result};
use macroquad::prelude::*;
use std::{collections::BTreeMap, rc::Rc};
pub(crate) struct Art {
    textures: [Texture2D; 2],
    _surfaces: [Rc<render_fx::Surface>; 2],
}
thread_local! { static CACHE: std::cell::RefCell<std::rc::Weak<Art>> = Default::default(); }
impl Art {
    pub fn load(
        a: &mut Assets,
        specs: &BTreeMap<String, texture::MaterialSpec>,
    ) -> Result<Rc<Self>> {
        if let Some(a) = CACHE.with(|c| c.borrow().upgrade()) {
            return Ok(a);
        }
        let mut textures = vec![];
        let mut surfaces = vec![];
        for name in ["powerups/iceblock1", "powerups/iceblock2"] {
            let path = texture::resolve(a, name, specs)
                .with_context(|| format!("Missing frozen shader {name}"))?;
            let im = texture::decode(a, &path)?;
            let tex = Texture2D::from_rgba8(im.width, im.height, &im.pixels);
            tex.set_filter(FilterMode::Linear);
            surfaces.push(render_fx::register(a, &tex, &[name.into()], specs)?);
            textures.push(tex);
        }
        let a = Rc::new(Self {
            textures: textures.try_into().ok().unwrap(),
            _surfaces: surfaces.try_into().ok().unwrap(),
        });
        CACHE.with(|c| *c.borrow_mut() = Rc::downgrade(&a));
        Ok(a)
    }
    pub fn draw(&self, mesh: &Mesh) {
        self.draw_shell(mesh, None);
    }

    pub fn draw_shell(&self, mesh: &Mesh, radius: Option<f32>) {
        for (i, tex) in self.textures.iter().enumerate() {
            let mut m = render_fx::copy_mesh(mesh);
            m.texture = Some(tex.clone());
            for v in &mut m.vertices {
                let n = v.normal.truncate().normalize_or_zero();
                // iceblock2's static bulge (width 10, height 10, speed 0) unless fitted.
                v.position += n * offset(i, v.uv.x, radius);
                // cg_freezetype defaults to 2 (cgamex86 0x3001d400): iceblock1 with
                // entity RGB 255 and iceblock2 with entity RGB 80 (0x30020150).
                let rgb = if i == 1 { 80 } else { 255 };
                v.color = [rgb, rgb, rgb, 255];
            }
            render_fx::skin(&m);
        }
    }
}

fn offset(layer: usize, u: f32, radius: Option<f32>) -> f32 {
    // A signed ten-unit displacement can invert a small surface and split
    // duplicate vertices at UV seams. Fit both shells to the fading body.
    if let Some(r) = radius {
        return r * if layer == 0 { 0.0125 } else { 0.06 };
    }
    if layer == 0 {
        0.2
    } else {
        (u * 10.).sin() * 10.
    }
}

#[test]
fn fitted_shell_is_seam_free_and_shrinks_with_the_body() {
    for r in [16., 4., 0.01, 0.] {
        let inner = offset(0, 0., Some(r));
        let outer = offset(1, 0., Some(r));
        assert!(inner >= 0. && inner <= outer && outer <= r * 0.1);
        assert_eq!(outer, offset(1, 1., Some(r)));
    }
}
