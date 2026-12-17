//! Alice's poisoned-view effect. fgamex86 Entity::Damage runs the `DrugFade` thread
//! (scripts/utils.scr) when a Player takes MOD poison (index 0x33): a black blink, `drugview 1`
//! (view flag 0x8000 at FUN_10082b20 warps the FOV), the `textures/special/drugfade` overlay and,
//! four seconds later, `drugview 0` with a short black reveal. It cannot restart while active.
use crate::{assets::Assets, texture};
use anyhow::Result;
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation, PipelineParams};
use macroquad::prelude::*;

// Engine overlay quad (alice.exe FUN_0045a3c0, fade style 2) draws the `drugfade` shader
// (special.shader): layer 1 blendfunc GL_DST_COLOR GL_SRC_COLOR, i.e. 2*src*dst, with
// tcMod turb sin 0.1 0.05 0.1 0.08 and tcMod rotate 8; layer 2 `drugfade2` blendfunc GL_ZERO
// GL_SRC_ALPHA, i.e. dst*alpha (the vignette).
const VERTEX: &str = "#version 100
attribute vec3 position; attribute vec2 texcoord; attribute vec4 color0;
varying lowp vec2 uv; varying lowp vec4 color;
uniform mat4 Model; uniform mat4 Projection;
void main() { gl_Position = Projection * Model * vec4(position, 1); color = color0 / 255.0; uv = texcoord; }";
const SWIRL: &str = "#version 100
precision lowp float; varying vec2 uv; varying vec4 color; uniform sampler2D Texture; uniform vec2 Shift;
void main() { vec3 t = texture2D(Texture, uv + Shift).rgb; gl_FragColor = vec4(t * color.rgb, 1.0); }";
const VIGNETTE: &str = "#version 100
precision lowp float; varying vec2 uv; varying vec4 color; uniform sampler2D Texture;
void main() { float a = texture2D(Texture, uv).a; gl_FragColor = vec4(1.0, 1.0, 1.0, a * color.a); }";

const BLINK: f32 = 0.15; // cam_fadeout 0.15 black
const ON: f32 = 0.1; // wait 0.1, drugview 1, cam_fadein 0.6
const REVEAL: f32 = 0.6;
const BUILD: f32 = 0.6; // wait 0.5 more, cam_fadeout 10
const OFF: f32 = 4.6; // wait 4, drugview 0, cam_fadein 0.2
const END: f32 = 4.8;

