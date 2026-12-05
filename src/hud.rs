//! Compact HUD using the user's original meter and weapon artwork.
use crate::{
    assets::Assets,
    inventory::{Catalog, Pickup, PickupKind, Stats, WEAPONS},
    texture,
};
use anyhow::Result;
use macroquad::prelude::*;

const METER_SCALE: f32 = 0.78;

/// Encounter progress, drawn after returning to the screen-space camera.
pub fn boss_meter(ui: &crate::ui::Ui, label: &str, remaining: f32) {
    let s = crate::ui::overlay_scale();
    let w = (280. * s).min((screen_width() - 64. * s).max(1.));
    let x = (screen_width() - w) * 0.5;
    ui.dialog(Rect::new(x - 22. * s, 12. * s, w + 44. * s, 48. * s));
    ui.fit_label(label, x, 30. * s, 18. * s, w, WHITE);
    draw_rectangle(x, 39. * s, w, 7. * s, Color::new(0.12, 0.04, 0.05, 0.9));
    draw_rectangle(
        x,
        39. * s,
        w * remaining.clamp(0., 1.),
        7. * s,
        Color::new(0.65, 0.16, 0.21, 0.9),
    );
}

pub fn air(breath: &crate::water::Breath, ui: &crate::ui::Ui) {
    let text = format!("Air  {:.0}", breath.remaining().ceil());
    ui.toast(&text, screen_height() - 76.);
}

