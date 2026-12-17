use super::*;
pub(super) const GREAT_GEAR_SPEED: f32 = 50.;
pub(super) struct Object {
    pub id: usize,
    pub model: usize,
    pub name: String,
    pub base: Transform,
    pub pose: Transform,
    pub collider: Collider,
    shape: crate::collision::model_shape::Template,
    pub draw: bool,
    pub solid: bool,
    class: String,
    flags: u32,
    bounds: (Vec3, Vec3),
    slide: Vec3,
    duration: f32,
    wait: f32,
    speed: f32,
    limit: f32,
}
pub(super) fn owns(e: &super::super::Entity) -> bool {
    matches!(
        e.get("classname").map(String::as_str),
        Some("script_object" | "func_door" | "func_rotatingdoor" | "func_sinkobject")
    )
}
pub(super) fn fake(n: &str) -> bool {
    n.strip_prefix("fake")
        .is_some_and(|s| s.parse::<usize>().is_ok_and(|v| (1..=8).contains(&v)))
}
fn num(e: &super::super::Entity, n: &str, d: f32) -> f32 {
    e.get(n).and_then(|s| s.parse().ok()).unwrap_or(d)
}
pub(super) fn load(map: &Bsp) -> Result<Vec<Object>> {
    map.entities
        .iter()
        .enumerate()
        .filter(|(_, e)| owns(e))
        .map(|(id, e)| {
            let model = e["model"].trim_start_matches('*').parse::<usize>()?;
            let mut base = at(e);
            base.rotation = Quat::IDENTITY;
            let m = &map.models[model];
            let angle = num(e, "angle", 0.);
            let dir = if angle == -1. {
                Vec3::Z
            } else if angle == -2. {
                -Vec3::Z
            } else {
                vec3(angle.to_radians().cos(), angle.to_radians().sin(), 0.)
            };
            let slide = dir * ((m.max - m.min).dot(dir.abs()) - num(e, "lip", 8.)).max(0.);
            let class = e["classname"].clone();
            let speed = num(
                e,
                "speed",
                if class == "func_sinkobject" { 50. } else { 100. },
            );
            // Cache local brush geometry once. Placing it only transforms the
            // bounds until a collision query actually reaches the machine.
            let shape = crate::collision::model_shape::Template::brush_model(map, model)?;
            Ok(Object {
                id,
                model,
                name: e.get("targetname").cloned().unwrap_or_default(),
                base,
                pose: base,
                collider: shape.at(base.translation, base.rotation),
                shape,
                draw: true,
                solid: true,
                bounds: (base.translation + m.min, base.translation + m.max),
                flags: num(e, "spawnflags", 0.) as u32,
                duration: num(
                    e,
                    "time",
                    if class == "func_door" {
                        slide.length() / speed.max(1.)
                    } else {
                        1.5
                    },
                )
                .max(0.01),
                wait: num(e, "wait", 3.),
                speed,
                limit: num(
                    e,
                    "limit",
                    if (961..=964).contains(&id) { 16. } else { 192. },
                ),
                class,
                slide,
            })
        })
        .collect()
}
fn approach(v: f32, t: f32, d: f32) -> f32 {
    if v < t {
        (v + d).min(t)
    } else {
        (v - d).max(t)
    }
}
impl Clockwork {
    pub(super) fn route_gear_velocity(&self, player: &Player) -> Option<Vec3> {
        if !player.grounded || player.swimming || player.ledge.is_some()
            || !self.supported_by("astralmonkey",player.feet) { return None; }
        // Steering begins once the two-lever lowering is complete. The normal
        // controller still owns the motion and may roll it back on obstruction.
        if self.saved.age-self.saved.both()? < 1. { return None; }
        let first=self.saved.levers[0]?.min(self.saved.levers[1]?);
        if self.saved.age-first < 2. { return None; }
        let center=self.objects.iter().find(|o|o.name=="astralmonkey")?.pose.translation;
        Some(Vec3::Z.cross(player.feet-center)*GREAT_GEAR_SPEED.to_radians())
    }
    pub(super) fn supported_by(&self, name: &str, feet: Vec3) -> bool {
        self.objects.iter().any(|o| o.name == name && o.solid && {
            let trace = o.collider.trace(feet + PLAYER_CENTER, feet + PLAYER_CENTER - Vec3::Z * 3., PLAYER_HALF);
            !trace.start_solid && trace.fraction < 1. && trace.normal.z > 0.65
        })
    }

