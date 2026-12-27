//! Input, camera and animation. Platform shells only talk to [`Game`].

use crate::film::Film;
use crate::fx::Fx;
use crate::grid::{Grid, NONE};
use crate::lessons;
use crate::life::{Life, Mood};
use crate::mesh::{self, build_chunk, Season, Spots, Style, GROUND, PALETTE, REACH, STOREY};
use crate::render::{Quality, Renderer, Sky, View, POPS};
use crate::town::{from_code, to_code, Edit, Town, COLORS, LEVELS};
use crate::weather::{Eye, Forecast, Weather};
use crate::{hash, Rng};
use glam::{vec2, vec3, Mat4, Vec2, Vec3};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const FOV: f32 = 0.62;
const TAP_SLOP_DP: f32 = 11.0;
const HOLD_SECONDS: f32 = 0.38;
/// A finger that went further than this is a slow drag, not a long press.
const HOLD_SLOP_DP: f32 = 5.0;
/// Two fingers moving the view always turn a bit, only a clear twist counts.
const TWIST_SLOP: f32 = 0.16;
/// How far a roof reaches above its block, for picking.
const ROOF_PICK: f32 = 0.3;

/// Combinations of quality tier and render scale, best first.
const STEPS: [(u8, f32); 8] =
    [(3, 1.0), (2, 1.0), (2, 0.85), (1, 0.85), (1, 0.7), (0, 0.7), (0, 0.55), (0, 0.45)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Place { level: u8, color: u8 },
    Remove { level: u8 },
    Splash,
    /// A long press removed a block, worth a short vibration.
    Hold,
    /// Something from the tutorial was done for the first time.
    Learned(u8),
}

struct Pointer {
    id: i32,
    pos: Vec2,
    start: Vec2,
    age: f32,
}

#[derive(PartialEq, Clone, Copy)]
enum Gesture {
    None,
    /// Finger is down, may become a tap, a hold or a drag.
    Press,
    Orbit,
    Pinch,
    /// One finger left after a pinch, may go on as a drag.
    Rest,
    /// Ignore everything until all fingers are up.
    Done,
}

#[derive(Clone, Copy)]
pub(crate) struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
}

impl Camera {
    fn dir(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        vec3(sy * cp, sp, cy * cp)
    }
    fn eye(&self) -> Vec3 {
        self.target + self.dir() * self.dist
    }
    fn right(&self) -> Vec3 {
        vec3(self.yaw.cos(), 0.0, -self.yaw.sin())
    }
    fn vp(&self, aspect: f32) -> Mat4 {
        // Keep the horizontal extent usable on tall phones.
        let fov = if aspect < 1.0 { 2.0 * ((FOV * 0.5).tan() / aspect.max(0.62)).atan() } else { FOV };
        Mat4::perspective_rh_gl(fov, aspect, 0.4, 460.0) * Mat4::look_at_rh(self.eye(), self.target, Vec3::Y)
    }
}

struct Pop {
    at: Vec3,
    age: f32,
    added: bool,
}