thread_local! {
    static FXCOUNT: std::cell::Cell<(usize, usize, usize)> = const { std::cell::Cell::new((0, 0, 0)) };
    static FXTIME: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([0.; 3]) };
    static PERF: std::cell::Cell<(f32, usize, usize)> = const { std::cell::Cell::new((0., 0, 0)) };
    static SPLIT: std::cell::Cell<[f32; 5]> = const { std::cell::Cell::new([0.; 5]) };
    static LOOP: std::cell::Cell<[f32; 11]> = const { std::cell::Cell::new([0.; 11]) };
    static ICE: std::cell::Cell<(bool, bool, f32)> = const { std::cell::Cell::new((false, false, 0.)) };
    static ACTORS: std::cell::Cell<[f32; 7]> = const { std::cell::Cell::new([0.; 7]) };
    /// Smoothed milliseconds of the finer `pre_*` / `fxr_*` spans (predraw and effect-run breakdown).
    static EXTRA: std::cell::RefCell<std::collections::BTreeMap<&'static str, f32>> = std::cell::RefCell::default();
}
/// Where the frame's CPU time went (world draw, actors, effects, lighting, everything else).
pub fn set_split(cpu_ms: f32, spans: &std::collections::BTreeMap<&'static str, f64>) {
    let get = |names: &[&str]| names.iter().map(|n| spans.get(n).copied().unwrap_or(0.) as f32).sum::<f32>();
    let mut v = [
        get(&["world_draw"]),
        get(&["npcs", "movers"]),
        get(&["particles", "scene_particles_etc", "level_art_draw", "level_art_effects"]),
        get(&["lighting_select", "figure_shadows"]),
        0.,
    ];
    v[4] = (cpu_ms - v[..4].iter().sum::<f32>()).max(0.);
    let names = [
        "loop_input", "loop_story", "loop_player", "loop_encounters", "loop_npc_glue", "loop_weapons",
        "loop_camera_audio", "loop_pre_draw", "loop_scene_draw", "loop_actors_draw", "loop_ui",
    ];
    let l: [f32; 11] = std::array::from_fn(|i| spans.get(names[i]).copied().unwrap_or(0.) as f32);
    LOOP.with(|p| {
        let old = p.get();
        p.set(std::array::from_fn(|i| old[i] * 0.9 + l[i] * 0.1));
    });
    let parts = ["a_alice", "a_ashadow", "a_npcs", "a_blood", "a_power", "level_art_draw", "fx_finish"];
    FXTIME.with(|p| {
        let old = p.get();
        let now = [spans.get("fx_sort"), spans.get("fx_runs"), spans.get("fx_flush")].map(|v| v.copied().unwrap_or(0.) as f32);
        p.set(std::array::from_fn(|i| old[i] * 0.9 + now[i] * 0.1));
    });
    EXTRA.with(|e| {
        let mut e = e.borrow_mut();
        for (name, ms) in spans.iter().filter(|(n, _)| n.starts_with("pre_") || n.starts_with("fxr_") || *n == &"lighting_select") {
            let old = e.get(name).copied().unwrap_or(0.);
            e.insert(name, old * 0.9 + *ms as f32 * 0.1);
        }
    });
    ACTORS.with(|p| {
        let old = p.get();
        p.set(std::array::from_fn(|i| old[i] * 0.9 + spans.get(parts[i]).copied().unwrap_or(0.) as f32 * 0.1));
    });
    SPLIT.with(|p| {
        let old = p.get();
        p.set(std::array::from_fn(|i| old[i] * 0.9 + v[i] * 0.1));
    });
}
/// Debug row: whether Alice's floor is slick, whether she is grounded, and her horizontal speed.
pub fn set_ice_debug(on_ice: bool, grounded: bool, speed: f32) {
    ICE.with(|c| c.set((on_ice, grounded, speed)));
}
/// Effect triangles and groups queued for this frame's depth-sorted flush.
pub fn set_fx(triangles: usize, groups: usize, runs: usize) {
    FXCOUNT.with(|c| c.set((triangles, groups, runs)));
}
/// CPU milliseconds spent building the last frame, with its draw-pass and animated-vertex counts.
pub fn set_perf(cpu_ms: f32, draws: usize, verts: usize) {
    PERF.with(|p| {
        let (old, ..) = p.get();
        p.set((old * 0.9 + cpu_ms * 0.1, draws, verts));
    });
}
pub struct Hud {
    pub ui: std::rc::Rc<crate::ui::Ui>,
    meters: [Texture2D; 2],
    icons: Vec<Texture2D>,
    /// Demon Dice foldout images for owning two and three dice.
    dice_icons: [Texture2D; 2],
    power_icons: [Texture2D; 3],
    pickup_models: std::cell::RefCell<Vec<crate::weapons::Prop>>,
    foldout: crate::tan::Model,
    bar: crate::tan::Model,
    riser: crate::tan::Model,
    back: crate::tan::Model,
    back_texture: Texture2D,
    liquids: [Texture2D; 2],
    pub message: String,
    remaining: f32,
}
fn load(assets: &mut Assets, path: &str) -> Result<Texture2D> {
    let image = texture::decode(assets, path)?;
    let t = Texture2D::from_rgba8(image.width, image.height, &image.pixels);
    t.set_filter(FilterMode::Linear);
    Ok(t)
}
impl Hud {
    pub fn load(assets: &mut Assets) -> Result<Self> {
        let specs = texture::read_materials(assets)?;
        let pickup_models = WEAPONS
            .iter()
            .map(|(id, _)| crate::weapons::Prop::load(assets, &format!("w_{id}"), &specs))
            .collect::<Result<Vec<_>>>()?;
        let meters = [
            load(assets, "models/ui/pieces/main/health.ftx")?,
            load(assets, "models/ui/pieces/main/skin01.ftx")?,
        ];
        let mut icons = Vec::new();
        for (id, _) in WEAPONS {
            icons.push(load(
                assets,
                &format!(
                    "models/ui/{}.ftx",
                    if id == "demondice" { "dice1" } else { id }
                ),
            )?);
        }
        let dice_icons = [
            load(assets, "models/ui/dice2.ftx")?,
            load(assets, "models/ui/dice3.ftx")?,
        ];
        Ok(Self {
            dice_icons,
            pickup_models: std::cell::RefCell::new(pickup_models),
            ui: crate::ui::Ui::load(assets)?,
            meters,
            icons,
            power_icons: [
                load(assets, "models/ui/ragebox.ftx")?,
                load(assets, "models/ui/tea.ftx")?,
                load(assets, "models/ui/glass.ftx")?,
            ],
            foldout: crate::tan::Model::parse(&assets.read("models/ui/hud/foldout/folding.tan")?)?,
            bar: crate::tan::Model::parse(&assets.read("models/ui/hud/bar/notmoving.tan")?)?,
            riser: crate::tan::Model::parse(&assets.read("models/ui/hud/riser/rising.tan")?)?,
            back: crate::tan::Model::parse(&assets.read("models/ui/hud/back/notmoving.tan")?)?,
            back_texture: load(assets, "models/ui/pieces/main/skin_back01.ftx")?,
            liquids: [
                load(assets, "models/ui/pieces/main/skin_health02.ftx")?,
                load(assets, "models/ui/pieces/main/skin_mana01.ftx")?,
            ],
            message: String::new(),
            remaining: 0.,
        })
    }
    pub fn announce(&mut self, text: impl Into<String>) {
        self.message = text.into();
        self.remaining = (2.5 + self.message.chars().count() as f32 * 0.035).clamp(3.5, 8.);
    }
    pub fn update(&mut self, dt: f32) {
        self.remaining = (self.remaining - dt.max(0.)).max(0.);
    }
    pub fn selected(&mut self, stats: &Stats) {
        if let Some(selected) = stats.equipped() {
            self.announce(WEAPONS[selected].1);
        }
    }
    pub fn draw_notice(&self) {
        if self.remaining > 0. && !self.message.is_empty() {
            // Leave the top-center encounter meter unobstructed.
            self.ui.toast(&self.message, 80. * crate::ui::overlay_scale());
        }
    }
    fn icon(&self, index: usize, copies: u8, r: Rect, color: Color) {
        // Native hud_foldout_dice1/2/3: the Demon Dice image follows how many dice Alice owns.
        let texture = match (WEAPONS[index].0, copies) {
            ("demondice", 2) => &self.dice_icons[0],
            ("demondice", 3..) => &self.dice_icons[1],
            _ => &self.icons[index],
        };
        self.foldout_icon(texture, r, false, color);
    }
    fn foldout_icon(&self, texture: &Texture2D, r: Rect, mirror: bool, color: Color) {
        let points = &self.foldout.surfaces[0].frames[0];
        let (min, max) = bounds(points);
        let scale = (r.w / (max.x - min.x)).min(r.h / (max.y - min.y));
        let base = vec2(
            r.x + (r.w - (max.x - min.x) * scale) * 0.5,
            r.y + (r.h - (max.y - min.y) * scale) * 0.5,
        );
        tan_picture(
            &self.foldout,
            0.,
            texture,
            base,
            min,
            max,
            scale,
            mirror,
            color,
        );
    }
    fn meter(&self, index: usize, value: f32, x: f32, y: f32, scale: f32) {
        let (min, max) = bounds(&self.bar.surfaces[0].frames[0]);
        let base = vec2(x, y);
        let scale = scale * METER_SCALE;
        tan_picture(
            &self.back,
            0.,
            &self.back_texture,
            base,
            min,
            max,
            scale,
            index == 1,
            WHITE,
        );
        tan_picture(
            &self.riser,
            (1. - value.clamp(0., 100.) / 100.) * 100.,
            &self.liquids[index],
            base,
            min,
            max,
            scale,
            index == 1,
            WHITE,
        );
        tan_picture(
            &self.bar,
            0.,
            &self.meters[index],
            base,
            min,
            max,
            scale,
            index == 1,
            WHITE,
        );
    }
    fn meter_icon_rect(&self, x: f32, y: f32, scale: f32, mirror: bool) -> Rect {
        // Bar and foldout use the same authored origin. Keep the hinge attached
        // to the handle instead of independently anchoring the card to the screen.
        let (bar_min, bar_max) = bounds(&self.bar.surfaces[0].frames[0]);
        let (min, max) = bounds(&self.foldout.surfaces[0].frames[0]);
        let scale = scale * METER_SCALE;
        let left = if mirror {
            bar_max.x - max.x
        } else {
            min.x - bar_min.x
        };
        Rect::new(
            x + left * scale,
            y + (bar_max.y - max.y) * scale,
            (max.x - min.x) * scale,
            (max.y - min.y) * scale,
        )
    }
    pub fn draw(
        &self,
        stats: &Stats,
        catalog: &Catalog,
        inventory: bool,
        input: &crate::input::Input,
        prefs: &crate::preferences::Preferences,
    ) {
        self.draw_with_retry(stats, catalog, inventory, input, prefs, true);
    }
    /// Co-op owns the spectator countdown and automatic recovery prompt.
    pub fn draw_coop(
        &self,
        stats: &Stats,
        catalog: &Catalog,
        input: &crate::input::Input,
        prefs: &crate::preferences::Preferences,
    ) {
        self.draw_with_retry(stats, catalog, false, input, prefs, false);
    }
    fn draw_with_retry(
        &self,
        stats: &Stats,
        catalog: &Catalog,
        inventory: bool,
        input: &crate::input::Input,
        prefs: &crate::preferences::Preferences,
        show_retry: bool,
    ) {
        let text_scale = crate::ui::overlay_scale();
        if prefs.show_fps {
            let fps = get_fps();
            let (cpu, draws, verts) = PERF.with(std::cell::Cell::get);
            let size = 24. * text_scale;
            // Fixed columns, so growing numbers never run into the next field.
            let mut fields = vec![
                (format!("{fps} FPS"), "000 FPS"),
                (format!("cpu {cpu:.1}ms"), "cpu 00.0ms"),
            ];
            if prefs.fps_detail {
                fields.push((format!("{draws} draws"), "0000 draws"));
                fields.push((format!("{verts} verts"), "000000 verts"));
            }
            let gap = 14. * text_scale;
            let total: f32 = fields.iter().map(|(_, w)| self.ui.font.width(w, size) + gap).sum::<f32>() - gap;
            if prefs.fps_plate {
                draw_rectangle(
                    6. * text_scale,
                    4. * text_scale,
                    total + 12. * text_scale,
                    (if prefs.fps_debug { size * 8. } else if prefs.fps_detail { size * 1.8 } else { size * 0.9 }) + 14. * text_scale,
                    Color::new(0., 0., 0., 0.7),
                );
            }
            let mut x = 12. * text_scale;
            for (text, widest) in &fields {
                self.ui.label(text, x, 28. * text_scale, size, Color::from_hex(0xffffff));
                x += self.ui.font.width(widest, size) + gap;
            }
            if prefs.fps_detail {
            let s = SPLIT.with(std::cell::Cell::get);
            let line = format!(
                "world {:.1}  actors {:.1}  fx {:.1}  light {:.1}  other {:.1}",
                s[0], s[1], s[2], s[3], s[4]
            );
            self.ui.label(&line, 12. * text_scale, 28. * text_scale + size, size * 0.8, Color::from_hex(0xffffff));
            if prefs.fps_debug {
            let l = LOOP.with(std::cell::Cell::get);
            let rows = [
                format!("input {:.1}  story {:.1}  player {:.1}  enc {:.1}  glue {:.1}  weapons {:.1}", l[0], l[1], l[2], l[3], l[4], l[5]),
                format!("camera {:.1}  predraw {:.1}  scene {:.1}  actors {:.1}  ui {:.1}", l[6], l[7], l[8], l[9], l[10]),
                {
                    let a = ACTORS.with(std::cell::Cell::get);
                    format!("alice {:.1}  ashadow {:.1}  npcs {:.1}  blood {:.1}  power {:.1}  art {:.1}  fxdraw {:.1}", a[0], a[1], a[2], a[3], a[4], a[5], a[6])
                },
            ];
            let hitches = crate::frame_profile::recent_hitches();
            let hitch_row = if hitches.is_empty() {
                "hitches none".to_string()
            } else {
                format!("hitches {}", hitches.iter().take(4)
                    .map(|(label, ms, ago)| format!("{label} {ms:.0}ms {ago:.0}s ago"))
                    .collect::<Vec<_>>().join("  "))
            };
            let t = FXTIME.with(std::cell::Cell::get);
            let (tris, groups, runs_n) = FXCOUNT.with(std::cell::Cell::get);
            let fx_row = format!("fx sort {:.1}  runs {:.1}  flush {:.1}  tris {tris}  groups {groups}  draws {runs_n}", t[0], t[1], t[2]);
            let (ice, ground, speed) = ICE.with(std::cell::Cell::get);
            let ice_row = format!("ice {}  grounded {}  speed {speed:.1}", if ice { "YES" } else { "no" }, if ground { "yes" } else { "no" });
            let extra_row = EXTRA.with(|e| format!("parts {}", e.borrow().iter()
                .map(|(n, ms)| format!("{} {ms:.1}", n.trim_start_matches("pre_")))
                .collect::<Vec<_>>().join("  ")));
            let rows = [rows.to_vec(), vec![fx_row, extra_row, hitch_row, ice_row, crate::entity_light::debug_row(), crate::movement::debug_row(), crate::acting::debug_row()]].concat();
            for (n, row) in rows.iter().enumerate() {
                self.ui.label(row, 12. * text_scale, 28. * text_scale + size * (1.8 + 0.8 * n as f32), size * 0.8, Color::from_hex(0xffffff));
            }
            }
            }
        }
        if !inventory {
            if let Some((kind, time)) = stats.active_power() {
                self.ui.label(
                    &format!("{}  {:.0}s", kind.name(), time.ceil()),
                    24. * text_scale,
                    76. * text_scale,
                    18. * text_scale,
                    Color::from_hex(0xc2cce8),
                );
            }
            if stats.powers.stopped > 0. {
                self.ui.label(
                    &format!("Time stopped  {:.0}s", stats.powers.stopped.ceil()),
                    24. * text_scale,
                    100. * text_scale,
                    18. * text_scale,
                    Color::from_hex(0xd8c09c),
                );
            } else if stats.selected() == 9 && stats.powers.recharge > 0. {
                self.ui.label(
                    &format!("Watch ready in {:.0}s", stats.powers.recharge.ceil()),
                    24. * text_scale,
                    100. * text_scale,
                    18. * text_scale,
                    Color::from_hex(0xd8c09c),
                );
            }
        }
        if inventory {
            self.draw_inventory(stats, catalog, input, prefs);
            return;
        }
        let (w, h) = (screen_width(), screen_height());
        let s = (h / 900.).clamp(0.55, 4.).min(w / 900.);
        // VorpalFix's console HUD, measured from the native game at 16:9: the meters keep the
        // original's height-based size (about 0.83 of the screen tall, no lift) and sit in from
        // each edge; the inset follows VorpalFix's width/aspect rule on wider screens.
        let console = prefs.console_hud && w / h > 4. / 3.;
        let text_s = s;
        let (s, left, right, y) = if console {
            let c = h / 461.;
            let edge = 0.0878 * w * ((w / h) / (16. / 9.));
            (
                c,
                edge - 24. * c,
                w - edge - c,
                h * (1. - 0.0894) - 385. * c,
            )
        } else {
            (s, 24. * s, w - 48. * s, h - 64. * s - 385. * s)
        };
        let weapon_rect = self.meter_icon_rect(left, y, s, false);
        if let Some((kind, _)) = stats.active_power() {
            self.foldout_icon(
                &self.power_icons[kind as usize],
                self.meter_icon_rect(right, y, s, true),
                true,
                WHITE,
            );
        }
        if let Some(selected) = stats.equipped() {
            self.icon(selected, stats.copies(selected), weapon_rect, WHITE);
            self.ui.fit_label(
                WEAPONS[selected].1,
                weapon_rect.right() + 10. * text_s,
                weapon_rect.y + weapon_rect.h * 0.5 + 11. * text_s,
                25. * text_s,
                235. * text_s,
                Color::from_hex(0xeee4d4),
            );
        }
        // The handles cover the cards' hinges on both sides.
        self.meter(0, stats.sanity(), left, y, s);
        self.meter(1, stats.will(), right, y, s);
        if show_retry && !stats.alive() {
            let r = Rect::new(
                (w - 440. * text_scale).max(16. * text_scale) * 0.5,
                h * 0.34,
                (w - 32. * text_scale).min(440. * text_scale),
                145. * text_scale,
            );
            self.ui.panel(r);
            self.ui.center(
                "Sanity lost",
                Rect::new(r.x + 20. * text_scale, r.y + 18. * text_scale, r.w - 40. * text_scale, 32. * text_scale),
                30. * text_scale,
                crate::ui::INK,
            );
            self.ui.center(
                &format!(
                    "{} - retry",
                    if input.using_pad {
                        crate::input::pad_label("A")
                    } else {
                        input.label(prefs, "Enter")
                    }
                ),
                Rect::new(r.x + 20. * text_scale, r.y + 64. * text_scale, r.w - 40. * text_scale, 26. * text_scale),
                22. * text_scale,
                crate::ui::INK,
            );
            self.ui.center(
                &if input.using_pad {
                    crate::input::pad_text("Start - load a game or change options")
                } else {
                    "Esc - load a game or change options".to_owned()
                },
                Rect::new(r.x + 20. * text_scale, r.y + 102. * text_scale, r.w - 40. * text_scale, 26. * text_scale),
                22. * text_scale,
                crate::ui::INK,
            );
        }
    }
    pub fn inventory_hit(&self) -> Option<usize> {
        if !is_mouse_button_pressed(MouseButton::Left) {
            return None;
        }
        let p = Vec2::from(mouse_position());
        (0..10).find(|&i| slot(i).contains(p))
    }
    fn draw_inventory(
        &self,
        stats: &Stats,
        catalog: &Catalog,
        input: &crate::input::Input,
        prefs: &crate::preferences::Preferences,
    ) {
        let first = slot(0);
        let last = slot(9);
        let width = last.right() - first.x;
        let panel = Rect::new(
            first.x - 16.,
            first.y - 112.,
            width + 32.,
            last.bottom() - first.y + 214.,
        );
        self.ui.panel(panel);
        let ink = crate::ui::INK;
        self.ui.center(
            "Alice's Toys",
            Rect::new(first.x, first.y - 101., width, 30.),
            30.,
            ink,
        );
        self.ui.center(
            &stats.school_items.summary(),
            Rect::new(first.x, first.y - 68., width, 23.),
            20.,
            ink,
        );
        self.ui.center(
            &if input.using_pad {
                crate::input::pad_text("D-pad: select    A: equip    B: return")
            } else {
                format!(
                    "Arrows / click: select    {} / Esc: return",
                    input.label(prefs, "I")
                )
            },
            Rect::new(first.x, first.y - 39., width, 23.),
            20.,
            ink,
        );
        for (i, &(_, name)) in WEAPONS.iter().enumerate() {
            let r = slot(i);
            let owned = stats.copies(i) > 0;
            let current = stats.equipped() == Some(i);
            if current {
                self.ui
                    .marker(Rect::new(r.right() - 18., r.y + 6., 16., 16.));
            }
            let size = (r.h - 52.).min(r.w - 20.);
            self.icon(
                i,
                stats.copies(i),
                Rect::new(r.x + (r.w - size) * 0.5, r.y + 5., size, size),
                if owned {
                    WHITE
                } else {
                    Color::new(0.4, 0.4, 0.4, 0.55)
                },
            );
            self.ui.font.left(
                &if input.using_pad {
                    String::new()
                } else {
                    input.label(prefs, &format!("{}", (i + 1) % 10))
                },
                r.x + 7.,
                r.y + 24.,
                16.,
                ink,
            );
            self.ui.center(
                name,
                Rect::new(r.x + 5., r.bottom() - 44., r.w - 10., 22.),
                20.,
                ink,
            );
            let detail = if i == 6 && owned {
                format!("{} dice", stats.copies(i))
            } else if current {
                "Selected".into()
            } else if !owned {
                "Unavailable".into()
            } else {
                String::new()
            };
            self.ui.center(
                &detail,
                Rect::new(r.x + 5., r.bottom() - 22., r.w - 10., 19.),
                17.,
                ink,
            );
        }
        let weapon = &catalog.weapons[stats.selected()];
        let details = if stats.equipped().is_none() {
            "Unarmed".into()
        } else if stats.selected() == 9 {
            "Pocket Watch - stops time".into()
        } else {
            format!(
                "Sanity {:.0}    Will {:.0}    Primary cost: {:.0}",
                stats.sanity(),
                stats.will(),
                weapon.primary
            )
        };
        self.ui.center(
            &details,
            Rect::new(first.x, last.bottom() + 11., width, 25.),
            22.,
            ink,
        );
        self.ui.center(
            &if stats.equipped().is_some() {
                format!(
                    "{} / {}: primary / alternate attack",
                    input.label(prefs, "Mouse 1"),
                    input.label(prefs, "Mouse 2")
                )
            } else {
                "Find a toy to equip".into()
            },
            Rect::new(first.x, last.bottom() + 39., width, 23.),
            20.,
            ink,
        );
        if self.remaining > 0. {
            self.ui.center(
                &self.message,
                Rect::new(first.x, last.bottom() + 65., width, 22.),
                19.,
                ink,
            );
        }
    }
    pub fn draw_pickups(&self, items: &[Pickup], stats: &Stats, camera: Vec3, clock: f32) {
        for item in items {
            if stats.collected.contains(&item.id)
                || camera.distance_squared(item.origin) > 1500. * 1500.
            {
                continue;
            }
            match item.kind {
                PickupKind::Power(_) => {}
                PickupKind::Weapon(i) => {
                    self.pickup_models.borrow_mut()[i].draw_pickup(
                        item.origin + Vec3::Z * (44. + (clock * 2.).sin() * 2.),
                        clock * 0.6,
                    );
                }
                _ => {} // Resource and powerup art shares the world item renderer.
            }
        }
    }
}
fn draw_mesh(mesh: &Mesh) {
    crate::render_fx::effect(mesh, crate::materials::Blend::Alpha);
}

