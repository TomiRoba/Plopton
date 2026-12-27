//! OpenGL ES 2.0 renderer.
//!
//! Tuned for old phones: no post processing, no overdraw heavy passes, all
//! static data in vertex buffers, lighting per vertex. The shadow map is only
//! redrawn when the town or the view changes noticeably. Reflections are a
//! mirrored copy of the town drawn below the translucent water.

use crate::fx::FxMesh;
use crate::mesh::{ChunkMesh, Layer, Vertex};
use glam::{vec3, Mat4, Vec2, Vec3, Vec4};
use glow::HasContext;
use std::collections::HashMap;

/// Upper bound of simultaneous wobbles, has to match `POPS` in the shader.
pub const POPS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    pub shadow_size: i32,
    pub soft_shadows: bool,
    pub reflections: bool,
    /// Bricks, planks and roof tiles.
    pub patterns: bool,
    /// Distance up to which small details are drawn.
    pub detail: f32,
}

impl Quality {
    pub fn tier(t: u8) -> Quality {
        match t {
            0 => Quality { shadow_size: 0, soft_shadows: false, reflections: false, patterns: false, detail: 9.0 },
            1 => Quality { shadow_size: 512, soft_shadows: false, reflections: false, patterns: true, detail: 10.0 },
            2 => Quality { shadow_size: 1024, soft_shadows: true, reflections: true, patterns: true, detail: 22.0 },
            _ => Quality { shadow_size: 2048, soft_shadows: true, reflections: true, patterns: true, detail: 40.0 },
        }
    }
}

/// Everything about the current view which the renderer needs.
pub struct View {
    pub width: i32,
    pub height: i32,
    pub vp: Mat4,
    pub eye: Vec3,
    pub target: Vec3,
    pub dist: f32,
    pub time: f32,
    /// xyz: pivot of the wobble, w: strength
    pub pops: Vec<Vec4>,
    pub sky: Sky,
    pub climate: Climate,
}

/// What the season does to surfaces, without touching the meshes.
#[derive(Clone, Copy, Debug)]
pub struct Climate {
    /// 0 to 1, whitens everything that faces up.
    pub snow: f32,
    /// Colour of leaves in autumn and how far it is applied.
    pub leaf: Vec4,
    pub blossom: f32,
    /// Distances at which fog begins and hides everything.
    pub fog: Vec2,
}

/// Light and colours for one time of day.
#[derive(Clone, Copy, Debug)]
pub struct Sky {
    pub sun: Vec3,
    pub sun_col: Vec3,
    pub amb_up: Vec3,
    pub amb_down: Vec3,
    pub zenith: Vec3,
    pub horizon: Vec3,
    pub water: Vec3,
    pub night: f32,
}

impl Sky {
    /// `t` goes from 0 (dawn) over 0.5 (noon) and 0.85 (dusk) to 1 (night).
    pub fn at(t: f32) -> Sky {
        let c = |v: u32| Vec3::from(crate::mesh::rgb(v));
        let key = |i: usize| match i {
            0 => (c(0xFFB98A) * 0.74, c(0xB9B4D4) * 0.82, c(0xA897A4) * 0.72, c(0x9FB4DA), c(0xFFDCC2), c(0x7E9DBE), 0.35),
            1 => (c(0xFFEFD2) * 0.72, c(0xD2E2F4) * 0.82, c(0xD6C6AE) * 0.74, c(0x9CCBEA), c(0xE6F2F4), c(0x6DB9CC), 0.0),
            2 => (c(0xFFA468) * 0.82, c(0xBFA8CC) * 0.76, c(0xA9838C) * 0.70, c(0x8D93C8), c(0xFFC59B), c(0x7387AE), 0.45),
            _ => (c(0x8FA8E0) * 0.34, c(0x5668A0) * 0.60, c(0x40466E) * 0.60, c(0x1D2650), c(0x47568A), c(0x2A3E6C), 1.0),
        };
        let times = [0.0, 0.25, 0.65, 0.84, 1.0];
        let keys = [0, 1, 1, 2, 3];
        let t = t.clamp(0.0, 1.0);
        let i = (0..4).find(|&i| t <= times[i + 1]).unwrap_or(3);
        let k = (t - times[i]) / (times[i + 1] - times[i]);
        let (a, b) = (key(keys[i]), key(keys[i + 1]));
        // The light travels around the town while the day goes on.
        let az = -2.5 + t * 3.4;
        let el = 0.42 + 0.5 * (std::f32::consts::PI * (t / 0.95).min(1.0)).sin();
        Sky {
            sun: vec3(az.cos() * el.cos(), el.sin(), az.sin() * el.cos()),
            sun_col: a.0.lerp(b.0, k),
            amb_up: a.1.lerp(b.1, k),
            amb_down: a.2.lerp(b.2, k),
            zenith: a.3.lerp(b.3, k),
            horizon: a.4.lerp(b.4, k),
            water: a.5.lerp(b.5, k),
            night: a.6 + (b.6 - a.6) * k,
        }
    }
}

struct Program {
    id: glow::Program,
    uniforms: HashMap<&'static str, glow::UniformLocation>,
}

struct Part {
    vbo: glow::Buffer,
    ibo: glow::Buffer,
    count: i32,
}

#[derive(Default)]
struct Gpu {
    base: Vec<Part>,
    detail: Vec<Part>,
    foam: Vec<Part>,
    center: Vec3,
    radius: f32,
}

struct Shadow {
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    depth: glow::Renderbuffer,
    size: i32,
}

/// Texture which can be drawn into.
struct Canvas {
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    depth: Option<glow::Renderbuffer>,
    size: (i32, i32),
}