impl Pop {
    const LIFE: f32 = 0.75;
    fn strength(&self) -> f32 {
        let t = self.age;
        let end = 1.0 - (t / Self::LIFE).powi(3);
        if self.added {
            -0.62 * (-t * 8.0).exp() * (t * 21.0).cos() * end
        } else {
            0.16 * (-t * 8.0).exp() * (t * 24.0).sin() * end
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Target {
    pub cell: u32,
    pub level: i32,
}

pub struct Hit {
    /// Block under the finger, if any.
    pub block: Option<Target>,
    /// Free place next to it.
    pub free: Option<Target>,
}

pub struct Game {
    pub(crate) grid: Grid,
    pub(crate) town: Town,
    pub(crate) renderer: Option<Renderer>,
    queue: VecDeque<u32>,
    queued: Vec<bool>,
    style: Style,
    weather: Weather,
    pub(crate) life: Life,
    spots: Vec<Spots>,
    all_perches: Vec<Vec3>,
    all_chimneys: Vec<Vec3>,
    pub(crate) cam: Camera,
    pub(crate) goal: Camera,
    spin: Vec2,
    /// Angle between two fingers since they touched.
    twist: f32,
    pointers: Vec<Pointer>,
    gesture: Gesture,
    cursor: Option<(Target, f32)>,
    pops: Vec<Pop>,
    pub(crate) fx: Fx,
    events: VecDeque<Event>,
    pub(crate) size: (i32, i32),
    density: f32,
    time: f32,
    idle: f32,
    day: f32,
    day_goal: f32,
    color: u8,
    erase: bool,
    step: usize,
    auto_quality: bool,
    slow: (u32, u32),
    frames: u32,
    /// Bit mask of finished lessons, the one being taught, its next block.
    known: u32,
    pub(crate) lesson: Option<u8>,
    ghost: Option<Target>,
    focus: Option<u32>,
    looked: f32,
    /// Set on every change, cleared by [`Game::take_unsaved`].
    unsaved: bool,
    pub(crate) film: Option<Film>,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    pub fn new() -> Game {
        let grid = Grid::new();
        let chunks = grid.chunk_cells.len();
        let town = Town::new(grid.cells.len());
        let cam = Camera { target: vec3(0.0, 0.6, 0.0), yaw: 0.6, pitch: 0.62, dist: 15.0 };
        Game {
            grid,
            town,
            renderer: None,
            queue: VecDeque::new(),
            queued: vec![false; chunks],
            style: Style::default(),
            weather: Weather::default(),
            life: Life::default(),
            spots: (0..chunks).map(|_| Spots::default()).collect(),
            all_perches: Vec::new(),
            all_chimneys: Vec::new(),
            cam: Camera { dist: 26.0, pitch: 0.35, yaw: 0.2, ..cam },
            goal: cam,
            spin: Vec2::ZERO,
            twist: 0.0,
            pointers: Vec::new(),
            gesture: Gesture::None,
            cursor: None,
            pops: Vec::new(),
            fx: Fx::default(),
            events: VecDeque::new(),
            size: (1, 1),
            density: 1.0,
            time: 0.0,
            idle: 0.0,
            day: 0.42,
            day_goal: 0.42,
            color: 0,
            erase: false,
            step: 1,
            auto_quality: true,
            slow: (0, 0),
            frames: 0,
            known: 0,
            lesson: None,
            ghost: None,
            focus: None,
            looked: 0.0,
            unsaved: false,
            film: None,
        }
    }

    // ---- surface --------------------------------------------------------

    /// Has to be called with a current context, also after the context was lost.
    ///
    /// # Safety
    /// `gl` must be loaded from the current OpenGL ES context.
    pub unsafe fn attach(&mut self, gl: glow::Context) -> Result<(), String> {
        self.renderer = Some(Renderer::new(gl, self.grid.chunk_cells.len(), Quality::tier(STEPS[self.step].0))?);
        self.rebuild_all();
        // Its textures are gone.
        self.film_end();
        Ok(())
    }

    /// `density` is the number of pixels per dp in the coordinates of touch events.
    pub fn resize(&mut self, w: i32, h: i32) {
        self.size = (w.max(1), h.max(1));
    }

    pub fn set_density(&mut self, d: f32) {
        self.density = d.max(0.1);
    }

    /// Recommended resolution relative to the screen.
    pub fn render_scale(&self) -> f32 {
        STEPS[self.step].1
    }

    /// Position in the quality ladder, to be stored between sessions.
    pub fn quality_step(&self) -> usize {
        self.step
    }

    /// 0 low, 1 medium, 2 high, 3 ultra; `None` adapts to the speed of the device.
    pub fn set_quality(&mut self, tier: Option<u8>, start_step: usize) {
        self.auto_quality = tier.is_none();
        self.step = match tier {
            None => start_step.min(STEPS.len() - 1),
            Some(t) => [5, 3, 1, 0][t.min(3) as usize],
        };
        self.slow = (0, 0);
        self.apply_quality();
    }

    fn apply_quality(&mut self) {
        if let Some(r) = &mut self.renderer {
            // Programs which compiled before compile again.
            let _ = r.set_quality(Quality::tier(STEPS[self.step].0));
        }
    }

    // ---- town -----------------------------------------------------------

    /// The town of the player, also while a film shows it growing.
    fn real(&self) -> &Town {
        self.film.as_ref().map_or(&self.town, |f| &f.town)
    }

    pub fn save(&self) -> Vec<u8> {
        self.real().save()
    }

    pub fn load(&mut self, data: &[u8]) -> bool {
        match Town::load(self.grid.cells.len(), data) {
            Some(t) => {
                self.replace(t);
                true
            }
            None => false,
        }
    }

    pub fn code(&self) -> String {
        to_code(&self.real().save())
    }

    pub fn load_code(&mut self, s: &str) -> bool {
        let ok = from_code(s).is_some_and(|d| self.load(&d));
        self.unsaved |= ok;
        ok
    }

    pub fn clear(&mut self) {
        self.replace(Town::new(self.grid.cells.len()));
    }

    fn replace(&mut self, t: Town) {
        self.film_end();
        self.town = t;
        self.town.update_gardens(&self.grid);
        self.focus = None;
        self.new_scene();
        self.suggest();
        self.frame_town();
    }

    /// Forgets everything that moved in the old town.
    pub(crate) fn new_scene(&mut self) {
        self.pops.clear();
        self.fx.clear();
        self.life.clear();
        self.life.town_changed(&self.grid, &self.town);
        self.cursor = None;
        self.ghost = None;
        self.pointers.clear();
        self.gesture = Gesture::None;
        self.spin = Vec2::ZERO;
        self.idle = 0.0;
        self.rebuild_all();
    }

    /// Moves the camera so that the town is in the middle.
    pub(crate) fn frame_town(&mut self) {
        let (mut lo, mut hi, mut top) = (Vec2::MAX, Vec2::MIN, 0);
        for (i, c) in self.grid.cells.iter().enumerate() {
            let t = self.town.top(i as u32);
            if t >= 0 {
                lo = lo.min(c.center);
                hi = hi.max(c.center);
                top = top.max(t);
            }
        }
        if lo.x > hi.x {
            (lo, hi) = (Vec2::ZERO, Vec2::ZERO);
        }
        let c = (lo + hi) * 0.5;
        self.goal.target = vec3(c.x, 0.6 + top as f32 * 0.22, c.y);
        // Upright screens are narrow and the palette covers their left edge.
        let room = if self.size.0 < self.size.1 { 1.5 } else { 1.15 };
        self.goal.dist = ((hi - lo).length() * room + top as f32 * 0.7).clamp(14.0, 58.0);
        let snap = self.cam.target.distance(self.goal.target) > 30.0;
        if snap {
            self.cam.target = self.goal.target;
        }
    }

    pub fn blocks(&self) -> usize {
        self.real().count
    }

    pub fn take_unsaved(&mut self) -> bool {
        std::mem::take(&mut self.unsaved)
    }

    pub fn can_undo(&self) -> bool {
        self.town.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.town.can_redo()
    }

    pub fn undo(&mut self) {
        self.film_end();
        let e = self.town.undo();
        self.changed(e);
    }

    pub fn redo(&mut self) {
        self.film_end();
        let e = self.town.redo();
        self.changed(e);
    }

    pub fn place(&mut self, t: Target) -> bool {
        let e = self.town.set(t.cell, t.level, self.color + 1);
        self.changed(e);
        if e.is_some() {
            self.learned(lessons::around(&self.grid, &self.town, t.cell));
        }
        e.is_some()
    }

    pub fn remove(&mut self, t: Target) -> bool {
        let e = self.town.set(t.cell, t.level, 0);
        self.changed(e);
        if e.is_some() {
            self.learned(1 << lessons::REMOVE);
        }
        e.is_some()
    }

    fn changed(&mut self, e: Option<Edit>) {
        let Some(e) = e else { return };
        self.unsaved = true;
        self.idle = 0.0;
        let l = i32::from(e.level);
        let added = e.new != 0;
        let at = self.pop(e.cell, l, added);
        if added {
            self.events.push_back(Event::Place { level: e.level, color: e.new - 1 });
        } else {
            self.events.push_back(Event::Remove { level: e.level });
            self.fx.crumble(at + Vec3::Y * 0.4, PALETTE[e.old as usize - 1].0);
        }
        if l == 0 {
            self.events.push_back(Event::Splash);
            self.fx.splash(at);
        }
        if !self.all_perches.is_empty() {
            self.fx.startle(at + Vec3::Y * 0.5, &self.all_perches, self.time);
        }
        self.life.town_changed(&self.grid, &self.town);
        self.life.react(at + Vec3::Y * 0.4, &self.spots);
        // Rebuild the edited chunk first, its surroundings may follow a frame later.
        let mut near = self.grid.around(e.cell, REACH);
        near.extend(self.town.update_gardens(&self.grid));
        for c in near.into_iter().rev() {
            self.queue_chunk(c);
        }
        self.focus = Some(e.cell);
        self.suggest();
    }

    /// Makes the surroundings of a block wobble, returns the middle of its floor.
    pub(crate) fn pop(&mut self, cell: u32, l: i32, added: bool) -> Vec3 {
        let c = self.grid.cells[cell as usize].center;
        let at = vec3(c.x, if l == 0 { 0.0 } else { mesh::floor(l) }, c.y);
        if self.pops.len() == POPS {
            self.pops.remove(0);
        }
        self.pops.push(Pop { at, age: 0.0, added });
        at
    }

    /// The chunk of this cell is the next one to be rebuilt.
    pub(crate) fn queue_chunk(&mut self, cell: u32) {
        let k = self.grid.cells[cell as usize].chunk;
        if self.queue.front() == Some(&k) {
            return;
        }
        if std::mem::replace(&mut self.queued[k as usize], true) {
            self.queue.retain(|&q| q != k);
        }
        self.queue.push_front(k);
    }

    // ---- tutorial -------------------------------------------------------

    /// `known` are the lessons which were finished before, as a bit mask.
    pub fn teach(&mut self, known: u32, lesson: Option<u8>) {
        self.known = known;
        self.lesson = lesson.filter(|&l| l < lessons::COUNT);
        self.looked = 0.0;
        self.idle = 0.0;
        self.suggest();
    }

    /// The block which the current lesson asks for.
    pub fn ghost(&self) -> Option<Target> {
        self.ghost
    }

    fn learned(&mut self, mask: u32) {
        let new = mask & !self.known;
        self.known |= new;
        for l in (0..lessons::COUNT).filter(|l| new >> l & 1 == 1) {
            self.events.push_back(Event::Learned(l));
            if self.lesson == Some(l) {
                self.lesson = None;
                self.ghost = None;
            }
        }
    }

    pub(crate) fn suggest(&mut self) {
        self.ghost = None;
        let Some(lesson) = self.lesson else { return };
        let t = self.goal.target;
        let Some(focus) = self.focus.or_else(|| self.grid.cell_at(vec2(t.x, t.z))) else { return };
        let block = match lesson {
            lessons::REMOVE => {
                let c = self.grid.around(focus, 5).into_iter().find(|&c| self.town.top(c) >= 0);
                c.map(|c| (c, self.town.top(c)))
            }
            lessons::LOOK => None,
            _ => {
                let side = vec2(self.goal.yaw.sin(), self.goal.yaw.cos());
                lessons::next(&self.grid, &self.town, lesson, focus, self.color + 1, side)
            }
        };
        self.ghost = block.map(|(cell, level)| Target { cell, level });
    }

    fn rebuild_all(&mut self) {
        let t = self.goal.target;
        let mut all: Vec<u32> = (0..self.grid.chunk_cells.len() as u32).collect();
        all.sort_by_key(|&k| (self.grid.chunk_center[k as usize].distance(vec2(t.x, t.z)) * 100.0) as i32);
        self.queued.fill(true);
        self.queue = all.into();
    }

    pub(crate) fn rebuild(&mut self, budget: Duration) {
        if self.queue.is_empty() {
            return;
        }
        let Some(r) = &mut self.renderer else { return };
        let start = Instant::now();
        while let Some(k) = self.queue.pop_front() {
            let k = k as usize;
            self.queued[k] = false;
            let m = build_chunk(&self.grid, &self.town, self.style, k);
            r.upload(k, &m);
            self.spots[k] = m.spots;
            if start.elapsed() > budget {
                break;
            }
        }
        self.all_perches = self.spots.iter().flat_map(|s| &s.perches).copied().collect();
        self.all_chimneys = self.spots.iter().flat_map(|s| &s.chimneys).copied().collect();
        self.life.walls_changed(&self.spots);
    }

    /// Builds a random little town around the center.
    pub fn surprise(&mut self, seed: u32) {
        let mut t = Town::new(self.grid.cells.len());
        let mut r = Rng(seed);
        let mid = self.grid.cell_at(Vec2::ZERO).unwrap_or(0);
        let hills: Vec<(Vec2, f32, f32)> = (0..5)
            .map(|_| {
                let a = r.f() * std::f32::consts::TAU;
                (Vec2::from_angle(a) * r.range(0.0, 7.0), r.range(2.2, 4.5), r.range(1.5, 5.5))
            })
            .collect();
        let colors: Vec<u8> = (0..5).map(|_| 1 + r.below(COLORS) as u8).collect();
        for c in self.grid.around(mid, 13) {
            let p = self.grid.cells[c as usize].center;
            let h: f32 = hills.iter().map(|(q, w, h)| h * (-(p.distance(*q) / w).powi(2)).exp()).sum();
            if h < 0.35 {
                continue;
            }
            // Neighbouring cells often share a colour, which joins them into bigger houses.
            let block = hash((p.x / 2.3).floor() as i32 as u32, (p.y / 2.3).floor() as i32 as u32, seed);
            let color = colors[block as usize % colors.len()];
            t.set(c, 0, color);
            let street = hash(c, seed, 3) % 100 < 34 || h < 0.8;
            if !street {
                let top = (h * r.range(0.7, 1.15)).round() as i32;
                let open = top > 2 && hash(c, seed, 4) % 7 == 0;
                for l in 1..=top.min(LEVELS as i32 - 1) {
                    if !(open && l == 1) {
                        t.set(c, l, color);
                    }
                }
            } else if h > 1.6 && hash(c, seed, 5) % 6 == 0 {
                t.set(c, 2, color);
            }
        }
        self.add_landmarks(&mut t, &mut r);
        let t = Town::load(self.grid.cells.len(), &t.save()).unwrap_or(t);
        self.replace(t);
        self.unsaved = true;
    }

    /// Some of the special buildings on the shore of a new town.
    fn add_landmarks(&self, t: &mut Town, r: &mut Rng) {
        let shore: Vec<u32> = (0..self.grid.cells.len() as u32)
            .filter(|&c| t.top(c) >= 0 && self.grid.cells[c as usize].nbrs.iter().any(|&n| t.top(n) < 0))
            .collect();
        if shore.is_empty() {
            return;
        }
        for lesson in [lessons::LIGHTHOUSE, lessons::WINDMILL, lessons::PIER, lessons::PIER] {
            let focus = shore[r.below(shore.len())];
            let side = self.grid.cells[focus as usize].center.normalize_or(Vec2::Y);
            let color = if lesson == lessons::LIGHTHOUSE { 1 } else { 1 + r.below(COLORS) as u8 };
            for _ in 0..14 {
                let Some((c, l)) = lessons::next(&self.grid, t, lesson, focus, color, side) else { break };
                t.set(c, l, color);
                if lessons::around(&self.grid, t, c) >> lesson & 1 == 1 {
                    break;
                }
            }
        }
    }

    // ---- settings -------------------------------------------------------

    pub fn set_color(&mut self, c: u8) {
        self.color = c.min(COLORS as u8 - 1);
        self.erase = false;
        self.suggest();
    }

    pub fn set_erase(&mut self, on: bool) {
        self.erase = on;
    }

    /// Time of day between 0 and 1.
    pub fn set_day(&mut self, t: f32, at_once: bool) {
        self.day_goal = t.clamp(0.0, 1.0);
        if at_once {
            self.day = self.day_goal;
        }
        self.idle = 0.0;
    }

    /// Season, weather and whether people decorate their houses.
    pub fn set_world(&mut self, season: Season, forecast: Forecast, festive: bool, at_once: bool) {
        self.weather.set(season, forecast);
        if at_once {
            self.weather.settle();
        }
        let style = Style { season, festive };
        if style != self.style {
            self.style = style;
            self.rebuild_all();
        }
        self.idle = 0.0;
    }

    /// Makes the weather different every day.
    pub fn seed(&mut self, seed: u32) {
        self.weather.seed(seed);
    }

    pub fn set_view(&mut self, yaw: f32, pitch: f32, dist: f32) {
        self.goal = Camera { yaw, pitch, dist, ..self.goal };
        self.cam = self.goal;
    }

    /// True while something apart from the water moves.
    pub fn is_active(&self) -> bool {
        self.film.is_some() || self.idle < 2.5 || !self.queue.is_empty()
    }

    pub fn poll_event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    // ---- input ----------------------------------------------------------

    pub fn touch_down(&mut self, id: i32, x: f32, y: f32) {
        if self.film.is_some() {
            return;
        }
        self.idle = 0.0;
        self.spin = Vec2::ZERO;
        self.twist = 0.0;
        let pos = vec2(x, y);
        self.pointers.retain(|p| p.id != id);
        self.pointers.push(Pointer { id, pos, start: pos, age: 0.0 });
        self.gesture = match self.pointers.len() {
            1 => Gesture::Press,
            2 if self.gesture != Gesture::Done => Gesture::Pinch,
            _ => Gesture::Done,
        };
        self.cursor = None;
        if self.gesture == Gesture::Press {
            if let Some(h) = self.pick(pos) {
                let t = if self.erase { h.block } else { h.free };
                self.cursor = t.map(|t| (t, 1.0));
            }
        }
    }

    pub fn touch_move(&mut self, id: i32, x: f32, y: f32) {
        let pos = vec2(x, y);
        let Some(i) = self.pointers.iter().position(|p| p.id == id) else { return };
        let old = self.pointers[i].pos;
        if old == pos {
            return;
        }
        self.idle = 0.0;
        self.pointers[i].pos = pos;
        let d = (pos - old) / self.density;
        if matches!(self.gesture, Gesture::Press | Gesture::Rest) && pos.distance(self.pointers[i].start) > TAP_SLOP_DP * self.density {
            self.gesture = Gesture::Orbit;
            self.cursor = None;
        }
        if self.lesson == Some(lessons::LOOK) && self.gesture != Gesture::Press {
            self.looked += d.length();
            if self.looked > 260.0 {
                self.learned(1 << lessons::LOOK);
            }
        }
        match self.gesture {
            Gesture::Orbit => self.orbit(d),
            Gesture::Pinch if self.pointers.len() == 2 => {
                let o = self.pointers[1 - i].pos;
                let (a, b) = (old - o, pos - o);
                if a.length() > 1.0 && b.length() > 1.0 {
                    self.zoom(a.length() / b.length());
                    let turn = a.angle_to(b);
                    if self.twist.abs() > TWIST_SLOP {
                        self.goal.yaw += turn;
                    } else {
                        self.twist += turn;
                    }
                }
                self.pan(d * 0.5);
            }
            _ => {}
        }
    }

    pub fn touch_up(&mut self, id: i32, cancelled: bool) {
        self.idle = 0.0;
        let Some(i) = self.pointers.iter().position(|p| p.id == id) else { return };
        let p = self.pointers.remove(i);
        if self.gesture == Gesture::Press && !cancelled {
            self.tap(p.pos);
        }
        self.gesture = match self.pointers.as_mut_slice() {
            [] => Gesture::None,
            [last] if self.gesture == Gesture::Pinch => {
                last.start = last.pos;
                Gesture::Rest
            }
            _ => Gesture::Done,
        };
    }

    /// Builds or removes a block at a screen position.
    pub fn tap(&mut self, pos: Vec2) {
        let hit = self.pick(pos);
        let target = hit.and_then(|h| if self.erase { h.block } else { h.free });
        if let Some(t) = target {
            let _ = if self.erase { self.remove(t) } else { self.place(t) };
        }
        self.cursor = target.map(|t| (t, 0.99));
    }

    pub fn orbit(&mut self, dp: Vec2) {
        let d = vec2(-dp.x * 0.0085, dp.y * 0.0065);
        self.goal.yaw += d.x;
        self.goal.pitch = (self.goal.pitch + d.y).clamp(0.09, 1.5);
        self.spin = self.spin.lerp(d * 60.0, 0.35);
        self.idle = 0.0;
    }

    pub fn zoom(&mut self, k: f32) {
        self.goal.dist = (self.goal.dist * k).clamp(4.5, 60.0);
        self.idle = 0.0;
    }

    pub fn pan(&mut self, dp: Vec2) {
        let per_dp = 2.0 * self.goal.dist * (FOV * 0.5).tan() / (self.size.1 as f32 / self.density) * 1.15;
        let g = &mut self.goal;
        let forward = vec3(-g.yaw.sin(), 0.0, -g.yaw.cos());
        // Looking along the water moves up and down, looking from above moves forward.
        let s = ((g.pitch - 0.2) / 0.32).clamp(0.0, 1.0);
        let m = -g.right() * dp.x + forward * (dp.y * s / g.pitch.sin().max(0.4)) + Vec3::Y * (dp.y * (1.0 - s));
        g.target += m * per_dp;
        let flat = vec2(g.target.x, g.target.z).clamp_length_max(self.grid.radius);
        g.target = vec3(flat.x, g.target.y.clamp(0.2, LEVELS as f32 * STOREY), flat.y);
        self.idle = 0.0;
    }

    /// Finds the block under a screen position and the place where a new one would go.
    pub fn pick(&self, pos: Vec2) -> Option<Hit> {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let ndc = vec2(pos.x / w * 2.0 - 1.0, 1.0 - pos.y / h * 2.0);
        let inv = self.cam.vp(w / h).inverse();
        let a = inv.project_point3(vec3(ndc.x, ndc.y, -1.0));
        let b = inv.project_point3(vec3(ndc.x, ndc.y, 1.0));
        self.cast(a, (b - a).normalize())
    }

    fn block_at(&self, p: Vec3) -> Option<Target> {
        let cell = self.grid.cell_at(vec2(p.x, p.z))?;
        let l = if p.y < GROUND { 0 } else { ((p.y - GROUND) / STOREY) as i32 + 1 };
        if self.town.solid(cell, l) {
            return Some(Target { cell, level: l });
        }
        let roof = l >= 2 && self.town.solid(cell, l - 1) && p.y < mesh::ceil(l - 1) + ROOF_PICK;
        roof.then_some(Target { cell, level: l - 1 })
    }

    pub fn cast(&self, o: Vec3, d: Vec3) -> Option<Hit> {
        const STEP: f32 = 0.07;
        let end = if d.y < -1e-4 { -o.y / d.y } else { 160.0 };
        let top = LEVELS as f32 * STOREY + 2.0;
        let mut t = if o.y > top && d.y < 0.0 { (top - o.y) / d.y } else { 0.0 };
        // A suggested block can be touched as if it was already there.
        let ghost = self.ghost.filter(|g| !self.erase && !self.town.solid(g.cell, g.level));
        while t < end.min(200.0) {
            if let Some(g) = ghost {
                let p = o + d * t;
                let inside = p.y >= mesh::floor(g.level).max(0.0) && p.y < mesh::ceil(g.level);
                if inside && self.grid.cell_at(vec2(p.x, p.z)) == Some(g.cell) {
                    return Some(Hit { block: None, free: ghost });
                }
            }
            if let Some(b) = self.block_at(o + d * t) {
                let free = self.entered_through(b, o, d);
                return Some(Hit { block: Some(b), free });
            }
            t += STEP;
        }
        if d.y >= -1e-4 {
            return None;
        }
        let p = o + d * end;
        let cell = self.grid.cell_at(vec2(p.x, p.z))?;
        let block = self.town.solid(cell, 0).then_some(Target { cell, level: 0 });
        let free = block.is_none().then_some(Target { cell, level: 0 });
        Some(Hit { block, free })
    }

    /// The free place on the other side of the face through which a ray enters a block.
    fn entered_through(&self, b: Target, o: Vec3, d: Vec3) -> Option<Target> {
        let cell = &self.grid.cells[b.cell as usize];
        let roof = b.level >= 1 && !self.town.solid(b.cell, b.level + 1);
        let top = mesh::ceil(b.level) + if roof { ROOF_PICK } else { 0.0 };
        let mut best = (f32::MIN, None);
        let mut face = |t: f32, target: Target| {
            if t > best.0 {
                best = (t, Some(target));
            }
        };
        if d.y < 0.0 {
            face((top - o.y) / d.y, Target { level: b.level + 1, ..b });
        } else if d.y > 0.0 && b.level > 0 {
            face((mesh::floor(b.level) - o.y) / d.y, Target { level: b.level - 1, ..b });
        }
        let n = cell.corners.len();
        for i in 0..n {
            let p = self.grid.corners[cell.corners[i] as usize].pos;
            let q = self.grid.corners[cell.corners[(i + 1) % n] as usize].pos;
            let out = -(q - p).perp();
            let speed = out.dot(vec2(d.x, d.z));
            if speed < -1e-6 {
                let t = out.dot(p - vec2(o.x, o.z)) / speed;
                face(t, Target { cell: cell.nbrs[i], level: b.level });
            }
        }
        let t = best.1?;
        let valid = t.cell != NONE && t.level < LEVELS as i32 && !self.town.solid(t.cell, t.level);
        valid.then_some(t)
    }

    // ---- frame ----------------------------------------------------------

    pub fn frame(&mut self, dt: f32) {
        if self.film.is_none() {
            self.watch_speed(dt);
        }
        // A long press takes the same time on slow devices.
        let passed = dt.clamp(0.0, 0.2);
        let dt = dt.clamp(0.0, 0.05);
        // Wrapped to keep precision in the shaders of weak GPUs.
        self.time = (self.time + dt) % 3600.0;
        self.idle += dt;

        if self.gesture == Gesture::Press {
            let p = &mut self.pointers[0];
            if p.pos.distance(p.start) < HOLD_SLOP_DP * self.density {
                p.age += passed;
            }
            if p.age > HOLD_SECONDS {
                let pos = p.pos;
                self.gesture = Gesture::Done;
                self.cursor = None;
                if let Some(t) = self.pick(pos).and_then(|h| h.block) {
                    if self.remove(t) {
                        self.events.push_back(Event::Hold);
                    }
                }
            }
        } else if self.gesture != Gesture::Orbit && self.spin.length() > 0.01 {
            self.spin *= (-dt * 4.5).exp();
            self.goal.yaw += self.spin.x * dt;
            self.goal.pitch = (self.goal.pitch + self.spin.y * dt).clamp(0.09, 1.5);
        } else if self.gesture == Gesture::Orbit {
            self.spin *= (-dt * 10.0).exp();
        }

        let k = 1.0 - (-dt * 13.0).exp();
        let slow = 1.0 - (-dt * 7.0).exp();
        self.cam.yaw += (self.goal.yaw - self.cam.yaw) * k;
        self.cam.pitch += (self.goal.pitch - self.cam.pitch) * k;
        self.cam.dist += (self.goal.dist - self.cam.dist) * slow;
        self.cam.target = self.cam.target.lerp(self.goal.target, k);
        self.day += (self.day_goal - self.day) * (1.0 - (-dt * 5.0).exp());

        self.pops.iter_mut().for_each(|p| p.age += dt);
        self.pops.retain(|p| p.age < Pop::LIFE);
        self.rebuild(Duration::from_millis(4));

        self.fx.mesh.verts.clear();
        self.draw_ghost();
        self.draw_cursor(dt);
        let (right, up) = (self.cam.right(), self.cam.right().cross(-self.cam.dir()).normalize());
        self.weather.update(dt);
        let sky = self.weather.cover(Sky::at(self.day));
        let tier = STEPS[self.step].0 as usize;
        let back = vec3(self.cam.yaw.sin(), 0.0, self.cam.yaw.cos());
        let eye = Eye { target: self.cam.target, dist: self.cam.dist, back, right, up };
        let mood = Mood { rain: self.weather.rain(), winter: self.style.season == Season::Winter, night: sky.night };
        self.life.update(&mut self.fx.mesh, dt, self.time, &self.grid, &self.town, &self.spots, &eye, mood, tier);
        let birds = if self.day > 0.93 { 0 } else { [3, 6, 10, 14][tier] };
        self.fx.update(dt, self.time, &self.all_perches, &self.all_chimneys, birds, right, up);
        // Last, because it is in front of everything.
        let (grid, town) = (&self.grid, &self.town);
        let water = |p: Vec2| grid.cell_at(p).is_none_or(|c| town.top(c) < 0);
        self.weather.draw(&mut self.fx.mesh, &eye, self.time, sky.night, [90, 160, 260, 380][tier], water);

        let (w, h) = self.size;
        let view = View {
            width: w,
            height: h,
            vp: self.cam.vp(w as f32 / h as f32),
            eye: self.cam.eye(),
            target: self.cam.target,
            dist: self.cam.dist,
            time: self.time,
            pops: self.pops.iter().map(|p| p.at.extend(p.strength())).collect(),
            sky,
            climate: self.weather.climate(self.cam.dist),
        };
        if let Some(r) = &mut self.renderer {
            r.draw(&view, &self.fx.mesh);
        }
    }

    /// Drops the quality a step when too many frames are late.
    fn watch_speed(&mut self, dt: f32) {
        self.frames += 1;
        if !self.auto_quality || !self.queue.is_empty() || self.frames < 90 || dt > 0.25 {
            return;
        }
        // While idle the shell may limit the frame rate on purpose.
        if !self.is_active() {
            self.slow = (0, 0);
            return;
        }
        self.slow.0 += 1;
        self.slow.1 += u32::from(dt > 0.0225);
        if self.slow.0 == 50 {
            if self.slow.1 > 20 && self.step + 1 < STEPS.len() {
                self.step += 1;
                self.apply_quality();
                self.frames = 0;
            }
            self.slow = (0, 0);
        }
    }

    /// Pulsing glass block where the tutorial wants something to happen.
    fn draw_ghost(&mut self) {
        let Some(g) = self.ghost else { return };
        let cell = &self.grid.cells[g.cell as usize];
        let solid = self.town.solid(g.cell, g.level);
        let pulse = 0.5 + 0.5 * (self.time * 4.2).sin();
        let col = if solid { vec3(1.0, 0.45, 0.35) } else { Vec3::from(mesh::rgb(PALETTE[self.color as usize].0)).lerp(Vec3::ONE, 0.45) };
        // Around an existing block it has to be larger, otherwise a bit smaller.
        let k = if solid { 1.06 + 0.05 * pulse } else { 0.93 };
        let (y0, y1) = (mesh::floor(g.level).max(0.0) + 0.02, mesh::ceil(g.level) + if solid && g.level > 0 { 0.1 } else { 0.0 });
        let n = cell.corners.len();
        let ring: Vec<Vec2> =
            cell.corners.iter().map(|&c| cell.center.lerp(self.grid.corners[c as usize].pos, k)).collect();
        let at = |i: usize, y: f32| vec3(ring[i % n].x, y, ring[i % n].y);
        let right = self.cam.right() * 0.02;
        let m = &mut self.fx.mesh;
        for i in 0..n {
            let (a0, b0, a1, b1) = (at(i, y0), at(i + 1, y0), at(i, y1), at(i + 1, y1));
            m.quad([a0, b0, b1, a1], col, 0.16 + 0.16 * pulse);
            m.tri([vec3(cell.center.x, y1, cell.center.y), a1, b1], col, 0.24 + 0.2 * pulse);
            m.line(a0, b0, 0.045, Vec3::ONE, 0.9);
            m.line(a1, b1, 0.045, Vec3::ONE, 0.9);
            m.quad([a0 - right, a0 + right, a1 + right, a1 - right], Vec3::ONE, 0.9);
        }
    }

    fn draw_cursor(&mut self, dt: f32) {
        let Some((t, a)) = &mut self.cursor else { return };
        if *a < 1.0 {
            *a -= dt * 1.6;
        }
        let (t, a) = (*t, *a);
        if a <= 0.0 {
            self.cursor = None;
            return;
        }
        let mid = self.grid.cells[t.cell as usize].center;
        let m = &mut self.fx.mesh;
        let white = Vec3::ONE;
        if t.level <= 1 {
            for c in self.grid.around(t.cell, 3) {
                let cell = &self.grid.cells[c as usize];
                let y = if self.town.solid(c, 0) { GROUND + 0.02 } else { 0.02 };
                if self.town.solid(c, 1) {
                    continue;
                }
                for i in 0..cell.corners.len() {
                    if cell.nbrs[i] != NONE && cell.nbrs[i] < c {
                        continue;
                    }
                    let p = self.grid.corners[cell.corners[i] as usize].pos;
                    let q = self.grid.corners[cell.corners[(i + 1) % cell.corners.len()] as usize].pos;
                    let fade = (1.0 - ((p + q) * 0.5).distance(mid) / 3.6).max(0.0);
                    m.line(vec3(p.x, y, p.y), vec3(q.x, y, q.y), 0.02, white, fade * a * 0.6);
                }
            }
        }
        let y = if t.level == 0 { 0.03 } else { mesh::floor(t.level) + 0.03 };
        let cell = &self.grid.cells[t.cell as usize];
        for i in 0..cell.corners.len() {
            let p = self.grid.corners[cell.corners[i] as usize].pos;
            let q = self.grid.corners[cell.corners[(i + 1) % cell.corners.len()] as usize].pos;
            let (p, q) = (vec3(p.x, y, p.y), vec3(q.x, y, q.y));
            m.line(p, q, 0.05, white, a * 0.9);
            m.tri([vec3(mid.x, y, mid.y), p, q], white, a * 0.18);
        }
    }

    /// Pixels of the last frame as RGBA, bottom row first.
    pub fn pixels(&self) -> Option<(i32, i32, Vec<u8>)> {
        let r = self.renderer.as_ref()?;
        Some((self.size.0, self.size.1, r.read_pixels(self.size.0, self.size.1)))
    }

    /// Draw calls and triangles of the last frame.
    pub fn stats(&self) -> (u32, u32) {
        self.renderer.as_ref().map_or((0, 0), |r| (r.draw_calls, r.triangles))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn building_and_removing_through_rays() {
        let mut g = Game::new();
        let c = g.grid.cell_at(Vec2::ZERO).unwrap();
        let m = g.grid.cells[c as usize].center;
        let (o, d) = (vec3(m.x, 50.0, m.y), -Vec3::Y);
        for level in 0..4 {
            let free = g.cast(o, d).unwrap().free.unwrap();
            assert_eq!(free, Target { cell: c, level });
            assert!(g.place(free));
        }
        // From the side the block goes to a neighbour on the same storey.
        let side = g.cast(vec3(m.x + 30.0, mesh::floor(2) + 0.4, m.y), -Vec3::X).unwrap();
        assert_eq!(side.block, Some(Target { cell: c, level: 2 }));
        let n = side.free.unwrap();
        assert_eq!(n.level, 2);
        assert!(g.grid.cells[c as usize].nbrs.contains(&n.cell));
        // From below it hangs under the block.
        g.place(n);
        let nm = g.grid.cells[n.cell as usize].center;
        let below = g.cast(vec3(nm.x, 0.1, nm.y), Vec3::Y).unwrap();
        assert_eq!(below.free, Some(Target { cell: n.cell, level: 1 }));
        let top = g.cast(o, d).unwrap().block.unwrap();
        assert!(g.remove(top));
        assert_eq!(g.blocks(), 4);
    }

    #[test]
    fn taps_build_and_drags_do_not() {
        let mut g = Game::new();
        g.resize(1080, 2000);
        g.set_density(3.0);
        g.frame(0.016);
        g.touch_down(1, 540.0, 1000.0);
        g.touch_up(1, false);
        assert_eq!(g.blocks(), 1);
        g.touch_down(1, 540.0, 1000.0);
        g.touch_move(1, 700.0, 1000.0);
        g.touch_up(1, false);
        assert_eq!(g.blocks(), 1);
        g.touch_down(1, 540.0, 1000.0);
        g.touch_down(2, 800.0, 1000.0);
        g.touch_up(2, false);
        g.touch_up(1, false);
        assert_eq!(g.blocks(), 1);
        assert!(g.take_unsaved() && !g.take_unsaved());
    }

    #[test]
    fn drags_turn_the_view_both_ways() {
        let turn = |dx: f32, slow: bool| {
            let mut g = Game::new();
            g.resize(1080, 2000);
            g.set_density(3.0);
            g.frame(0.016);
            g.tap(vec2(540.0, 1000.0));
            let yaw = g.goal.yaw;
            g.touch_down(1, 540.0, 1000.0);
            for i in 1..=20 {
                g.touch_move(1, 540.0 + dx * i as f32 / 20.0, 1000.0);
                // A slow start must not count as a long press.
                (0..if slow { 6 } else { 1 }).for_each(|_| g.frame(0.016));
            }
            assert_eq!(g.blocks(), 1);
            g.goal.yaw - yaw
        };
        for slow in [false, true] {
            let (right, left) = (turn(300.0, slow), turn(-300.0, slow));
            assert!(right < -0.6 && (right + left).abs() < 1e-3, "{right} {left}");
        }
    }

    #[test]
    fn two_fingers_move_without_turning() {
        let mut g = Game::new();
        g.resize(1080, 2000);
        g.set_density(3.0);
        let start = g.goal;
        g.touch_down(1, 300.0, 1000.0);
        g.touch_down(2, 700.0, 1000.0);
        for i in 1..=20 {
            let x = i as f32 * 10.0;
            g.touch_move(1, 300.0 + x, 1000.0);
            g.touch_move(2, 700.0 + x, 1000.0 + x * 0.2);
        }
        assert_eq!(g.goal.yaw, start.yaw);
        assert!(g.goal.target.distance(start.target) > 1.0);
        // The finger that stays goes on turning the view, and never builds.
        g.touch_up(2, false);
        g.touch_move(1, 800.0, 1000.0);
        g.touch_move(1, 900.0, 1000.0);
        assert!(g.goal.yaw < start.yaw - 0.2);
        g.touch_up(1, false);
        assert_eq!(g.blocks(), 0);
    }

    /// Following the glowing block teaches everything, starting on empty water.
    #[test]
    fn lessons_can_be_finished() {
        for start in [Vec2::ZERO, vec2(9.0, -6.0), vec2(-14.0, 3.0)] {
            let mut g = Game::new();
            g.resize(1000, 1000);
            g.goal.target = vec3(start.x, 0.6, start.y);
            g.cam = g.goal;
            let mut known = 0;
            for lesson in 0..lessons::COUNT {
                if known >> lesson & 1 == 1 {
                    continue;
                }
                if lesson == lessons::ROW {
                    g.set_color(3);
                }
                g.teach(known, Some(lesson));
                for _ in 0..18 {
                    if lesson == lessons::LOOK {
                        g.touch_down(1, 100.0, 100.0);
                        g.touch_move(1, 200.0, 100.0);
                        g.touch_move(1, 400.0, 100.0);
                        g.touch_up(1, false);
                    } else if let Some(t) = g.ghost() {
                        assert!(if lesson == lessons::REMOVE { g.remove(t) } else { g.place(t) });
                    }
                    while let Some(e) = g.poll_event() {
                        if let Event::Learned(l) = e {
                            known |= 1 << l;
                        }
                    }
                    if known >> lesson & 1 == 1 {
                        break;
                    }
                }
                assert!(known >> lesson & 1 == 1, "lesson {lesson} from {start}, ghost {:?}", g.ghost());
            }
        }
    }

    #[test]
    fn the_glowing_block_can_be_tapped() {
        let mut g = Game::new();
        let c = g.grid.cell_at(Vec2::ZERO).unwrap();
        for level in 0..3 {
            g.place(Target { cell: c, level });
        }
        g.teach(0, Some(lessons::STILTS));
        let t = g.ghost().unwrap();
        assert_eq!(t.level, 2);
        let m = g.grid.cells[t.cell as usize].center;
        let from = vec3(m.x * 9.0, 12.0, m.y * 9.0);
        let to = vec3(m.x, mesh::floor(2) + 0.4, m.y);
        assert_eq!(g.cast(from, (to - from).normalize()).unwrap().free, Some(t));
    }

    #[test]
    fn people_live_on_the_ground() {
        let mut g = Game::new();
        g.surprise(4);
        g.set_world(Season::Winter, Forecast::Changing, true, true);
        g.spots = (0..g.spots.len()).map(|k| build_chunk(&g.grid, &g.town, g.style, k).spots).collect();
        for i in 0..4000 {
            g.frame(0.033);
            assert!(g.life.on_ground(&g.grid, &g.town));
            if i % 50 == 0 {
                let c = g.grid.cell_at(Vec2::from_angle(i as f32) * (i % 9) as f32).unwrap();
                let level = g.town.top(c) + 1;
                g.place(Target { cell: c, level });
            }
        }
        let (people, cats, lit) = g.life.count();
        assert!(people > 5 && cats > 1 && lit > 0, "{people} {cats} {lit}");
    }

    #[test]
    fn holding_removes() {
        let mut g = Game::new();
        g.resize(1000, 1000);
        g.goal = g.cam;
        g.tap(vec2(500.0, 500.0));
        assert_eq!(g.blocks(), 1);
        g.touch_down(1, 500.0, 500.0);
        for _ in 0..40 {
            g.frame(0.016);
        }
        g.touch_up(1, false);
        assert_eq!(g.blocks(), 0);
    }

    #[test]
    fn codes_restore_a_town() {
        let mut g = Game::new();
        g.surprise(4);
        let (n, code) = (g.blocks(), g.code());
        assert!(n > 100, "{n}");
        g.clear();
        assert!(g.load_code(&code));
        assert_eq!(g.blocks(), n);
        assert!(!g.load_code("nonsense"));
        assert_eq!(g.blocks(), n);
    }
}

#[cfg(test)]
mod speed {
    use super::*;

    /// `cargo test --release -p town-core speed -- --ignored --nocapture`
    #[test]
    #[ignore = "prints timings"]
    fn meshing() {
        let mut g = Game::new();
        g.surprise(4);
        let mut times: Vec<(f32, usize, usize)> = (0..g.grid.chunk_cells.len())
            .map(|k| {
                let s = Instant::now();
                let m = build_chunk(&g.grid, &g.town, g.style, k);
                (s.elapsed().as_secs_f32() * 1e3, m.base.vertices(), m.detail.vertices())
            })
            .collect();
        times.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("slowest chunks (ms, base, detail): {:?}", &times[..5]);
        let s = Instant::now();
        for _ in 0..50 {
            g.town.update_gardens(&g.grid);
        }
        println!("gardens: {:.3} ms", s.elapsed().as_secs_f32() * 1e3 / 50.0);
        let s = Instant::now();
        Grid::new();
        println!("grid: {:.1} ms", s.elapsed().as_secs_f32() * 1e3);
    }
}
