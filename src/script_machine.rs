//! Cooperative interpreter for the movement subset of the shipped level scripts.
//!
//! The original `.scr` threads drive named map entities with `time`, `moveNorth`, `rotateXup`,
//! `bind`, `waitfor` and friends. Native semantics (fgamex86.dll): the `moveNorth` family adds to a
//! pending +Y/-Y/... delta, `rotateX/Y/Z` are pitch/yaw/roll about the Y/Z/X axes, children on a
//! bound parent follow it through the parent's child list, and script threads run on the 20 Hz
//! server tick. This module replays those threads deterministically from the script text; only the
//! data the threads touch is modelled, and nothing outside this subset is executed.
use macroquad::prelude::*;
use std::collections::BTreeMap;

/// Native server tick (sv_fps 20).
pub const TICK: f32 = 0.05;
const MAX_STEPS: usize = 4000;

#[derive(Clone, Debug)]
enum Tok {
    Id(String),
    Num(f32),
    Str(String),
    P(&'static str),
}
fn lex(src: &str) -> Vec<Tok> {
    let b: Vec<char> = src.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if c == '"' {
            let mut s = String::new();
            i += 1;
            while i < b.len() && b[i] != '"' {
                s.push(b[i]);
                i += 1;
            }
            i += 1;
            out.push(Tok::Str(s));
        } else if c.is_ascii_digit() || (c == '.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let s = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.') {
                i += 1;
            }
            out.push(Tok::Num(b[s..i].iter().collect::<String>().parse().unwrap_or(0.)));
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let s = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_' || b[i] == '$') {
                i += 1;
            }
            out.push(Tok::Id(b[s..i].iter().collect()));
        } else {
            const TWO: [&str; 9] = ["==", "!=", "<=", ">=", "+=", "-=", "++", "--", "&&"];
            const ONE: [&str; 17] = [
                "(", ")", "{", "}", ";", ",", ".", "=", "<", ">", "+", "-", "*", "/", "!", ":", "|",
            ];
            let two: String = b[i..(i + 2).min(b.len())].iter().collect();
            if let Some(p) = TWO.iter().find(|p| **p == two) {
                out.push(Tok::P(p));
                i += 2;
            } else if let Some(p) = ONE.iter().find(|p| p.chars().next() == Some(c)) {
                out.push(Tok::P(p));
                i += 1;
            } else {
                i += 1;
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
enum Expr {
    Num(f32),
    Var(String),
    Bin(Box<Expr>, &'static str, Box<Expr>),
}
#[derive(Clone, Debug)]
enum Stmt {
    Decl(String, Option<Expr>),
    Assign(String, &'static str, Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    For(Box<Stmt>, Expr, Box<Stmt>, Vec<Stmt>),
    Thread(String),
    Call(String),
    Wait(Expr),
    WaitFor(String),
    Method(String, String, Vec<Arg>),
}
#[derive(Clone, Debug)]
enum Arg {
    Num(Expr),
    Str(String),
    Ent(String),
}

struct Parser {
    t: Vec<Tok>,
    i: usize,
}
impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn p(&mut self, s: &str) -> bool {
        if matches!(self.peek(), Some(Tok::P(p)) if *p == s) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn id(&mut self) -> Option<String> {
        if let Some(Tok::Id(s)) = self.peek() {
            let s = s.clone();
            self.i += 1;
            Some(s)
        } else {
            None
        }
    }
    fn skip_until_close(&mut self) {
        let mut depth = 0;
        while let Some(t) = self.peek() {
            match t {
                Tok::P("{") => depth += 1,
                Tok::P("}") => {
                    depth -= 1;
                    if depth <= 0 {
                        self.i += 1;
                        return;
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
    }
    fn atom(&mut self) -> Expr {
        match self.peek().cloned() {
            Some(Tok::Num(n)) => {
                self.i += 1;
                Expr::Num(n)
            }
            Some(Tok::Id(s)) => {
                self.i += 1;
                Expr::Var(s)
            }
            Some(Tok::P("(")) => {
                self.i += 1;
                let e = self.expr();
                self.p(")");
                e
            }
            Some(Tok::P("-")) => {
                self.i += 1;
                let e = self.atom();
                Expr::Bin(Box::new(Expr::Num(0.)), "-", Box::new(e))
            }
            _ => {
                self.i += 1;
                Expr::Num(0.)
            }
        }
    }
    fn expr(&mut self) -> Expr {
        let mut l = self.atom();
        loop {
            let op = match self.peek() {
                Some(Tok::P(p)) if ["==", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/"].contains(p) => *p,
                _ => return l,
            };
            self.i += 1;
            let r = self.atom();
            l = Expr::Bin(Box::new(l), op, Box::new(r));
        }
    }
    fn block(&mut self) -> Vec<Stmt> {
        let mut out = vec![];
        if self.p("{") {
            while !self.p("}") && self.peek().is_some() {
                self.stmt(&mut out);
            }
        } else {
            self.stmt(&mut out);
        }
        out
    }
    fn simple(&mut self) -> Option<Stmt> {
        let name = self.id()?;
        if name == "float" {
            let v = self.id()?;
            let e = self.p("=").then(|| self.expr());
            return Some(Stmt::Decl(v, e));
        }
        if self.p("++") {
            return Some(Stmt::Assign(name, "+=", Expr::Num(1.)));
        }
        for op in ["+=", "-=", "="] {
            if self.p(op) {
                let e = self.expr();
                return Some(Stmt::Assign(name, op, e));
            }
        }
        None
    }
    fn stmt(&mut self, out: &mut Vec<Stmt>) {
        let Some(Tok::Id(first)) = self.peek().cloned() else {
            self.i += 1;
            return;
        };
        match first.as_str() {
            "if" => {
                self.i += 1;
                self.p("(");
                let c = self.expr();
                self.p(")");
                let then = self.block();
                let mut other = vec![];
                if matches!(self.peek(), Some(Tok::Id(s)) if s == "else") {
                    self.i += 1;
                    other = self.block();
                }
                out.push(Stmt::If(c, then, other));
            }
            "while" => {
                self.i += 1;
                self.p("(");
                let c = self.expr();
                self.p(")");
                let body = self.block();
                out.push(Stmt::While(c, body));
            }
            "for" => {
                self.i += 1;
                self.p("(");
                let init = self.simple().unwrap_or(Stmt::Decl(String::new(), None));
                self.p(";");
                let cond = self.expr();
                self.p(";");
                let step = self.simple().unwrap_or(Stmt::Decl(String::new(), None));
                self.p(")");
                let body = self.block();
                out.push(Stmt::For(Box::new(init), cond, Box::new(step), body));
            }
            "thread" => {
                self.i += 1;
                let n = self.id().unwrap_or_default();
                self.p("(");
                self.p(")");
                self.p(";");
                out.push(Stmt::Thread(n));
            }
            "float" => {
                if let Some(s) = self.simple() {
                    out.push(s);
                }
                self.p(";");
            }
            _ => {
                // `name = expr;`, `name++;`, `wait(x);`, `waitfor($e);`, `$e.cmd(a, b);`, `Func();`
                let save = self.i;
                if let Some(s) = self.simple() {
                    out.push(s);
                    self.p(";");
                    return;
                }
                self.i = save;
                let name = self.id().unwrap_or_default();
                if self.p(".") {
                    let m = self.id().unwrap_or_default();
                    let args = self.args();
                    self.p(";");
                    out.push(Stmt::Method(name, m, args));
                } else if self.p("(") {
                    match name.as_str() {
                        "wait" => {
                            let e = self.expr();
                            self.p(")");
                            self.p(";");
                            out.push(Stmt::Wait(e));
                        }
                        "waitfor" | "waitFor" => {
                            let e = self.id().unwrap_or_default();
                            self.p(")");
                            self.p(";");
                            out.push(Stmt::WaitFor(e));
                        }
                        _ => {
                            let mut depth = 1;
                            while depth > 0 && self.peek().is_some() {
                                match self.peek() {
                                    Some(Tok::P("(")) => depth += 1,
                                    Some(Tok::P(")")) => depth -= 1,
                                    _ => {}
                                }
                                self.i += 1;
                            }
                            self.p(";");
                            out.push(Stmt::Call(name));
                        }
                    }
                } else {
                    self.p(";");
                }
            }
        }
    }
    fn args(&mut self) -> Vec<Arg> {
        let mut out = vec![];
        if !self.p("(") {
            return out;
        }
        while !self.p(")") && self.peek().is_some() {
            match self.peek().cloned() {
                Some(Tok::Str(s)) => {
                    self.i += 1;
                    out.push(Arg::Str(s));
                }
                Some(Tok::Id(s)) if s.starts_with('$') => {
                    self.i += 1;
                    out.push(Arg::Ent(s));
                }
                _ => {
                    let e = self.expr();
                    out.push(Arg::Num(e));
                }
            }
            self.p(",");
        }
        out
    }
}
fn parse(src: &str) -> BTreeMap<String, Vec<Stmt>> {
    let mut p = Parser { t: lex(src), i: 0 };
    let mut fns = BTreeMap::new();
    while p.peek().is_some() {
        if matches!(p.peek(), Some(Tok::Id(s)) if s == "void") {
            p.i += 1;
            let name = p.id().unwrap_or_default();
            p.p("(");
            p.p(")");
            if p.p(";") {
                continue;
            }
            if matches!(p.peek(), Some(Tok::P("{"))) {
                fns.insert(name, p.block());
            }
        } else if matches!(p.peek(), Some(Tok::Id(s)) if s == "float") {
            while p.peek().is_some() && !p.p(";") {
                p.i += 1;
            }
        } else if matches!(p.peek(), Some(Tok::P("{"))) {
            p.skip_until_close();
        } else {
            p.i += 1;
        }
    }
    fns
}

/// One entity's script-visible state.
#[derive(Clone)]
pub struct Entity {
    base: Vec3,
    base_rot: Quat,
    /// Pitch/yaw/roll in degrees (X about Y, Y about Z, Z about X), accumulated.
    pos0: Vec3,
    pos_seg: Option<(f32, f32, Vec3)>,
    ang0: Vec3,
    ang_seg: Option<(f32, f32, Vec3)>,
    vel: Vec3,
    vel_t: f32,
    time: f32,
    parent: Option<String>,
    local: (Vec3, Quat),
    /// True once a script thread has moved, turned or bound this entity.
    pub active: bool,
    pub visible: bool,
    pub solid: bool,
    pub scale: f32,
    pub model: Option<String>,
    pub anim: Option<(String, f32)>,
}
impl Entity {
    pub fn new(base: Vec3, rot: Quat) -> Self {
        Self {
            base,
            base_rot: rot,
            pos0: base,
            pos_seg: None,
            ang0: Vec3::ZERO,
            ang_seg: None,
            vel: Vec3::ZERO,
            vel_t: 0.,
            time: 1.,
            parent: None,
            local: (Vec3::ZERO, Quat::IDENTITY),
            active: false,
            visible: true,
            solid: true,
            scale: 1.,
            model: None,
            anim: None,
        }
    }
    fn busy(&self, now: f32) -> bool {
        self.pos_seg.is_some_and(|(t, d, _)| now < t + d - 1e-4)
            || self.ang_seg.is_some_and(|(t, d, _)| now < t + d - 1e-4)
    }
    fn frac(t0: f32, dur: f32, now: f32) -> f32 {
        if dur <= 0. {
            1.
        } else {
            ((now - t0) / dur).clamp(0., 1.)
        }
    }
    fn free_pos(&self, now: f32) -> Vec3 {
        self.pos0 + self.pos_seg.map_or(Vec3::ZERO, |(t, d, v)| v * Self::frac(t, d, now))
    }
    fn free_ang(&self, now: f32) -> Vec3 {
        self.ang0
            + self.ang_seg.map_or(Vec3::ZERO, |(t, d, v)| v * Self::frac(t, d, now))
            + self.vel * (now - self.vel_t).max(0.)
    }
    fn rot_of(ang: Vec3) -> Quat {
        Quat::from_rotation_z(ang.y.to_radians())
            * Quat::from_rotation_y(ang.x.to_radians())
            * Quat::from_rotation_x(ang.z.to_radians())
    }
    fn push_move(&mut self, now: f32, d: Vec3) {
        match &mut self.pos_seg {
            Some((t, _, v)) if (*t - now).abs() < 1e-4 => *v += d,
            _ => {
                self.pos0 = self.free_pos(now);
                self.pos_seg = Some((now, self.time, d));
            }
        }
    }
    fn push_turn(&mut self, now: f32, d: Vec3) {
        match &mut self.ang_seg {
            Some((t, _, v)) if (*t - now).abs() < 1e-4 => *v += d,
            _ => {
                self.ang0 = self.free_ang(now) - self.vel * (now - self.vel_t).max(0.);
                self.ang_seg = Some((now, self.time, d));
            }
        }
    }
    fn set_vel(&mut self, now: f32, v: Vec3) {
        self.ang0 += self.vel * (now - self.vel_t).max(0.);
        self.vel = v;
        self.vel_t = now;
    }
}

struct Frame {
    body: Vec<Stmt>,
    at: usize,
    looping: Option<(Expr, Option<Stmt>)>,
}
struct Thread {
    stack: Vec<Frame>,
    vars: BTreeMap<String, f32>,
    until: f32,
    waiting: Option<String>,
}

/// Runs the named threads against the given entities.
#[derive(Clone)]
pub struct Machine {
    fns: std::rc::Rc<BTreeMap<String, Vec<Stmt>>>,
    pub ents: BTreeMap<String, Entity>,
    points: std::rc::Rc<BTreeMap<String, Vec3>>,
    threads: Vec<std::rc::Rc<std::cell::RefCell<ThreadState>>>,
    pub now: f32,
    /// Set once a caller has started its delayed threads.
    pub late: bool,
}
struct ThreadState {
    stack: Vec<Frame>,
    vars: BTreeMap<String, f32>,
    until: f32,
    waiting: Option<String>,
    done: bool,
}
impl Clone for Frame {
    fn clone(&self) -> Self {
        Self {
            body: self.body.clone(),
            at: self.at,
            looping: self.looping.clone(),
        }
    }
}
impl Machine {
    pub fn new(src: &str, ents: BTreeMap<String, Entity>, points: BTreeMap<String, Vec3>) -> Self {
        Self {
            fns: std::rc::Rc::new(parse(src)),
            ents,
            points: std::rc::Rc::new(points),
            threads: vec![],
            now: 0.,
            late: false,
        }
    }
    pub fn has(&self, name: &str) -> bool {
        self.fns.contains_key(name)
    }
    pub fn spawn(&mut self, name: &str) {
        let Some(body) = self.fns.get(name) else {
            return;
        };
        self.threads.push(std::rc::Rc::new(std::cell::RefCell::new(ThreadState {
            stack: vec![Frame {
                body: body.clone(),
                at: 0,
                looping: None,
            }],
            vars: BTreeMap::new(),
            until: 0.,
            waiting: None,
            done: false,
        })));
    }
    fn eval(&self, vars: &BTreeMap<String, f32>, e: &Expr) -> f32 {
        match e {
            Expr::Num(n) => *n,
            Expr::Var(v) => vars.get(v).copied().unwrap_or(0.),
            Expr::Bin(a, op, b) => {
                let (a, b) = (self.eval(vars, a), self.eval(vars, b));
                let t = |c: bool| if c { 1. } else { 0. };
                match *op {
                    "+" => a + b,
                    "-" => a - b,
                    "*" => a * b,
                    "/" => a / b,
                    "==" => t(a == b),
                    "!=" => t(a != b),
                    "<" => t(a < b),
                    ">" => t(a > b),
                    "<=" => t(a <= b),
                    _ => t(a >= b),
                }
            }
        }
    }
    /// World pose of an entity at time `t` (follows bound parents).
    pub fn pose(&self, name: &str, t: f32) -> Option<(Vec3, Quat)> {
        self.pose_depth(name, t, 0)
    }
    fn pose_depth(&self, name: &str, t: f32, depth: usize) -> Option<(Vec3, Quat)> {
        let e = self.ents.get(name)?;
        if let Some(p) = e.parent.as_ref().filter(|_| depth < 8) {
            let (pp, pr) = self.pose_depth(p, t, depth + 1)?;
            // FUN_1006c420 (bind) stores the master and a local origin/angles; moves and turns
            // issued while bound (pincher open/close, arm1 swing) act on that local transform.
            let turn = Entity::rot_of(e.free_ang(t)) * e.local.1;
            return Some((pp + pr * (e.local.0 + e.free_pos(t)), (pr * turn).normalize()));
        }
        Some((e.free_pos(t), (Entity::rot_of(e.free_ang(t)) * e.base_rot).normalize()))
    }
    fn entity_names(&self, token: &str) -> Vec<String> {
        let n = token.trim_start_matches('$');
        if self.ents.contains_key(n) {
            vec![n.to_owned()]
        } else {
            vec![]
        }
    }
    fn method(&mut self, vars: &BTreeMap<String, f32>, target: &str, m: &str, args: &[Arg]) {
        let now = self.now;
        let num = |s: &Self, i: usize| match args.get(i) {
            Some(Arg::Num(e)) => s.eval(vars, e),
            _ => 0.,
        };
        for name in self.entity_names(target) {
            if matches!(m, "warpto" | "bind" | "unbind") || m.starts_with("move") || m.starts_with("rotate") {
                self.ents.get_mut(&name).unwrap().active = true;
            }
            match m {
                "time" => {
                    let t = num(self, 0);
                    self.ents.get_mut(&name).unwrap().time = t.max(0.0);
                }
                "moveNorth" | "moveSouth" | "moveEast" | "moveWest" | "moveUp" | "moveDown" => {
                    let a = num(self, 0);
                    let d = match m {
                        "moveNorth" => vec3(0., a, 0.),
                        "moveSouth" => vec3(0., -a, 0.),
                        "moveEast" => vec3(a, 0., 0.),
                        "moveWest" => vec3(-a, 0., 0.),
                        "moveUp" => vec3(0., 0., a),
                        _ => vec3(0., 0., -a),
                    };
                    self.ents.get_mut(&name).unwrap().push_move(now, d);
                }
                "rotateXup" | "rotateXdown" | "rotateYup" | "rotateYdown" | "rotateZup" | "rotateZdown" => {
                    let a = num(self, 0) * if m.ends_with("down") { -1. } else { 1. };
                    let d = match &m[6..7] {
                        "X" => vec3(a, 0., 0.),
                        "Y" => vec3(0., a, 0.),
                        _ => vec3(0., 0., a),
                    };
                    self.ents.get_mut(&name).unwrap().push_turn(now, d);
                }
                "rotateX" | "rotateY" | "rotateZ" => {
                    let a = num(self, 0);
                    let e = self.ents.get_mut(&name).unwrap();
                    let mut v = e.vel;
                    match m {
                        "rotateX" => v.x = a,
                        "rotateY" => v.y = a,
                        _ => v.z = a,
                    }
                    e.set_vel(now, v);
                }
                "warpto" => {
                    if let Some(Arg::Str(s)) = args.first() {
                        if let Some(p) = self.points.get(s.trim_start_matches('$')).copied() {
                            let e = self.ents.get_mut(&name).unwrap();
                            e.pos0 = p;
                            e.pos_seg = None;
                            e.parent = None;
                        }
                    }
                }
                "bind" => {
                    if let Some(Arg::Ent(p)) = args.first() {
                        let p = p.trim_start_matches('$').to_owned();
                        if self.ents.contains_key(&p) && p != name {
                            if let (Some((cp, cr)), Some((pp, pr))) = (self.pose(&name, now), self.pose(&p, now)) {
                                let inv = pr.inverse();
                                let e = self.ents.get_mut(&name).unwrap();
                                e.local = (inv * (cp - pp), (inv * cr).normalize());
                                e.parent = Some(p);
                                // Subsequent motion is relative to the master.
                                e.pos0 = Vec3::ZERO;
                                e.pos_seg = None;
                                e.ang0 = Vec3::ZERO;
                                e.ang_seg = None;
                                e.vel = Vec3::ZERO;
                            }
                        }
                    }
                }
                "unbind" => {
                    if let Some((p, r)) = self.pose(&name, now) {
                        let e = self.ents.get_mut(&name).unwrap();
                        e.parent = None;
                        e.pos0 = p;
                        e.pos_seg = None;
                        e.base_rot = r;
                        e.ang0 = Vec3::ZERO;
                        e.ang_seg = None;
                        e.vel = Vec3::ZERO;
                    }
                }
                "show" => self.ents.get_mut(&name).unwrap().visible = true,
                "hide" => self.ents.get_mut(&name).unwrap().visible = false,
                "notsolid" => self.ents.get_mut(&name).unwrap().solid = false,
                "solid" => self.ents.get_mut(&name).unwrap().solid = true,
                "scale" => {
                    let s = num(self, 0);
                    self.ents.get_mut(&name).unwrap().scale = s;
                }
                "model" => {
                    if let Some(Arg::Str(s)) = args.first() {
                        self.ents.get_mut(&name).unwrap().model = Some(s.trim_end_matches(".tik").to_owned());
                    }
                }
                "anim" => {
                    if let Some(Arg::Str(s)) = args.first() {
                        self.ents.get_mut(&name).unwrap().anim = Some((s.clone(), now));
                    }
                }
                _ => {}
            }
        }
    }
    /// Run every runnable thread at the current time until it blocks.
    fn run(&mut self) {
        let mut i = 0;
        while i < self.threads.len() {
            let th = self.threads[i].clone();
            i += 1;
            let mut th = th.borrow_mut();
            if th.done {
                continue;
            }
            if let Some(w) = th.waiting.clone() {
                let busy = self.ents.get(&w).is_some_and(|e| e.busy(self.now));
                if busy {
                    continue;
                }
                th.waiting = None;
            }
            if self.now + 1e-4 < th.until {
                continue;
            }
            let mut steps = 0;
            'run: while steps < MAX_STEPS {
                steps += 1;
                let Some(top) = th.stack.last_mut() else {
                    th.done = true;
                    break;
                };
                if top.at >= top.body.len() {
                    // End of a block: loop or return.
                    if let Some((cond, step)) = top.looping.clone() {
                        let vars_snapshot = th.vars.clone();
                        let mut vars = vars_snapshot;
                        if let Some(Stmt::Assign(n, op, e)) = step {
                            let v = self.eval(&vars, &e);
                            let cur = vars.get(&n).copied().unwrap_or(0.);
                            vars.insert(n, if op == "+=" { cur + v } else if op == "-=" { cur - v } else { v });
                        }
                        th.vars = vars;
                        if self.eval(&th.vars, &cond) != 0. {
                            th.stack.last_mut().unwrap().at = 0;
                            continue;
                        }
                    }
                    th.stack.pop();
                    continue;
                }
                let stmt = top.body[top.at].clone();
                top.at += 1;
                match stmt {
                    Stmt::Decl(n, e) => {
                        let v = e.map_or(0., |e| self.eval(&th.vars, &e));
                        th.vars.insert(n, v);
                    }
                    Stmt::Assign(n, op, e) => {
                        let v = self.eval(&th.vars, &e);
                        let cur = th.vars.get(&n).copied().unwrap_or(0.);
                        th.vars.insert(n, match op {
                            "+=" => cur + v,
                            "-=" => cur - v,
                            _ => v,
                        });
                    }
                    Stmt::If(c, a, b) => {
                        let body = if self.eval(&th.vars, &c) != 0. { a } else { b };
                        th.stack.push(Frame { body, at: 0, looping: None });
                    }
                    Stmt::While(c, body) => {
                        if self.eval(&th.vars, &c) != 0. {
                            th.stack.push(Frame { body, at: 0, looping: Some((c, None)) });
                        }
                    }
                    Stmt::For(init, c, step, body) => {
                        if let Stmt::Assign(n, _, e) = *init {
                            let v = self.eval(&th.vars, &e);
                            th.vars.insert(n, v);
                        }
                        if self.eval(&th.vars, &c) != 0. {
                            th.stack.push(Frame { body, at: 0, looping: Some((c, Some(*step))) });
                        }
                    }
                    Stmt::Thread(n) => {
                        // Spawned threads start in the same tick, after the ones already queued.
                        if let Some(body) = self.fns.get(&n) {
                            self.threads.push(std::rc::Rc::new(std::cell::RefCell::new(ThreadState {
                                stack: vec![Frame { body: body.clone(), at: 0, looping: None }],
                                vars: BTreeMap::new(),
                                until: 0.,
                                waiting: None,
                                done: false,
                            })));
                        }
                    }
                    Stmt::Call(n) => {
                        if let Some(body) = self.fns.get(&n) {
                            th.stack.push(Frame { body: body.clone(), at: 0, looping: None });
                        }
                    }
                    Stmt::Wait(e) => {
                        th.until = self.now + self.eval(&th.vars, &e);
                        break 'run;
                    }
                    Stmt::WaitFor(e) => {
                        let n = e.trim_start_matches('$').to_owned();
                        if self.ents.get(&n).is_some_and(|x| x.busy(self.now)) {
                            th.waiting = Some(n);
                            break 'run;
                        }
                    }
                    Stmt::Method(t, m, a) => {
                        let vars = th.vars.clone();
                        self.method(&vars, &t, &m, &a);
                    }
                }
            }
            if steps >= MAX_STEPS {
                // A thread that never yields would stall the level; stop it.
                th.done = true;
            }
        }
    }
    /// Advance whole server ticks up to and including `t` (scripts only act on ticks).
    pub fn advance_to(&mut self, t: f32) {
        while self.now + TICK <= t + 1e-4 {
            self.now += TICK;
            self.run();
        }
    }
    /// Start the entry thread(s) at the current time and run them to their first block.
    pub fn start(&mut self, names: &[&str]) {
        for n in names {
            self.spawn(n);
        }
        self.run();
    }
}