pub struct Renderer {
    gl: glow::Context,
    town: Program,
    town_pop: Program,
    caster: Program,
    caster_pop: Program,
    sky: Program,
    water: Program,
    foam: Program,
    fx: Program,
    /// Film frames are drawn larger than needed, which smooths their edges.
    film: Option<(Canvas, Canvas, Program)>,
    chunks: Vec<Gpu>,
    quad: glow::Buffer,
    fx_vbo: glow::Buffer,
    shadow: Option<Shadow>,
    light: Mat4,
    light_center: Vec3,
    light_radius: f32,
    light_sun: Vec3,
    pub shadow_dirty: bool,
    quality: Quality,
    /// Old GPUs only have 16 bit floats in fragment shaders, too few for shadow maps.
    highp: bool,
    pub draw_calls: u32,
    pub triangles: u32,
}

const ATTRIBUTES: [&str; 3] = ["aPos", "aNrm", "aCol"];

impl Renderer {
    /// # Safety
    /// The context has to be current and support OpenGL ES 2.0.
    pub unsafe fn new(gl: glow::Context, chunks: usize, quality: Quality) -> Result<Renderer, String> {
        let highp = gl
            .get_shader_precision_format(glow::FRAGMENT_SHADER, glow::HIGH_FLOAT)
            .is_some_and(|p| p.precision >= 23);
        let quad = buffer(&gl, glow::ARRAY_BUFFER, as_bytes(&[-1f32, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0]));
        let fx_vbo = gl.create_buffer()?;
        let soft = quality.soft_shadows;
        let shadows = highp && quality.shadow_size > 0;
        let mut r = Renderer {
            town: town_program(&gl, shadows, soft, highp && quality.patterns, false)?,
            town_pop: town_program(&gl, shadows, soft, highp && quality.patterns, true)?,
            caster: program(&gl, &format!("{POP_FN}{CASTER_VS}"), CASTER_FS)?,
            caster_pop: program(&gl, &format!("#define POP\n{POP_FN}{CASTER_VS}"), CASTER_FS)?,
            sky: program(&gl, SKY_VS, SKY_FS)?,
            water: program(&gl, WATER_VS, WATER_FS)?,
            foam: program(&gl, FOAM_VS, FOAM_FS)?,
            fx: program(&gl, FX_VS, FX_FS)?,
            film: None,
            chunks: (0..chunks).map(|_| Gpu::default()).collect(),
            quad,
            fx_vbo,
            shadow: None,
            light: Mat4::IDENTITY,
            light_center: Vec3::ZERO,
            light_radius: 0.0,
            light_sun: Vec3::ZERO,
            shadow_dirty: true,
            quality,
            highp,
            draw_calls: 0,
            triangles: 0,
            gl,
        };
        r.create_shadow();
        Ok(r)
    }

    pub fn quality(&self) -> Quality {
        self.quality
    }

    pub fn set_quality(&mut self, q: Quality) -> Result<(), String> {
        if q == self.quality {
            return Ok(());
        }
        self.quality = q;
        let on = self.highp && q.shadow_size > 0;
        unsafe {
            self.gl.delete_program(self.town.id);
            self.gl.delete_program(self.town_pop.id);
            self.town = town_program(&self.gl, on, q.soft_shadows, self.highp && q.patterns, false)?;
            self.town_pop = town_program(&self.gl, on, q.soft_shadows, self.highp && q.patterns, true)?;
            self.create_shadow();
        }
        Ok(())
    }

