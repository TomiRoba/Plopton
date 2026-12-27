//! JNI bindings, the counterpart of `Native.java`.
//!
//! The game lives on the GL thread. The mutex only guards against mistakes and
//! is never contended during normal operation.
#![cfg(target_os = "android")]

use jni::objects::{JByteArray, JClass, JIntArray, JString};
use jni::sys::{jboolean, jbyteArray, jfloat, jint, jintArray, jstring};
use jni::JNIEnv;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::Mutex;
use town_core::mesh::Season;
use town_core::weather::Forecast;
use town_core::{film, glow, mesh, music, sound, Event, Game};

static GAME: Mutex<Option<Game>> = Mutex::new(None);

#[link(name = "EGL")]
extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> *const c_void;
}
#[link(name = "dl")]
extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(lib: *mut c_void, name: *const c_char) -> *mut c_void;
}

fn with<R>(f: impl FnOnce(&mut Game) -> R) -> R {
    let mut g = GAME.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Game::new))
}

fn load_gl() -> glow::Context {
    unsafe {
        // eglGetProcAddress may not know core functions on old Android versions.
        let lib = dlopen(c"libGLESv2.so".as_ptr(), 2);
        glow::Context::from_loader_function_cstr(|n: &CStr| {
            let p = if lib.is_null() { std::ptr::null_mut() } else { dlsym(lib, n.as_ptr()) };
            if p.is_null() { eglGetProcAddress(n.as_ptr()) } else { p.cast_const() }
        })
    }
}

macro_rules! export {
    ($name:ident ( $env:ident $(, $a:ident : $t:ty)* ) $(-> $r:ty)? $body:block) => {
        #[no_mangle]
        #[allow(unused_mut, unused_variables, non_snake_case)]
        pub extern "system" fn $name(mut $env: JNIEnv, _: JClass $(, $a: $t)*) $(-> $r)? $body
    };
}

fn text(env: &JNIEnv, s: &str) -> jstring {
    env.new_string(s).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

fn bytes(env: &JNIEnv, b: &[u8]) -> jbyteArray {
    env.byte_array_from_slice(b).map_or(std::ptr::null_mut(), JByteArray::into_raw)
}

fn ints(env: &JNIEnv, v: &[i32]) -> jintArray {
    let Ok(a) = env.new_int_array(v.len() as i32) else { return std::ptr::null_mut() };
    let _ = env.set_int_array_region(&a, 0, v);
    JIntArray::into_raw(a)
}

export!(Java_io_github_tomiroba_town_Native_attach(env) -> jstring {
    match with(|g| unsafe { g.attach(load_gl()) }) {
        Ok(()) => std::ptr::null_mut(),
        Err(e) => text(&env, &e),
    }
});

export!(Java_io_github_tomiroba_town_Native_resize(env, w: jint, h: jint, density: jfloat) {
    with(|g| {
        g.resize(w, h);
        g.set_density(density);
    });
});

export!(Java_io_github_tomiroba_town_Native_frame(env, dt: jfloat) -> jfloat {
    with(|g| {
        g.frame(dt);
        g.render_scale()
    })
});

export!(Java_io_github_tomiroba_town_Native_poll(env) -> jint {
    with(|g| match g.poll_event() {
        None => -1,
        Some(Event::Place { level, color }) => i32::from(level) << 8 | i32::from(color),
        Some(Event::Remove { level }) => 1 << 16 | i32::from(level) << 8,
        Some(Event::Splash) => 2 << 16,
        Some(Event::Hold) => 3 << 16,
        Some(Event::Learned(l)) => 4 << 16 | i32::from(l) << 8,
    })
});

export!(Java_io_github_tomiroba_town_Native_touch(env, action: jint, id: jint, x: jfloat, y: jfloat) {
    with(|g| match action {
        0 => g.touch_down(id, x, y),
        1 => g.touch_move(id, x, y),
        2 => g.touch_up(id, false),
        _ => g.touch_up(id, true),
    });
});

export!(Java_io_github_tomiroba_town_Native_state(env) -> jint {
    with(|g| i32::from(g.can_undo()) | i32::from(g.can_redo()) << 1 | i32::from(g.is_active()) << 2)
});

export!(Java_io_github_tomiroba_town_Native_color(env, c: jint) { with(|g| g.set_color(c as u8)); });
export!(Java_io_github_tomiroba_town_Native_erase(env, on: jboolean) { with(|g| g.set_erase(on != 0)); });
export!(Java_io_github_tomiroba_town_Native_undo(env) { with(Game::undo); });
export!(Java_io_github_tomiroba_town_Native_redo(env) { with(Game::redo); });
export!(Java_io_github_tomiroba_town_Native_clear(env) { with(Game::clear); });
export!(Java_io_github_tomiroba_town_Native_surprise(env, seed: jint) { with(|g| g.surprise(seed as u32)); });
export!(Java_io_github_tomiroba_town_Native_day(env, t: jfloat, now: jboolean) { with(|g| g.set_day(t, now != 0)); });
export!(Java_io_github_tomiroba_town_Native_step(env) -> jint { with(|g| g.quality_step() as jint) });
export!(Java_io_github_tomiroba_town_Native_blocks(env) -> jint { with(|g| g.blocks() as jint) });
export!(Java_io_github_tomiroba_town_Native_unsaved(env) -> jboolean { with(|g| jboolean::from(g.take_unsaved())) });

export!(Java_io_github_tomiroba_town_Native_teach(env, known: jint, lesson: jint) {
    with(|g| g.teach(known as u32, u8::try_from(lesson).ok()));
});

// 0 spring to 3 winter; 0 changing, 1 clear, 2 rain or snow, 3 fog.
export!(Java_io_github_tomiroba_town_Native_world(env, season: jint, weather: jint, festive: jboolean, now: jboolean) {
    let season = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter][season.clamp(0, 3) as usize];
    let weather = [Forecast::Changing, Forecast::Clear, Forecast::Wet, Forecast::Fog][weather.clamp(0, 3) as usize];
    with(|g| g.set_world(season, weather, festive != 0, now != 0));
});