#[derive(Default)]
pub struct DrugView {
    time: Option<f32>,
    swirl: Option<Texture2D>,
    vignette: Option<Texture2D>,
    swirl_material: Option<Material>,
    vignette_material: Option<Material>,
}
fn overlay_material(fragment: &str, uniforms: Vec<UniformDesc>, blend: BlendState) -> Option<Material> {
    load_material(
        ShaderSource::Glsl { vertex: VERTEX, fragment },
        MaterialParams {
            uniforms,
            pipeline_params: PipelineParams { color_blend: Some(blend), ..Default::default() },
            ..Default::default()
        },
    )
    .ok()
}
impl DrugView {
    /// The shipped textures are `.ftx` (128x128 RGBA) inside the paks; there is no extensionless name.
    fn texture(assets: &mut Assets, base: &str) -> Option<Texture2D> {
        [".ftx", ".tga", ".png"].iter().find_map(|ext| crate::ui::load_texture(assets, &format!("{base}{ext}")).ok())
    }
    /// The swirl shader is not clampmap: turb/rotate pull in texels past the edge, so it repeats.
    fn repeat(texture: Option<Texture2D>) -> Option<Texture2D> {
        if let Some(t) = &texture {
            unsafe { get_internal_gl() }.quad_context.texture_set_wrap(
                t.raw_miniquad_id(),
                macroquad::miniquad::TextureWrap::Repeat,
                macroquad::miniquad::TextureWrap::Repeat,
            );
        }
        texture
    }
    pub fn load(assets: &mut Assets) -> Result<Self> {
        Ok(Self {
            time: None,
            swirl: Self::repeat(Self::texture(assets, "textures/special/drugfade")),
            vignette: Self::texture(assets, "textures/special/drugfade2"),
            swirl_material: overlay_material(
                SWIRL,
                vec![UniformDesc::new("Shift", UniformType::Float2)],
                BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::DestinationColor),
                    BlendFactor::Value(BlendValue::SourceColor),
                ),
            ),
            vignette_material: overlay_material(
                VIGNETTE,
                vec![],
                BlendState::new(
                    Equation::Add,
                    BlendFactor::Zero,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                ),
            ),
        })
    }
    /// `fadeisactive() == 0` gates the thread, so a hit during the effect does nothing.
    pub fn start(&mut self) {
        if self.time.is_none() {
            self.time = Some(0.);
        }
    }
    pub fn update(&mut self, dt: f32) {
        if let Some(t) = &mut self.time {
            *t += dt;
            if *t >= END {
                self.time = None;
            }
        }
    }
    pub fn clear(&mut self) {
        self.time = None;
    }
    pub fn active(&self) -> bool {
        self.time.is_some()
    }
    fn drug_on(t: f32) -> bool {
        (ON..OFF).contains(&t)
    }
    /// Strength of the drugfade overlay: faded out over 0.6 s, then built up over the next 10 s.
    fn strength(t: f32) -> f32 {
        if t < ON || t >= OFF {
            0.
        } else if t < BUILD {
            1. - ((t - ON) / REVEAL).min(1.)
        } else {
            (t - BUILD) / 10.
        }
    }
    /// Black cover alpha: the opening blink and the closing reveal.
    pub fn black(&self) -> f32 {
        match self.time {
            Some(t) if t < ON => t / BLINK,
            Some(t) if t >= OFF => 1. - (t - OFF) / (END - OFF),
            _ => 0.,
        }
    }
    /// Native warp (cgamex86 FUN_30026710, ps flag 0x8000): with a = 2*pi*0.23*t, fov_x += 18*sin(a)
    /// and fov_y -= 21*sin(a/2) (degrees). Returns the vertical fov (radians) for `base`; the
    /// horizontal term cannot be expressed through the vertical-fov camera and is omitted.
    pub fn fovy(&self, base: f32) -> f32 {
        match self.time {
            Some(t) if Self::drug_on(t) => {
                let a = std::f32::consts::TAU * 0.23 * t;
                base - (21. * (a * 0.5).sin()).to_radians()
            }
            _ => base,
        }
    }
    pub fn draw(&self) {
        let Some(t) = self.time else { return };
        let (w, h) = (screen_width(), screen_height());
        let a = Self::strength(t);
        if a > 0. {
            let a = a.min(1.);
            // Measured against the original: the overlay is darkest while the fade value is high (right
            // after the blink) and lightens as it falls, so the layers are driven by 1 - a.
            let k = 1. - a;
            let tint = Color::new(k, k, k, k);
            if let (Some(tex), Some(m)) = (&self.swirl, &self.swirl_material) {
                // tcMod turb sin base .1 amp .05 phase .1 freq .08, then rotate 8 deg/s; stretched
                // past the screen so the corners stay covered.
                let shift = 0.1 + 0.05 * ((0.1 + 0.08 * t) * std::f32::consts::TAU).sin();
                m.set_uniform("Shift", vec2(shift, shift));
                gl_use_material(m);
                let side = w.hypot(h);
                draw_texture_ex(
                    tex,
                    w / 2. - side / 2.,
                    h / 2. - side / 2.,
                    tint,
                    DrawTextureParams {
                        dest_size: Some(vec2(side, side)),
                        rotation: (8. * t).to_radians(),
                        ..Default::default()
                    },
                );
                gl_use_default_material();
            }
            if let (Some(tex), Some(m)) = (&self.vignette, &self.vignette_material) {
                gl_use_material(m);
                draw_texture_ex(
                    tex,
                    0.,
                    0.,
                    tint,
                    DrawTextureParams { dest_size: Some(vec2(w, h)), ..Default::default() },
                );
                gl_use_default_material();
            }
        }
        let black = self.black();
        if black > 0. {
            draw_rectangle(0., 0., w, h, Color::new(0., 0., 0., black));
        }
    }
}