    unsafe fn create_shadow(&mut self) {
        let gl = &self.gl;
        if let Some(s) = self.shadow.take() {
            gl.delete_framebuffer(s.fbo);
            gl.delete_texture(s.tex);
            gl.delete_renderbuffer(s.depth);
        }
        self.shadow_dirty = true;
        let size = self.quality.shadow_size;
        if size == 0 || !self.highp {
            return;
        }
        let made = (|| -> Result<Shadow, String> {
            let s = Shadow { fbo: gl.create_framebuffer()?, tex: gl.create_texture()?, depth: gl.create_renderbuffer()?, size };
            gl.bind_texture(glow::TEXTURE_2D, Some(s.tex));
            gl.tex_image_2d(
                glow::TEXTURE_2D, 0, glow::RGBA as i32, size, size, 0,
                glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None),
            );
            for (k, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(s.depth));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT16, size, size);
            let old = framebuffer(gl);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(s.fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(s.tex), 0);
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(s.depth));
            let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            gl.bind_framebuffer(glow::FRAMEBUFFER, old);
            if ok { Ok(s) } else { Err("incomplete shadow framebuffer".into()) }
        })();
        self.shadow = made.ok();
    }

    pub fn upload(&mut self, chunk: usize, m: &ChunkMesh) {
        let gpu = &mut self.chunks[chunk];
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for l in [&m.base, &m.detail, &m.foam] {
            for v in l.parts.iter().flat_map(|p| &p.0) {
                lo = lo.min(v.pos.into());
                hi = hi.max(v.pos.into());
            }
        }
        if lo.x <= hi.x {
            gpu.center = (lo + hi) * 0.5;
            gpu.radius = (hi - lo).length() * 0.5 + 0.5;
        }
        unsafe {
            upload_layer(&self.gl, &mut gpu.base, &m.base);
            upload_layer(&self.gl, &mut gpu.detail, &m.detail);
            upload_layer(&self.gl, &mut gpu.foam, &m.foam);
        }
        self.shadow_dirty = true;
    }

    pub fn draw(&mut self, v: &View, fx: &FxMesh) {
        self.draw_calls = 0;
        self.triangles = 0;
        unsafe { self.draw_all(v, fx) }
    }

    unsafe fn draw_all(&mut self, v: &View, fx: &FxMesh) {
        let planes = frustum(&v.vp);
        let shadows = self.shadow.is_some() && v.sky.sun_col.length() > 0.05;
        if shadows {
            self.update_shadow(v);
        }
        let gl = &self.gl;
        gl.viewport(0, 0, v.width, v.height);
        gl.disable(glow::SCISSOR_TEST);
        gl.depth_mask(true);
        gl.color_mask(true, true, true, true);
        let h = v.sky.horizon;
        gl.clear_color(h.x, h.y, h.z, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        for i in 0..3 {
            gl.enable_vertex_attrib_array(i);
        }
        gl.depth_func(glow::LEQUAL);
        gl.disable(glow::BLEND);
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::CULL_FACE);

        // Sky
        let inv = v.vp.inverse();
        let p = &self.sky;
        gl.use_program(Some(p.id));
        gl.uniform_matrix_4_f32_slice(p.at("uInv"), false, &inv.to_cols_array());
        set3(gl, p, "uZenith", v.sky.zenith);
        set3(gl, p, "uHorizon", v.sky.horizon);
        gl.uniform_1_f32(p.at("uNight"), v.sky.night);
        self.bind_quad();
        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

        gl.enable(glow::DEPTH_TEST);
        gl.enable(glow::CULL_FACE);
        gl.cull_face(glow::BACK);
        self.bind_vertex_arrays();
        if self.quality.reflections {
            // Mirroring flips the winding of all triangles.
            gl.front_face(glow::CW);
            self.draw_town(v, &planes, true);
            self.gl.front_face(glow::CCW);
        }

        // Water, in front of the reflections
        let gl = &self.gl;
        gl.enable(glow::BLEND);
        gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        gl.disable(glow::CULL_FACE);
        let p = &self.water;
        gl.use_program(Some(p.id));
        gl.uniform_matrix_4_f32_slice(p.at("uVP"), false, &v.vp.to_cols_array());
        set3(gl, p, "uEye", v.eye);
        set3(gl, p, "uWater", v.sky.water);
        set3(gl, p, "uZenith", v.sky.zenith);
        set3(gl, p, "uHorizon", v.sky.horizon);
        set3(gl, p, "uSun", v.sky.sun);
        set3(gl, p, "uSunCol", v.sky.sun_col);
        gl.uniform_1_f32(p.at("uTime"), v.time);
        gl.uniform_2_f32(p.at("uFog"), v.climate.fog.x, v.climate.fog.y);
        self.bind_quad();
        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        gl.disable(glow::BLEND);
        gl.enable(glow::CULL_FACE);

        self.bind_vertex_arrays();
        self.draw_town(v, &planes, false);

        // Transparent things
        let gl = &self.gl;
        gl.enable(glow::BLEND);
        gl.depth_mask(false);
        gl.disable(glow::CULL_FACE);
        let p = &self.foam;
        gl.use_program(Some(p.id));
        gl.uniform_matrix_4_f32_slice(p.at("uVP"), false, &v.vp.to_cols_array());
        gl.uniform_1_f32(p.at("uTime"), v.time);
        gl.uniform_1_f32(p.at("uLight"), 1.0 - v.sky.night * 0.6);
        gl.uniform_2_f32(p.at("uFog"), v.climate.fog.x, v.climate.fog.y);
        set3(gl, p, "uEye", v.eye);
        let mut stats = (0, 0);
        for c in self.chunks.iter().filter(|c| visible(&planes, c.center, c.radius)) {
            draw_parts(gl, &c.foam, &mut stats);
        }
        if !fx.verts.is_empty() {
            let p = &self.fx;
            gl.use_program(Some(p.id));
            gl.uniform_matrix_4_f32_slice(p.at("uVP"), false, &v.vp.to_cols_array());
            gl.uniform_1_f32(p.at("uLight"), 1.0 - v.sky.night * 0.45);
            gl.uniform_2_f32(p.at("uFog"), v.climate.fog.x, v.climate.fog.y);
            set3(gl, p, "uFogCol", v.sky.horizon);
            set3(gl, p, "uEye", v.eye);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.fx_vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&fx.verts), glow::STREAM_DRAW);
            pointers(gl);
            gl.draw_arrays(glow::TRIANGLES, 0, fx.verts.len() as i32);
            stats.0 += 1;
        }
        gl.depth_mask(true);
        gl.disable(glow::BLEND);
        self.draw_calls += stats.0;
        self.triangles += stats.1;
    }

    unsafe fn bind_quad(&self) {
        let gl = &self.gl;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.quad));
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
        gl.disable_vertex_attrib_array(1);
        gl.disable_vertex_attrib_array(2);
    }

    unsafe fn bind_vertex_arrays(&self) {
        self.gl.enable_vertex_attrib_array(1);
        self.gl.enable_vertex_attrib_array(2);
    }

    unsafe fn draw_town(&mut self, v: &View, planes: &[Vec4; 6], mirror: bool) {
        let gl = &self.gl;
        let mut stats = (0, 0);
        for pop in [false, true] {
            let mut bound = false;
            let p = if pop { &self.town_pop } else { &self.town };
            for c in &self.chunks {
                if c.base.is_empty() || is_popping(c, &v.pops) != pop {
                    continue;
                }
                let mut m = c.center;
                if mirror {
                    m.y = -m.y;
                }
                if !visible(planes, m, c.radius) {
                    continue;
                }
                if !bound {
                    bound = true;
                    gl.use_program(Some(p.id));
                    self.town_uniforms(p, v, mirror);
                }
                draw_parts(gl, &c.base, &mut stats);
                let near = c.center.distance(v.eye) - c.radius;
                if !mirror && near < self.quality.detail {
                    draw_parts(gl, &c.detail, &mut stats);
                }
            }
        }
        self.draw_calls += stats.0;
        self.triangles += stats.1;
    }

    unsafe fn town_uniforms(&self, p: &Program, v: &View, mirror: bool) {
        let gl = &self.gl;
        gl.uniform_matrix_4_f32_slice(p.at("uVP"), false, &v.vp.to_cols_array());
        gl.uniform_matrix_4_f32_slice(p.at("uLight"), false, &self.light.to_cols_array());
        set3(gl, p, "uSun", v.sky.sun);
        set3(gl, p, "uSunCol", v.sky.sun_col);
        set3(gl, p, "uAmbUp", v.sky.amb_up);
        set3(gl, p, "uAmbDown", v.sky.amb_down);
        set3(gl, p, "uFogCol", v.sky.horizon);
        set3(gl, p, "uEye", v.eye);
        gl.uniform_1_f32(p.at("uNight"), v.sky.night);
        let w = &v.climate;
        gl.uniform_1_f32(p.at("uSnow"), w.snow);
        gl.uniform_1_f32(p.at("uBlossom"), w.blossom);
        gl.uniform_4_f32(p.at("uLeaf"), w.leaf.x, w.leaf.y, w.leaf.z, w.leaf.w);
        gl.uniform_2_f32(p.at("uFog"), w.fog.x, w.fog.y);
        gl.uniform_1_f32(p.at("uTime"), v.time);
        gl.uniform_1_f32(p.at("uMirror"), if mirror { -1.0 } else { 1.0 });
        pops(gl, p, &v.pops);
        if let Some(s) = &self.shadow {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(s.tex));
            gl.uniform_1_i32(p.at("uShadow"), 0);
            gl.uniform_1_f32(p.at("uSize"), s.size as f32);
        }
    }

    unsafe fn update_shadow(&mut self, v: &View) {
        let want = (v.dist * 1.15).clamp(9.0, 42.0);
        let moved = v.target.distance(self.light_center) > self.light_radius * 0.22;
        let ratio = want / self.light_radius.max(0.01);
        let turned = v.sky.sun.distance(self.light_sun) > 0.004;
        if !(moved || ratio > 1.2 || ratio < 0.65 || turned || self.shadow_dirty || !v.pops.is_empty()) {
            return;
        }
        let Some(s) = &self.shadow else { return };
        // While something wobbles keep the frame, or shadow edges would shimmer.
        if moved || !(0.65..=1.2).contains(&ratio) || turned || self.light_radius == 0.0 {
            self.light_radius = want;
            self.light_sun = v.sky.sun;
            self.light_center = v.target;
            let view = Mat4::look_at_rh(self.light_sun * 80.0, Vec3::ZERO, Vec3::Y);
            let texel = 2.0 * want / s.size as f32;
            let c = view.transform_point3(self.light_center);
            let c = vec3((c.x / texel).round() * texel, (c.y / texel).round() * texel, c.z);
            let proj = Mat4::orthographic_rh_gl(
                c.x - want, c.x + want, c.y - want, c.y + want,
                -c.z - want - 35.0, -c.z + want + 5.0,
            );
            self.light = proj * view;
        }
        // One more pass after the last wobble, to settle on the final shape.
        self.shadow_dirty = !v.pops.is_empty();
        let gl = &self.gl;
        let old = framebuffer(gl);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(s.fbo));
        gl.viewport(0, 0, s.size, s.size);
        gl.clear_color(1.0, 1.0, 1.0, 1.0);
        gl.depth_mask(true);
        gl.enable(glow::DEPTH_TEST);
        gl.disable(glow::BLEND);
        gl.disable(glow::CULL_FACE);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        for i in 0..3 {
            gl.enable_vertex_attrib_array(i);
        }
        let planes = frustum(&self.light);
        let mut stats = (0, 0);
        for pop in [false, true] {
            let p = if pop { &self.caster_pop } else { &self.caster };
            gl.use_program(Some(p.id));
            gl.uniform_matrix_4_f32_slice(p.at("uVP"), false, &self.light.to_cols_array());
            pops(gl, p, &v.pops);
            for c in &self.chunks {
                if is_popping(c, &v.pops) == pop && visible(&planes, c.center, c.radius) {
                    draw_parts(gl, &c.base, &mut stats);
                }
            }
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, old);
        self.draw_calls += stats.0;
        self.triangles += stats.1;
    }

    // ---- film -----------------------------------------------------------

    pub fn film_target(&mut self, w: i32, h: i32) -> Result<(), String> {
        self.film_drop();
        let gl = &self.gl;
        unsafe {
            let most = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).min(gl.get_parameter_i32(glow::MAX_RENDERBUFFER_SIZE));
            let k = if self.quality.patterns && w.max(h) * 2 <= most { 2 } else { 1 };
            let big = canvas(gl, (w * k, h * k), true)?;
            let small = canvas(gl, (w, h), false)?;
            self.film = Some((big, small, program(gl, COPY_VS, COPY_FS)?));
        }
        Ok(())
    }

    pub fn film_drop(&mut self) {
        let Some((a, b, p)) = self.film.take() else { return };
        let gl = &self.gl;
        unsafe {
            for c in [a, b] {
                gl.delete_framebuffer(c.fbo);
                gl.delete_texture(c.tex);
                if let Some(d) = c.depth {
                    gl.delete_renderbuffer(d);
                }
            }
            gl.delete_program(p.id);
        }
    }

    /// The next [`Renderer::draw`] goes into the film, returns the size to draw.
    pub fn film_begin(&mut self) -> Option<(i32, i32)> {
        let (big, ..) = self.film.as_ref()?;
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(big.fbo)) };
        Some(big.size)
    }

    /// Pixels of the frame, bottom row first. The screen shows the middle of it.
    pub fn film_finish(&mut self, screen: (i32, i32)) -> Vec<u8> {
        let Some((big, small, p)) = &self.film else { return Vec::new() };
        let gl = &self.gl;
        let (w, h) = small.size;
        unsafe {
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.use_program(Some(p.id));
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_1_i32(p.at("uShadow"), 0);
            self.bind_quad();
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(small.fbo));
            gl.viewport(0, 0, w, h);
            gl.bind_texture(glow::TEXTURE_2D, Some(big.tex));
            gl.uniform_2_f32(p.at("uFog"), 1.0, 1.0);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            let px = self.read_pixels(w, h);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(0, 0, screen.0, screen.1);
            gl.bind_texture(glow::TEXTURE_2D, Some(small.tex));
            let wide = (screen.0 * h) as f32 / (screen.1 * w) as f32;
            gl.uniform_2_f32(p.at("uFog"), wide.min(1.0), (1.0 / wide).min(1.0));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            px
        }
    }

    /// RGBA pixels of the last frame, bottom row first.
    pub fn read_pixels(&self, w: i32, h: i32) -> Vec<u8> {
        let mut out = vec![0; (w * h * 4) as usize];
        unsafe {
            self.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            self.gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut out)));
        }
        out
    }
}