export!(Java_io_github_tomiroba_town_Native_seed(env, seed: jint) { with(|g| g.seed(seed as u32)); });

// Returns the number of frames, 0 if it is not possible.
export!(Java_io_github_tomiroba_town_Native_filmStart(env, w: jint, h: jint) -> jint {
    with(|g| g.film_start(w, h).map_or(0, |()| film::FRAMES as jint))
});

export!(Java_io_github_tomiroba_town_Native_filmFrame(env) -> jbyteArray {
    match with(Game::film_frame) {
        Some(frame) => bytes(&env, &frame),
        None => std::ptr::null_mut(),
    }
});

export!(Java_io_github_tomiroba_town_Native_filmEnd(env) { with(Game::film_end); });

export!(Java_io_github_tomiroba_town_Native_quality(env, tier: jint, step: jint) {
    with(|g| g.set_quality(u8::try_from(tier).ok(), step.max(0) as usize));
});

export!(Java_io_github_tomiroba_town_Native_save(env) -> jbyteArray {
    let data = with(|g| g.save());
    bytes(&env, &data)
});

export!(Java_io_github_tomiroba_town_Native_load(env, data: JByteArray) -> jboolean {
    let Ok(d) = env.convert_byte_array(&data) else { return 0 };
    with(|g| jboolean::from(g.load(&d)))
});

export!(Java_io_github_tomiroba_town_Native_code(env) -> jstring {
    let code = with(|g| g.code());
    text(&env, &code)
});

export!(Java_io_github_tomiroba_town_Native_loadCode(env, code: JString) -> jboolean {
    let Ok(s) = env.get_string(&code) else { return 0 };
    let s: String = s.into();
    with(|g| jboolean::from(g.load_code(&s)))
});

// Width, height and ARGB pixels, top row first.
export!(Java_io_github_tomiroba_town_Native_pixels(env) -> jintArray {
    let Some((w, h, px)) = with(|g| g.pixels()) else { return std::ptr::null_mut() };
    let mut out = Vec::with_capacity(px.len() / 4 + 2);
    out.extend([w, h]);
    for row in px.chunks(w as usize * 4).rev() {
        out.extend(row.chunks(4).map(|p| i32::from_be_bytes([255, p[0], p[1], p[2]])));
    }
    ints(&env, &out)
});

// Wall and roof colour of every palette entry.
export!(Java_io_github_tomiroba_town_Native_palette(env) -> jintArray {
    let v: Vec<i32> = mesh::PALETTE.iter().flat_map(|c| [c.0, c.1]).map(|c| (c | 0xFF00_0000) as i32).collect();
    ints(&env, &v)
});

export!(Java_io_github_tomiroba_town_Native_sounds(env, dir: JString) {
    let Ok(d) = env.get_string(&dir) else { return };
    let d: String = d.into();
    for (name, wav) in sound::all() {
        let _ = std::fs::write(format!("{d}/{name}.wav"), wav);
    }
});

// Takes a few seconds on old phones.
export!(Java_io_github_tomiroba_town_Native_music(env, dir: JString) {
    let Ok(d) = env.get_string(&dir) else { return };
    let d: String = d.into();
    for (name, wav) in music::all() {
        // Never leave half a file behind.
        let _ = std::fs::write(format!("{d}/{name}.part"), wav).and_then(|()| std::fs::rename(format!("{d}/{name}.part"), format!("{d}/{name}.wav")));
    }
});