    pub(super) fn advance_pair_motion(&mut self, dt: f32, map: &Bsp, world: &mut World,
        players: &mut [&mut Player], fixed: &[Collider]) -> Result<()> {
        let before = self.saved.clone();
        let supports = players.iter().map(|p| self.objects.iter().enumerate().find(|(_, o)| {
            o.solid && p.velocity.z <= 1. && {
                let t = o.collider.trace(p.feet + PLAYER_CENTER, p.feet + PLAYER_CENTER - Vec3::Z * 3., PLAYER_HALF);
                !t.start_solid && t.fraction < 1. && t.normal.z > 0.65
            }
        }).map(|(k, o)| (k, o.pose))).collect::<Vec<_>>();
        self.saved.age = (self.saved.age + dt).min(1e7);
        self.saved.lift = approach(self.saved.lift, if self.saved.lift_up { 0. } else { 170. }, dt * 850.);
        for (k, o) in self.objects.iter().enumerate() {
            if o.class == "func_sinkobject" {
                let occupied = supports.iter().any(|s| s.is_some_and(|(i, _)| i == k));
                sink_step(&mut self.saved, (o.speed, o.limit), k, occupied, dt, before.age);
            }
            if !o.class.contains("door") { continue; }
            let scripted = self.door_target(o);
            if scripted.is_none() && o.flags & 64 != 0 && o.flags & (8 | 128) == 0
                && players.iter().any(|p| {
                    let center = p.feet + PLAYER_CENTER;
                    center.cmpge(o.bounds.0 - vec3(60., 60., 8.) - PLAYER_HALF).all()
                        && center.cmple(o.bounds.1 + vec3(60., 60., 8.) + PLAYER_HALF).all()
                }) {
                self.saved.holds[k] = o.wait.max(3.);
            }
            let open = scripted.unwrap_or(self.saved.holds[k] > 0.);
            self.saved.holds[k] = (self.saved.holds[k] - dt).max(0.);
            self.saved.doors[k] = approach(self.saved.doors[k], if open { 1. } else { 0. }, dt / o.duration);
        }
        // A blocked cushion pauses only that cushion. Re-evaluate every rider
        // after that adjustment before committing any shared movement.
        for attempt in 0..2 {
            self.rebuild(map)?;
            let proposed = players.iter().zip(&supports).map(|(p, s)| s.map_or(p.feet, |(k, old)| {
                self.objects[k].pose.point(old.rotation.inverse() * (p.feet - old.translation))
            })).collect::<Vec<_>>();
            let mut blocked = false;
            let mut blocked_sinks = Vec::new();
            for ((p, at), support) in players.iter().zip(&proposed).zip(&supports) {
                world.set_dynamic(fixed.iter().cloned().chain(self.objects.iter().enumerate()
                    .filter(|(k, o)| o.solid && support.is_none_or(|(i, _)| i != *k))
                    .map(|(_, o)| o.collider.clone())).collect());
                let trace = world.body_trace(p.feet, *at);
                world.set_dynamic(fixed.iter().cloned().chain(self.colliders()).collect());
                if trace.start_solid || trace.fraction < 1. || !world.body_clear(*at) {
                    blocked = true;
                    if let Some((k, _)) = support.filter(|(k, _)| self.objects[*k].class == "func_sinkobject") {
                        blocked_sinks.push(k);
                    }
                }
            }
            if attempt == 0 && !blocked_sinks.is_empty() {
                for k in blocked_sinks { self.saved.sinks[k] = before.sinks[k]; self.saved.sink_vel[k] = 0.; }
                continue;
            }
            for (i, a) in proposed.iter().enumerate() {
                for b in &proposed[i + 1..] {
                    let delta = *a - *b;
                    blocked |= delta.truncate().length() < crate::coop::separation::DISTANCE - 0.05
                        && delta.z.abs() < PLAYER_HALF.z * 2. - 0.05;
                }
            }
            if blocked {
                self.saved = before;
                self.rebuild(map)?;
            } else {
                for (p, at) in players.iter_mut().zip(proposed) { p.feet = at; }
            }
            world.set_dynamic(fixed.iter().cloned().chain(self.colliders()).collect());
            return Ok(());
        }
        unreachable!("Second carry attempt always commits or rolls back")
    }