/// Native layout fixtures use the same HUD, notices and subtitle drawing as play.
pub(crate) async fn check_presentation(assets: &mut Assets) -> Result<()> {
    let output = std::path::PathBuf::from(std::env::var_os("LOOKING_GLASS_PRESENTATION_CHECK").unwrap());
    std::fs::create_dir_all(&output)?;
    let mut hud = Hud::load(assets)?;
    let catalog = Catalog::load(assets)?;
    let prefs = crate::preferences::Preferences::default();
    let input = crate::input::Input::default();
    for (width, height) in [(640, 480), (1200, 680), (1920, 1080), (3840, 2160)] {
        request_new_screen_size(width as f32, height as f32);
        for _ in 0..8 { next_frame().await; }
        anyhow::ensure!(screen_width() as u32 == width && screen_height() as u32 == height,
            "Presentation viewport was constrained to {} x {}", screen_width(), screen_height());
        for page in ["play", "pause", "death"] {
            let mut stats = Stats::preview();
            if page == "death" { stats.damage(10000.); }
            hud.announce("A new chapter is ready. Your toys and progress have been carried into this visit. Explore the room at your own pace; you can open the main menu whenever you need to save, load, or adjust your controls.");
            for frame in 0..3 {
                set_default_camera();
                clear_background(Color::from_hex(0x242228));
                hud.draw(&stats, &catalog, false, &input, &prefs);
                if page == "pause" {
                    hud.ui.paused("P or click to resume");
                } else if page == "play" {
                    hud.draw_notice();
                    boss_meter(&hud.ui, "Encounter", 0.6);
                    crate::story::draw_subtitle(
                        "The path winds through the room. Look around carefully, then choose where to go next.",
                        "Alice", "E", 1., 8., &hud.ui);
                }
                if frame == 2 {
                    crate::viewer::save_capture(&output.join(format!("{width}x{height}-{page}.png")))?;
                }
                next_frame().await;
            }
        }
        println!("PASS presentation layout {width}x{height}");
    }
    Ok(())
}
fn slot(index: usize) -> Rect {
    let width = (screen_width() - 48.).clamp(400., 900.);
    let gap = 10.;
    let cell = (width - gap * 4.) / 5.;
    let height = (screen_height() * 0.23).clamp(100., 160.);
    let top = (screen_height() - height * 2. - gap) / 2. + 15.;
    Rect::new(
        (screen_width() - width) / 2. + (index % 5) as f32 * (cell + gap),
        top + (index / 5) as f32 * (height + gap),
        cell,
        height,
    )
}