impl Program {
    fn at(&self, name: &str) -> Option<&glow::UniformLocation> {
        self.uniforms.get(name)
    }
}

fn is_popping(c: &Gpu, pops: &[Vec4]) -> bool {
    pops.iter().any(|p| c.center.distance(p.truncate()) < c.radius + 1.6)
}

unsafe fn pops(gl: &glow::Context, p: &Program, pops: &[Vec4]) {
    let mut a = [0f32; POPS * 4];
    for (i, v) in pops.iter().take(POPS).enumerate() {
        a[i * 4..i * 4 + 4].copy_from_slice(&v.to_array());
    }
    gl.uniform_4_f32_slice(p.at("uPop"), &a);
}

unsafe fn canvas(gl: &glow::Context, size: (i32, i32), depth: bool) -> Result<Canvas, String> {
    let tex = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_image_2d(
        glow::TEXTURE_2D, 0, glow::RGBA as i32, size.0, size.1, 0,
        glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None),
    );
    for (k, v) in [
        (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
        (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
        (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
        (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
    ] {
        gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
    }
    let old = framebuffer(gl);
    let fbo = gl.create_framebuffer()?;
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
    let mut c = Canvas { fbo, tex, depth: None, size };
    if depth {
        let d = gl.create_renderbuffer()?;
        c.depth = Some(d);
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(d));
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(d));
        // 16 bits let far walls flicker, but not every device has more.
        for format in [glow::DEPTH_COMPONENT24, glow::DEPTH_COMPONENT16] {
            gl.renderbuffer_storage(glow::RENDERBUFFER, format, size.0, size.1);
            let failed = gl.get_error() != glow::NO_ERROR;
            if !failed && gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE {
                break;
            }
        }
    }
    let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
    gl.bind_framebuffer(glow::FRAMEBUFFER, old);
    if ok { Ok(c) } else { Err("incomplete film framebuffer".into()) }
}

unsafe fn set3(gl: &glow::Context, p: &Program, name: &str, v: Vec3) {
    gl.uniform_3_f32(p.at(name), v.x, v.y, v.z);
}

unsafe fn framebuffer(gl: &glow::Context) -> Option<glow::Framebuffer> {
    let id = gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING) as u32;
    std::num::NonZeroU32::new(id).map(glow::NativeFramebuffer)
}