    /// Bring the replayed machine threads to the saved age (rewinding replays from the start).
    fn sync_machine(&mut self) {
        let Some(start) = self.saved.machine else {
            self.live = None;
            return;
        };
        let rel = self.saved.age - start;
        if rel < 0. {
            self.live = None;
            return;
        }
        if self.live.as_ref().is_none_or(|m| m.now > rel + crate::script_machine::TICK) {
            let mut m = self.proto.clone();
            m.start(&[
                "Fingers_Init_Thread",
                "Conveyor1_Thread",
                "Conveyor2_Thread",
                "Child_Cage_Init_Thread",
            ]);
            self.live = Some(m);
        }
        if let Some(m) = &mut self.live {
            // Hatter1_Cinema1 starts the grabber after waitfor($fakeplayer): the 2.5 s walk to
            // the machine (scene time 4.0, 2.5 s after the first group).
            if !m.late && rel >= 2.5 {
                m.advance_to(2.5);
                m.start(&["Grabber_Thread"]);
                m.late = true;
            }
            m.advance_to(rel);
        }
    }
    pub(super) fn rebuild(&mut self, map: &Bsp) -> Result<()> {
        self.sync_machine();
        let live = self.live.take();
        let machine_t = self.saved.machine.map_or(0., |m| self.saved.age - m);
        let s = &self.saved;
        let ct = s.elapsed(s.clock, 5.);
        let scene = s.scene.as_ref();
        let stop = scene
            .filter(|s| s.kind == Kind::Stop)
            .map(|s| ((s.time - 1.5) / 6.).clamp(0., 1.))
            .unwrap_or(if s.stopped { 1. } else { 0. });
        // Capture the turning phase at the stop cue; continually resampling it
        // during the six-second settle would reverse and jitter the hands.
        let stop_time = if s.stopped {
            s.levers[4].unwrap_or(s.age) + 1.5
        } else {
            scene
                .filter(|sc| sc.kind == Kind::Stop && sc.time >= 1.5)
                .map_or(s.age, |sc| s.age - sc.time + 1.5)
        };
        for (k, o) in self.objects.iter_mut().enumerate() {
            let old = o.pose;
            o.pose = o.base;
            o.draw = true;
            o.solid = true;
            let t = s.age;
            if o.class == "func_rotatingdoor" {
                let sign = if o.flags & 2 != 0 { -1. } else { 1. };
                // Paired leaves use their authored hinge sides, including unnamed partners.
                let local = (o.bounds.0 + o.bounds.1) * 0.5 - o.base.translation;
                let hinge = if local.x.abs() > local.y.abs() {
                    local.x
                } else {
                    -local.y
                };
                let side = if hinge < 0. { -1. } else { 1. };
                o.pose.rotation =
                    Quat::from_rotation_z(s.doors[k] * sign * side * std::f32::consts::FRAC_PI_2);
            } else if o.class == "func_door" {
                o.pose.translation += o.slide * s.doors[k];
            }
            if o.class == "func_sinkobject" {
                o.pose.translation.z -= s.sinks[k];
            }
            if fake(&o.name) {
                o.draw = false;
                o.solid = false;
                let name = o.name.replacen("fake", "sink", 1);
                if let Some((j, _)) = map
                    .entities
                    .iter()
                    .enumerate()
                    .find(|(_, e)| e.get("targetname") == Some(&name))
                {
                    // The index order of owned brushes is stable across loads.
                    let index = map.entities.iter().take(j).filter(|e| owns(e)).count();
                    o.pose.translation.z -= s.sinks[index];
                }
            }
            if let Some((p, r)) = live
                .as_ref()
                .filter(|m| o.class == "script_object" && m.ents.get(&o.name).is_some_and(|e| e.active))
                .and_then(|m| m.pose(&o.name, machine_t))
            {
                o.pose.translation = p;
                o.pose.rotation = r;
            }
            if let Some(e) = live.as_ref().and_then(|m| m.ents.get(&o.name)) {
                if o.class == "script_object" && !e.visible {
                    o.draw = false;
                }
                if o.class == "script_object" && !e.solid {
                    o.solid = false;
                }
            }
            match o.name.as_str() {
                "astralmonkey" => {
                    o.pose.translation.z += 440. * (1. - s.elapsed(s.both(), 1.));
                    let first = s.levers[0]
                        .into_iter()
                        .chain(s.levers[1])
                        .min_by(|a, b| a.total_cmp(b));
                    o.pose.rotation = Quat::from_rotation_z(
                        first
                            .map_or(0., |a| (t - a - 2.).max(0.) * GREAT_GEAR_SPEED)
                            .to_radians(),
                    );
                }
                "no_return" => {
                    o.pose.translation.z +=
                        300. * s.elapsed(s.both(), 1.) * (1. - s.elapsed(s.no_return, 0.2));
                }
                "no_more_cheating" => {
                    o.pose.rotation =
                        Quat::from_rotation_y((120. * (1. - s.elapsed(s.extendo, 4.))).to_radians())
                }
                "extendo" => o.pose.translation.x += 332. * (1. - s.elapsed(s.extendo, 4.)),
                "Lift1" => o.pose.translation.z -= s.lift,
                "floater1" => {
                    if let Some(t) = s.floater {
                        o.pose.translation = self.floater.sample(s.age - t, false).translation;
                    }
                }
                "ClockDoor_Right" => {
                    o.pose.translation.y += 100.
                        * s.elapsed(s.levers[2], 1.)
                        * (1. - s.elapsed(s.clockroom_closed, 0.1))
                }
                "ClockDoor_Left" => {
                    o.pose.translation.y -= 100.
                        * s.elapsed(s.levers[2], 1.)
                        * (1. - s.elapsed(s.clockroom_closed, 0.1))
                }
                "donna_hunt" | "post_gryph_door" => {
                    o.draw = o.name != "donna_hunt" && s.gryphon.is_none();
                    o.solid = s.gryphon.is_none();
                }
                "rage_gear" => o.pose.translation.z -= 400. * s.elapsed(s.gryphon, 8.),
                "float_clock" | "clockdoor" | "monkey3" => {
                    o.pose.translation += vec3(0., 70., -360.) * ct;
                    if o.name == "clockdoor" {
                        o.pose.rotation = Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2 * ct);
                    } else if o.name == "monkey3" {
                        o.pose.rotation = Quat::from_rotation_y(
                            (15. * (t * std::f32::consts::PI).sin()).to_radians(),
                        );
                    }
                }
                "spiral_o_doom" => {
                    o.pose.rotation = Quat::from_rotation_z(
                        ((-60. * (t / 4.).floor())
                            + if t.rem_euclid(4.) < 3. {
                                -30. * t.rem_euclid(4.)
                            } else {
                                -90. + 30. * (t.rem_euclid(4.) - 3.)
                            })
                        .to_radians(),
                    )
                }
                "cam_gear1" => o.pose.rotation = Quat::from_rotation_y((t * 90.).to_radians()),
                // Hatter1_Cinema1 machine threads: they start once the fade-in begins (1.5 s in)
                // and then loop for the rest of the scene.
                "clock_osc_button1" | "clock_osc_button2" | "clock_osc_button3" | "clock_osc_button4" => {
                    let i = (o.name.as_bytes()[o.name.len() - 1] - b'1') as usize;
                    o.pose.translation.y += scene
                        .filter(|v| v.kind == Kind::Hare)
                        .map_or(0., |v| osc_button(i, v.time - 1.5));
                }
                "clock_whirler" => {
                    if let Some(v) = scene.filter(|v| v.kind == Kind::Hare && v.time > 1.5) {
                        let p = (v.time - 1.5 - 0.1).max(0.).rem_euclid(4.);
                        let f = if p < 3. { p / 3. } else { 1. - (p - 3.) };
                        o.pose.translation.x -= 64. * f;
                        o.pose.rotation = Quat::from_rotation_y(-(180. * f).to_radians());
                    }
                }
                "plunger" => {
                    let a = t.rem_euclid(4.);
                    o.pose.translation.z += if a < 3. { 40. * a } else { 120. * (4. - a) };
                }
                "brk_pend" => {
                    o.pose.rotation = Quat::from_rotation_x(
                        (15. * (t * std::f32::consts::TAU).sin()).to_radians(),
                    )
                }
                "gear1" | "gear2" => {
                    o.pose.rotation = Quat::from_rotation_x(
                        (if o.name == "gear1" { 30. } else { -30. } * stop_time).to_radians(),
                    )
                }
                "clockmin" | "clockhr" | "monkeyass666" | "monkeyass667" => {
                    let (speed, end) = match o.name.as_str() {
                        "clockmin" => (60., 0.),
                        "clockhr" => (-10., -90.),
                        "monkeyass666" => (30., 0.),
                        _ => (-70., 0.),
                    };
                    let angle = (speed * stop_time).rem_euclid(360.);
                    o.pose.rotation =
                        Quat::from_rotation_y((angle + (end - angle) * stop).to_radians());
                }
                "clock_minute_hand" | "clock_hour_hand" => {
                    let (speed, end) = if o.name == "clock_minute_hand" {
                        (-32., 0.)
                    } else {
                        (17., 90.)
                    };
                    let start = s.gryphon.or_else(|| {
                        scene
                            .filter(|s| s.kind == Kind::Gryphon)
                            .map(|v| t - v.time)
                    });
                    let angle = start.map_or(0., |a| ((stop_time - a) * speed).rem_euclid(360.));
                    o.pose.rotation =
                        Quat::from_rotation_z((angle + (end - angle) * stop).to_radians());
                }
                "loco_hatter_key" => {
                    let pt = scene
                        .filter(|s| s.kind == Kind::Port)
                        .map_or(0., |s| s.time);
                    let spin = (if s.port.is_some() {
                        540.
                    } else {
                        (pt - 11.25).clamp(0., 0.5) * 1080.
                    })
                    .to_radians();
                    o.pose.rotation = Quat::from_rotation_z(std::f32::consts::PI + spin);
                    o.pose.translation.z -= 130.
                        * if s.port.is_some() {
                            1.
                        } else {
                            ((pt - 12.65) / 1.).clamp(0., 1.)
                        };
                }
                "dunkpanel" => {
                    if let Some(a) = s.hare {
                        o.pose.translation.z -= dunk(t - a);
                    }
                }
                "dormouse_beam_wand" => {
                    // Script: rotateZdown(60) at start (roll -60), then every 8 s rotateZup(60)
                    // in 0.5 s, hold 2 s, rotateZdown(60) in 1 s. rotateZ is roll: local X.
                    let roll = s.hare.map_or(-60., |a| {
                        let p = (t - a).rem_euclid(8.);
                        if p < 0.5 {
                            -60. + 60. * (p / 0.5)
                        } else if p < 2.5 {
                            0.
                        } else if p < 3.5 {
                            -60. * (p - 2.5)
                        } else {
                            -60.
                        }
                    });
                    o.pose.rotation = Quat::from_rotation_x(roll.to_radians());
                }
                n if n.contains("sky") || n.ends_with("_light") || n == "clock_light" => {
                    o.draw = false;
                    o.solid = false;
                }
                _ => {}
            }
            if old.translation != o.pose.translation || old.rotation != o.pose.rotation {
                o.collider = o.shape.at(o.pose.translation, o.pose.rotation);
            }
        }
        self.live = live;
        Ok(())
    }
    fn door_target(&self, o: &Object) -> Option<bool> {
        match o.id {
            96 | 97 | 455 | 456 | 457 => Some(self.saved.port.is_some()),
            116 | 117 => Some(
                self.saved.stopped
                    || self
                        .saved
                        .scene
                        .as_ref()
                        .is_some_and(|s| s.kind == Kind::Stop && s.time >= 28.),
            ),
            _ if o.name == "port_bent" => Some(
                self.saved.port.is_some()
                    || self
                        .saved
                        .scene
                        .as_ref()
                        .is_some_and(|s| s.kind == Kind::Port && s.time >= 1.),
            ),
            _ => None,
        }
    }
    pub(super) fn door_pick(&self, w: &World, eye: Vec3, aim: Vec3) -> Option<usize> {
        self.objects.iter().enumerate().find_map(|(k, o)| {
            if !o.class.contains("door")
                || self.door_target(o).is_some()
                || o.flags & (8 | 128) != 0
            {
                return None;
            }
            let target = (o.bounds.0 + o.bounds.1) * 0.5;
            let d = target - eye;
            let tr = w.sweep(eye, target, Vec3::splat(0.5));
            let own = o.collider.trace(eye, target, Vec3::splat(0.5));
            (d.length() < 150.
                && d.normalize_or_zero().dot(aim.normalize_or_zero()) > 0.3
                && !tr.start_solid
                && tr.fraction + 0.02 >= own.fraction)
                .then_some(k)
        })
    }
    pub(super) fn route_door_closed(&self, id: crate::entity::Id) -> Option<bool> {
        let k = self.objects.iter().position(|o| o.id == id.0 && o.class.contains("door"))?;
        let o = &self.objects[k];
        Some(self.door_target(o).is_none() && o.flags & (8 | 128) == 0
            && self.saved.holds[k] <= 0. && self.saved.doors[k] < 1.)
    }
    pub(super) fn route_door_to_open(&self, selected: usize) -> Option<crate::entity::Id> {
        let center = (self.objects[selected].bounds.0 + self.objects[selected].bounds.1) * 0.5;
        // Native use opens nearby leaves together. Proximity may have opened
        // only the selected leaf already; observe its still-closed neighbor
        // so an ordinary E press can finish opening the same native group.
        self.objects.iter().find_map(|o| {
            let id = crate::entity::Id(o.id);
            (self.route_door_closed(id) == Some(true)
                && ((o.bounds.0 + o.bounds.1) * 0.5).distance(center) < 150.).then_some(id)
        })
    }
    pub(super) fn use_door(&mut self, w: &World, p: &Player, aim: Vec3) {
        let selected = self.door_pick(w, p.eye(), aim);
        if let Some(k) = selected {
            let center = (self.objects[k].bounds.0 + self.objects[k].bounds.1) * 0.5;
            for (j, o) in self.objects.iter().enumerate() {
                if o.class.contains("door")
                    && self.door_target(o).is_none()
                    && o.flags & 128 == 0
                    && ((o.bounds.0 + o.bounds.1) * 0.5).distance(center) < 150.
                {
                    self.saved.holds[j] = o.wait.max(3.);
                }
            }
        }
    }
    pub(super) fn advance_motion(
        &mut self,
        dt: f32,
        map: &Bsp,
        w: &mut World,
        p: &mut Player,
        fixed: &[Collider],
    ) -> Result<()> {
        let old = self.saved.clone();
        let support = self
            .objects
            .iter()
            .enumerate()
            .find(|(_, o)| {
                o.solid && p.velocity.z <= 1. && {
                    let tr = o.collider.trace(
                        p.feet + PLAYER_CENTER,
                        p.feet + PLAYER_CENTER - Vec3::Z * 3.,
                        PLAYER_HALF,
                    );
                    !tr.start_solid && tr.fraction < 1. && tr.normal.z > 0.65
                }
            })
            .map(|(k, o)| (k, o.pose));
        self.saved.age = (self.saved.age + dt).min(1e7);
        self.saved.lift = approach(
            self.saved.lift,
            if self.saved.lift_up { 0. } else { 170. },
            dt * 850.,
        );
        for (k, o) in self.objects.iter().enumerate() {
            if o.class == "func_sinkobject" {
                let occupied = support.is_some_and(|(j, _)| j == k);
                sink_step(&mut self.saved, (o.speed, o.limit), k, occupied, dt, old.age);
            }
            if !o.class.contains("door") {
                continue;
            }
            let scripted = self.door_target(o);
            let center = p.feet + PLAYER_CENTER;
            if scripted.is_none()
                && o.flags & 64 != 0
                && o.flags & (8 | 128) == 0
                && center
                    .cmpge(o.bounds.0 - vec3(60., 60., 8.) - PLAYER_HALF)
                    .all()
                && center
                    .cmple(o.bounds.1 + vec3(60., 60., 8.) + PLAYER_HALF)
                    .all()
            {
                self.saved.holds[k] = o.wait.max(3.);
            }
            let open = scripted.unwrap_or(self.saved.holds[k] > 0.);
            self.saved.holds[k] = (self.saved.holds[k] - dt).max(0.);
            self.saved.doors[k] = approach(
                self.saved.doors[k],
                if open { 1. } else { 0. },
                dt / o.duration,
            );
        }
        self.rebuild(map)?;
        let carry = support.map_or(Vec3::ZERO, |(k, old)| {
            let new = self.objects[k].pose;
            new.point(old.rotation.inverse() * (p.feet - old.translation)) - p.feet
        });
        w.set_dynamic(fixed.to_vec());
        let tr = w.sweep(
            p.feet + PLAYER_CENTER,
            p.feet + carry + PLAYER_CENTER,
            PLAYER_HALF,
        );
        w.set_dynamic(fixed.iter().cloned().chain(self.colliders()).collect());
        if !self.scripted() && (tr.start_solid || tr.fraction < 1. || !w.body_clear(p.feet + carry))
        {
            // A cushion can reach fixed geometry before its authored sink limit.
            // Stop that rider's cushion without stopping the independent clock,
            // doors and scene clocks while Alice remains on the chair.
            if let Some((k, _)) = support.filter(|(k, _)| self.objects[*k].class == "func_sinkobject") {
                self.saved.sinks[k] = old.sinks[k];
                self.saved.sink_vel[k] = 0.;
                self.rebuild(map)?;
                w.set_dynamic(fixed.iter().cloned().chain(self.colliders()).collect());
                if w.body_clear(p.feet) {
                    return Ok(());
                }
            }
            self.saved = old;
            self.rebuild(map)?;
            w.set_dynamic(fixed.iter().cloned().chain(self.colliders()).collect());
        } else if !self.scripted() {
            p.feet += carry;
        }
        Ok(())
    }
}
    /// Native `SinkObject` (fgamex86 FUN_100e9900 fall, 0x100e9b10 adjust), stepped at sv_fps 20.
    /// Each 0.05 s tick: while stood on, downward velocity grows by `speed * 0.004`; otherwise the
    /// spring `v = (v - sink * 0.02) * 0.95` pulls it home and snaps below 0.5 units and 1 u/s.
    /// Position integrates the velocity every frame and is clamped at the sink limit.