// Project the original HUD meshes in their authored Y/Z plane. Using their UVs
// avoids drawing unused opaque atlas areas around the frames and glass.
fn bounds(points: &[Vec3]) -> (Vec2, Vec2) {
    points.iter().fold(
        (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
        |(lo, hi), p| {
            let q = vec2(p.y, p.z);
            (lo.min(q), hi.max(q))
        },
    )
}
#[allow(clippy::too_many_arguments)]
fn tan_picture(
    model: &crate::tan::Model,
    frame: f32,
    texture: &Texture2D,
    base: Vec2,
    min: Vec2,
    max: Vec2,
    scale: f32,
    mirror: bool,
    color: Color,
) {
    for surface in &model.surfaces {
        let f = frame.clamp(0., (surface.frames.len() - 1) as f32);
        let lo = f.floor() as usize;
        let hi = (lo + 1).min(surface.frames.len() - 1);
        let positions = surface.frames[lo]
            .iter()
            .zip(&surface.frames[hi])
            .map(|(a, b)| a.lerp(*b, f.fract()))
            .collect::<Vec<_>>();
        let mut triangles = surface.indices.chunks_exact(3).collect::<Vec<_>>();
        triangles.sort_by(|a, b| {
            let depth = |t: &&[u16]| t.iter().map(|&i| positions[i as usize].x).sum::<f32>();
            depth(a).total_cmp(&depth(b))
        });
        let indices = triangles.into_iter().flatten().copied().collect();
        let vertices = positions
            .iter()
            .zip(&surface.uv)
            .map(|(p, &uv)| {
                let x = if mirror { max.x - p.y } else { p.y - min.x };
                Vertex {
                    position: vec3(base.x + x * scale, base.y + (max.y - p.z) * scale, 0.),
                    uv,
                    color: color.into(),
                    normal: Vec4::ZERO,
                }
            })
            .collect();
        draw_mesh(&Mesh {
            vertices,
            indices,
            texture: Some(texture.clone()),
        });
    }
}