unsafe fn pointers(gl: &glow::Context) {
    let s = std::mem::size_of::<Vertex>() as i32;
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, s, 0);
    gl.vertex_attrib_pointer_f32(1, 4, glow::BYTE, false, s, 12);
    gl.vertex_attrib_pointer_f32(2, 4, glow::UNSIGNED_BYTE, true, s, 16);
}

unsafe fn draw_parts(gl: &glow::Context, parts: &[Part], stats: &mut (u32, u32)) {
    for p in parts {
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(p.vbo));
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(p.ibo));
        pointers(gl);
        gl.draw_elements(glow::TRIANGLES, p.count, glow::UNSIGNED_SHORT, 0);
        stats.0 += 1;
        stats.1 += p.count as u32 / 3;
    }
}

unsafe fn upload_layer(gl: &glow::Context, parts: &mut Vec<Part>, l: &Layer) {
    for p in parts.drain(..) {
        gl.delete_buffer(p.vbo);
        gl.delete_buffer(p.ibo);
    }
    for (v, i) in l.parts.iter().filter(|p| !p.1.is_empty()) {
        parts.push(Part {
            vbo: buffer(gl, glow::ARRAY_BUFFER, as_bytes(v)),
            ibo: buffer(gl, glow::ELEMENT_ARRAY_BUFFER, as_bytes(i)),
            count: i.len() as i32,
        });
    }
}

unsafe fn buffer(gl: &glow::Context, target: u32, data: &[u8]) -> glow::Buffer {
    let b = gl.create_buffer().expect("create buffer");
    gl.bind_buffer(target, Some(b));
    gl.buffer_data_u8_slice(target, data, glow::STATIC_DRAW);
    b
}

fn as_bytes<T: Copy>(v: &[T]) -> &[u8] {
    // Only used with padding free vertex and index types.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), std::mem::size_of_val(v)) }
}

fn frustum(m: &Mat4) -> [Vec4; 6] {
    let r = [m.row(0), m.row(1), m.row(2), m.row(3)];
    [r[3] + r[0], r[3] - r[0], r[3] + r[1], r[3] - r[1], r[3] + r[2], r[3] - r[2]]
        .map(|p| p / p.truncate().length().max(1e-6))
}