fn sink_step(saved: &mut super::Saved, (speed, limit): (f32, f32), k: usize, occupied: bool, dt: f32, old_age: f32) {
    let n = saved.sinks.len();
    saved.sink_vel.resize(n, 0.);
    let accel = speed * 0.004;
    let ticks = (saved.age * 20.).floor() as i64 - (old_age * 20.).floor() as i64;
        let (mut z, mut v) = (saved.sinks[k], saved.sink_vel[k]);
        for _ in 0..ticks.clamp(0, 8) {
            if occupied {
                v += accel;
            } else {
                v = (v - z * 0.02) * 0.95;
                if z.abs() < 0.5 && v.abs() < 1. {
                    z = 0.;
                    v = 0.;
                }
            }
        }
        z += v * dt;
        if z > limit {
            z = limit;
            v = 0.;
        } else if z < 0. {
            z = 0.;
            v = 0.;
        }
    saved.sinks[k] = z;
    saved.sink_vel[k] = v;
}
pub(super) fn dunk(t: f32) -> f32 {
    let t = (t - 3.).max(0.).rem_euclid(12.);
    if t < 0.5 {
        t * 600.
    } else if t < 6. {
        300.
    } else {
        300. * (1. - ((t - 6.) / 3.6).min(1.))
    }
}

/// North offset of oscillator button `i` (0..4) `t` seconds after its thread starts: the
/// script sets 0/4/8/12 units at 0.1 s, then steps every 0.3 s through six north/south patterns.
fn osc_button(i: usize, t: f32) -> f32 {
    const STEPS: [[f32; 4]; 7] = [
        [0., 4., 8., 12.],
        [4., 8., 12., 8.],
        [8., 12., 8., 4.],
        [12., 8., 4., 0.],
        [8., 4., 0., 4.],
        [4., 0., 4., 8.],
        [0., 4., 8., 12.],
    ];
    if t <= 0. {
        return 0.;
    }
    if t < 0.1 {
        return STEPS[0][i] * (t / 0.1);
    }
    let t = t - 0.1;
    let n = (t / 0.3).floor() as usize % 6;
    let f = (t / 0.3).fract();
    STEPS[n][i] + (STEPS[n + 1][i] - STEPS[n][i]) * f
}