fn visible(planes: &[Vec4; 6], c: Vec3, r: f32) -> bool {
    planes.iter().all(|p| p.truncate().dot(c) + p.w > -r)
}

unsafe fn town_program(gl: &glow::Context, shadows: bool, soft: bool, patterns: bool, pop: bool) -> Result<Program, String> {
    let mut d = String::new();
    if shadows {
        d += "#define SHADOWS\n";
    }
    if soft {
        d += "#define SOFT\n";
    }
    if patterns {
        d += "#define PATTERNS\n";
    }
    if pop {
        d += "#define POP\n";
    }
    program(gl, &format!("{d}{POP_FN}{TOWN_VS}"), &format!("{d}{TOWN_FS}"))
}

unsafe fn program(gl: &glow::Context, vs: &str, fs: &str) -> Result<Program, String> {
    let id = gl.create_program()?;
    let fs = format!("#ifdef GL_FRAGMENT_PRECISION_HIGH\nprecision highp float;\n#else\nprecision mediump float;\n#endif\n{fs}");
    for (kind, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, &fs)] {
        let s = gl.create_shader(kind)?;
        gl.shader_source(s, &format!("#version 100\n{src}"));
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            return Err(format!("{}\n{src}", gl.get_shader_info_log(s)));
        }
        gl.attach_shader(id, s);
        gl.delete_shader(s);
    }
    for (i, a) in ATTRIBUTES.iter().enumerate() {
        gl.bind_attrib_location(id, i as u32, a);
    }
    gl.link_program(id);
    if !gl.get_program_link_status(id) {
        return Err(gl.get_program_info_log(id));
    }
    let mut uniforms = HashMap::new();
    for n in [
        "uVP", "uInv", "uLight", "uSun", "uSunCol", "uAmbUp", "uAmbDown", "uFogCol", "uEye", "uNight", "uTime",
        "uMirror", "uPop", "uShadow", "uSize", "uZenith", "uHorizon", "uWater", "uSnow", "uBlossom", "uLeaf", "uFog",
    ] {
        if let Some(l) = gl.get_uniform_location(id, n) {
            uniforms.insert(n, l);
        }
    }
    Ok(Program { id, uniforms })
}

/// Springy deformation around recently changed blocks.
const POP_FN: &str = "
#ifdef POP
uniform vec4 uPop[4];
vec3 wobble(vec3 p) {
    for (int i = 0; i < 4; i++) {
        vec3 d = p - uPop[i].xyz;
        float w = (1.0 - smoothstep(0.55, 1.5, length(d.xz))) * (1.0 - smoothstep(0.86, 1.7, abs(d.y - 0.3)));
        p += d * vec3(0.55, 1.0, 0.55) * (uPop[i].w * w);
    }
    return p;
}
#else
vec3 wobble(vec3 p) { return p; }
#endif
";

const TOWN_VS: &str = "
attribute vec3 aPos;
attribute vec4 aNrm;
attribute vec4 aCol;
uniform mat4 uVP, uLight;
uniform vec3 uSun, uSunCol, uAmbUp, uAmbDown, uEye;
uniform float uNight, uTime, uMirror, uSnow, uBlossom;
uniform vec4 uLeaf;
uniform vec2 uFog;
varying vec3 vAmb, vSun, vShadow;
varying float vFog;
#ifdef PATTERNS
varying vec4 vTex; // position in the pattern, strength of joints, variation of stones
#endif
void main() {
    vec3 p = wobble(aPos);
    vec3 n = aNrm.xyz * (1.0 / 127.0);
    float m = aNrm.w;
    float tree = step(13.5, m) * step(m, 14.5);
    float leaf = step(2.5, m) * step(m, 3.5) + tree;
    float lawn = step(12.5, m) * step(m, 13.5);
    float bulb = step(14.5, m);
    float boat = step(4.5, m) * step(m, 5.5);
    p.x += leaf * sin(uTime * 1.7 + p.x * 2.3 + p.z * 1.7) * 0.014;
    p.y += boat * sin(uTime * 1.3 + p.x * 0.7 + p.z) * 0.018;
    vec3 col = aCol.rgb;
    float spot = 0.5 + 0.5 * sin(aPos.x * 1.9 + aPos.z * 2.7);
    float green = smoothstep(0.02, 0.10, col.g - max(col.r, col.b)) * (leaf + lawn * 0.45);
    col = mix(col, uLeaf.rgb * col.g * vec3(1.55, 1.0 + 0.8 * spot, 1.3), green * uLeaf.a);
    col = mix(col, vec3(1.62, 1.02 + 0.24 * spot, 1.26) * col.g, tree * green * uBlossom * (0.82 + 0.18 * spot));
    float shine = step(1.5, m) * step(m, 2.5) + step(3.5, m) * step(m, 4.5) + bulb;
    float snow = uSnow * smoothstep(0.12, 0.50, n.y) * (1.0 - shine) * (1.0 - 0.6 * tree) * (0.84 + 0.14 * sin(aPos.x * 5.1 + aPos.z * 3.7));
    col = mix(col, vec3(0.86, 0.90, 0.97), snow);
    float ndl = max(dot(n, uSun), 0.0);
    vAmb = col * mix(uAmbDown, uAmbUp, n.y * 0.5 + 0.5);
    vSun = col * uSunCol * ndl;
    vec3 eye = normalize(uEye - p);
    float glass = step(1.5, m) * step(m, 2.5);
    float lamp = step(3.5, m) * step(m, 4.5);
    // Panes catch some sky by day and are lit from inside at night.
    vAmb += glass * uAmbUp * (0.10 + 0.5 * pow(1.0 - abs(dot(n, eye)), 2.0));
    float lit = glass * smoothstep(0.17, 0.2, col.r) * smoothstep(0.3, 0.7, uNight);
    vAmb = mix(vAmb, vec3(1.0, 0.78, 0.42), lit);
    vAmb = mix(vAmb, vec3(1.0, 0.90, 0.66), lamp * (0.35 + 0.65 * uNight));
    vAmb = mix(vAmb, col * 1.12, bulb * (0.5 + 0.5 * uNight) * (0.86 + 0.14 * sin(uTime * 2.6 + aPos.x * 23.0)));
    vSun *= 1.0 - max(max(lit, lamp), bulb);
    vShadow = (uLight * vec4(p + n * 0.045, 1.0)).xyz * 0.5 + 0.5;
    float dist = distance(p, uEye);
    vFog = smoothstep(uFog.x, uFog.y, dist);
#ifdef PATTERNS
    // Walls and roofs are flat, so the direction along them is the same for all their corners.
    float u = dot(aPos.xz, normalize(vec2(-n.z, n.x) + vec2(0.0001, 0.0)));
    float v = aPos.y;
    vTex = vec4(0.25, 0.25, 0.0, 0.0);
    if (m > 0.5 && m < 1.5) vTex = vec4(u * 7.0, v * 11.0, 0.17, 0.17);
    else if (m > 12.5) vTex = vec4(0.25, 0.25, 0.0, 0.0);
    else if (m > 11.5) vTex = vec4(u * 7.0, 0.25, 0.20, 0.05);
    else if (m > 10.5) vTex = vec4(u * 11.0, v * 17.0, 0.13, 0.20);
    else if (m > 9.5) vTex = vec4(aPos.x * 4.3, aPos.z * 5.5, 0.09, 0.12);
    else if (m > 8.5) vTex = vec4(u * 4.6, v * 7.0, 0.15, 0.17);
    else if (m > 7.5) vTex = vec4(u * 10.0, 0.25, 0.16, 0.09);
    else if (m > 6.5) vTex = vec4(0.25, v * 13.0, 0.17, 0.05);
    else if (m > 5.5) vTex = vec4(u * 7.5, v * 17.0, 0.13, 0.17);
    vTex.zw *= clamp(vec2(1.6, 1.9) - dist * vec2(0.05, 0.04), 0.0, 1.0) * (1.0 - 0.75 * snow);
#endif
    if (uMirror < 0.0) {
        p.x += sin(p.y * 7.0 + uTime * 1.8) * 0.035 * min(p.y, 1.0);
        p.z += sin(p.y * 5.0 + uTime * 1.3) * 0.025 * min(p.y, 1.0);
        p.y = min(-p.y, 0.0);
    }
    gl_Position = uVP * vec4(p, 1.0);
}";

const TOWN_FS: &str = "
varying vec3 vAmb, vSun, vShadow;
varying float vFog;
#ifdef PATTERNS
varying vec4 vTex;
#endif
uniform vec3 uFogCol;
uniform float uSize;
#ifdef SHADOWS
uniform sampler2D uShadow;
float tap(vec2 uv, float z) {
    vec4 t = texture2D(uShadow, uv);
    return step(z, dot(t.rgb, vec3(1.0, 1.0 / 255.0, 1.0 / 65025.0)));
}
float lit() {
    vec2 e = abs(vShadow.xy - 0.5);
    if (max(e.x, e.y) > 0.495) return 1.0;
    float z = vShadow.z - 0.0009;
#ifdef SOFT
    vec2 t = vShadow.xy * uSize - 0.5;
    vec2 f = fract(t);
    vec2 b = (floor(t) + 0.5) / uSize;
    float s = 1.0 / uSize;
    float x0 = mix(tap(b, z), tap(b + vec2(s, 0.0), z), f.x);
    float x1 = mix(tap(b + vec2(0.0, s), z), tap(b + vec2(s, s), z), f.x);
    return mix(x0, x1, f.y);
#else
    return tap(vShadow.xy, z);
#endif
}
#else
float lit() { return 1.0; }
#endif
void main() {
    vec3 c = vAmb + vSun * lit();
#ifdef PATTERNS
    float row = floor(vTex.y);
    float x = vTex.x + 0.5 * mod(row, 2.0);
    float joint = max(smoothstep(0.82, 1.0, abs(fract(x) - 0.5) * 2.0), smoothstep(0.68, 1.0, fract(vTex.y)));
    vec2 h = fract(vec2(floor(x), row) * vec2(0.1031, 0.2973) + 0.17);
    h += dot(h, h.yx + 19.19);
    c *= 1.0 - vTex.z * joint + vTex.w * (fract((h.x + h.y) * h.x) - 0.5);
#endif
    gl_FragColor = vec4(mix(c, uFogCol, vFog), 1.0);
}";

const CASTER_VS: &str = "
attribute vec3 aPos;
attribute vec4 aNrm;
attribute vec4 aCol;
uniform mat4 uVP;
varying float vZ;
void main() {
    gl_Position = uVP * vec4(wobble(aPos), 1.0) + aNrm * 0.0 + aCol * 0.0;
    vZ = gl_Position.z * 0.5 + 0.5;
}";

const CASTER_FS: &str = "
varying float vZ;
void main() {
    vec3 e = fract(min(vZ, 0.99999) * vec3(1.0, 255.0, 65025.0));
    e.xy -= e.yz * (1.0 / 255.0);
    gl_FragColor = vec4(e, 1.0);
}";

const SKY_VS: &str = "
attribute vec2 aPos;
uniform mat4 uInv;
varying vec3 vDir;
void main() {
    vec4 a = uInv * vec4(aPos, -1.0, 1.0);
    vec4 b = uInv * vec4(aPos, 1.0, 1.0);
    vDir = b.xyz / b.w - a.xyz / a.w;
    gl_Position = vec4(aPos, 0.0, 1.0);
}";

const SKY_FS: &str = "
varying vec3 vDir;
uniform vec3 uZenith, uHorizon;
uniform float uNight;
void main() {
    vec3 d = normalize(vDir);
    vec3 c = mix(uHorizon, uZenith, smoothstep(0.0, 0.5, d.y));
    if (uNight > 0.6 && d.y > 0.0) {
        vec2 p = d.xz / (d.y + 0.6) * 42.0;
        vec2 i = floor(p);
        float h = fract(sin(dot(i, vec2(12.9898, 78.233))) * 43758.5453);
        float s = step(0.93, h) * smoothstep(0.16, 0.0, length(fract(p) - 0.5));
        c += s * (uNight - 0.6) * 2.0 * smoothstep(0.02, 0.2, d.y);
    }
    gl_FragColor = vec4(c, 1.0);
}";

const WATER_VS: &str = "
attribute vec2 aPos;
uniform mat4 uVP;
uniform vec3 uEye;
varying vec2 vP;
varying vec3 vEye;
void main() {
    vP = uEye.xz + aPos * 380.0;
    vEye = vec3(-aPos.x * 380.0, uEye.y, -aPos.y * 380.0);
    gl_Position = uVP * vec4(vP.x, 0.0, vP.y, 1.0);
}";

const WATER_FS: &str = "
varying vec2 vP;
varying vec3 vEye;
uniform vec3 uWater, uZenith, uHorizon, uSun, uSunCol;
uniform vec2 uFog;
uniform float uTime;
void main() {
    float dist = length(vEye);
    vec3 v = vEye / dist;
    float near = 1.0 / (1.0 + dist * dist * 0.0009);
#ifdef GL_FRAGMENT_PRECISION_HIGH
    vec2 a = vP * 1.9 + vec2(uTime * 0.31, uTime * 0.23);
    vec2 b = vP.yx * 1.15 - vec2(uTime * 0.27, uTime * 0.19);
    vec2 w = vec2(sin(a.x + sin(a.y * 1.3) * 1.4) + sin(b.x * 1.7 + b.y), sin(a.y + sin(b.x * 1.1) * 1.4) + sin(b.y * 1.9 - a.x * 0.6));
#else
    vec2 w = vec2(0.0); // half floats are too coarse for the waves
#endif
    vec3 n = normalize(vec3(w.x * 0.022 * near, 1.0, w.y * 0.022 * near));
    float f = 1.0 - max(dot(n, v), 0.0);
    f = 0.04 + 0.96 * f * f * f * f;
    vec3 sky = mix(uHorizon, uZenith, 0.35);
    vec3 c = mix(uWater * (1.0 + 0.028 * (w.x + w.y) * near), sky, f * 0.85);
    vec3 r = reflect(-v, n);
    float g = max(dot(r, uSun), 0.0);
    g *= g; g *= g; g *= g; g *= g; g *= g; g *= g;
    c += uSunCol * g * 0.7;
    float far = smoothstep(uFog.x, uFog.y * 1.6, dist);
    c = mix(c, uHorizon, far);
    gl_FragColor = vec4(c, max(0.80 - f * 0.35, far));
}";

const FOAM_VS: &str = "
attribute vec3 aPos;
attribute vec4 aNrm;
attribute vec4 aCol;
uniform mat4 uVP;
uniform vec3 uEye;
uniform vec2 uFog;
varying vec3 vP;
varying float vFog;
void main() {
    vP = vec3(aNrm.x / 127.0, aPos.x, aPos.z);
    vFog = smoothstep(uFog.x, uFog.y, distance(aPos, uEye));
    gl_Position = uVP * vec4(aPos, 1.0) + aCol * 0.0;
}";

const FOAM_FS: &str = "
varying vec3 vP;
varying float vFog;
uniform float uTime, uLight;
void main() {
    float d = vP.x + 0.05 * sin(vP.y * 7.0 + uTime) + 0.05 * sin(vP.z * 6.0 - uTime * 0.8);
    float shore = 1.0 - smoothstep(0.12, 0.20, d);
    float t = fract(uTime * 0.16 + 0.1 * sin(vP.y * 0.9 + vP.z * 0.7));
    float ring = 1.0 - smoothstep(0.0, 0.05, abs(d - 0.15 - t * 0.75));
    float a = max(shore * 0.75, ring * 0.6 * (1.0 - t));
    gl_FragColor = vec4(vec3(uLight), a * (1.0 - vFog));
}";

const COPY_VS: &str = "
attribute vec2 aPos;
uniform vec2 uFog; // visible part of the picture
varying vec2 vP;
void main() {
    vP = aPos * uFog * 0.5 + 0.5;
    gl_Position = vec4(aPos, 0.0, 1.0);
}";

const COPY_FS: &str = "
varying vec2 vP;
uniform sampler2D uShadow;
void main() { gl_FragColor = vec4(texture2D(uShadow, vP).rgb, 1.0); }";

const FX_VS: &str = "
attribute vec3 aPos;
attribute vec4 aNrm;
attribute vec4 aCol;
uniform mat4 uVP;
uniform vec3 uEye, uFogCol;
uniform vec2 uFog;
uniform float uLight;
varying vec4 vCol;
void main() {
    vCol = vec4(mix(aCol.rgb * uLight, uFogCol, smoothstep(uFog.x, uFog.y, distance(aPos, uEye))), aCol.a);
    gl_Position = uVP * vec4(aPos, 1.0) + aNrm * 0.0;
}";

const FX_FS: &str = "
varying vec4 vCol;
void main() { gl_FragColor = vCol; }";
