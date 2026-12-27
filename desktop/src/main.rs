//! Desktop shell for development.
//!
//! ```text
//! town-desktop                     interactive window
//! town-desktop --shot out.png ...  render one picture and quit
//!   --seed 4  --day 0.42  --view yaw,pitch,dist  --size 1080x1920
//!   --tap x,y --after 5  build a block and stop some frames later
//!   --lesson 0..15   the result of one lesson of the tutorial, --ghost its next step
//!   --season 0..3  --weather 1..3  --festive
//!   --clearing       the weather ends, a rainbow follows rain
//!   --film out.yuv   writes the film of the town as raw I420 frames of 720x1280
//!   --quality 0..3  --frames 90  --code <shared town>  --empty
//! ```

use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext, Version};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{GlSurface, Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use std::num::NonZeroU32;
use std::time::Instant;
use town_core::mesh::Season;
use town_core::weather::Forecast;
use town_core::{lessons, Game};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowId};

struct Gl {
    window: Window,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
}

struct App {
    game: Game,
    gl: Option<Gl>,
    args: Vec<String>,
    last: Instant,
    cursor: (f32, f32),
    color: u8,
    day: f32,
}

impl App {
    fn arg(&self, name: &str) -> Option<&str> {
        let i = self.args.iter().position(|a| a == name)?;
        self.args.get(i + 1).map(String::as_str)
    }

    fn num<T: std::str::FromStr>(&self, name: &str, default: T) -> T {
        self.arg(name).and_then(|v| v.parse().ok()).unwrap_or(default)
    }

    /// Builds what a lesson teaches, by doing what it asks for.
    fn lesson(&mut self, n: u8) {
        let color = self.num("--color", 0);
        self.game.set_color(color);
        self.game.teach(0, Some(n));
        let steps = match n {
            lessons::ROW => 4,
            lessons::REMOVE => 3,
            _ => 20,
        };
        for i in 0..self.num("--steps", steps) {
            if n == lessons::ROW {
                // The neighbour needs another colour.
                self.game.set_color(if i < 2 { color } else { self.num("--second", 8) });
                self.game.teach(0, Some(if i < 2 { lessons::HOUSE } else { n }));
            }
            if n == lessons::REMOVE {
                self.game.teach(0, Some(lessons::TOWER));
            }
            let Some(t) = self.game.ghost() else { break };
            self.game.place(t);
        }
        let ghost = n == lessons::REMOVE || self.args.iter().any(|a| a == "--ghost");
        self.game.teach(0, ghost.then_some(n));
        let save = self.game.save();
        self.game.load(&save);
    }

    fn shot(&mut self, path: &str) {
        let frames = self.num("--frames", 90);
        let start = Instant::now();
        for _ in 0..frames {
            self.game.frame(1.0 / 60.0);
        }
        if let Some((x, y)) = self.arg("--tap").and_then(|v| v.split_once(',')) {
            let (x, y): (f32, f32) = (x.parse().expect("x"), y.parse().expect("y"));
            self.game.touch_down(0, x, y);
            self.game.touch_up(0, false);
            for _ in 0..self.num("--after", 5) {
                self.game.frame(1.0 / 60.0);
            }
        }
        let (w, h, px) = self.game.pixels().expect("renderer");
        let per_frame = start.elapsed().as_secs_f32() * 1000.0 / frames as f32;
        println!("{} blocks, {:?} calls/triangles, {per_frame:.2} ms per frame", self.game.blocks(), self.game.stats());
        let row = w as usize * 4;
        let flipped: Vec<u8> = px.chunks(row).rev().flatten().copied().collect();
        let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), w as u32, h as u32);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&flipped).unwrap();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let shot = self.arg("--shot").map(str::to_owned);
        let size = self.arg("--size").and_then(|s| s.split_once('x')).map_or((1280, 800), |(w, h)| {
            (w.parse().expect("width"), h.parse().expect("height"))
        });
        let attributes = Window::default_attributes()
            .with_title("Town")
            .with_visible(shot.is_none())
            .with_inner_size(PhysicalSize::new(size.0, size.1));
        let template = ConfigTemplateBuilder::new().with_depth_size(24).with_multisampling(4);
        let (window, config) = DisplayBuilder::new()
            .with_window_attributes(Some(attributes))
            .build(el, template, |mut c| c.next().expect("OpenGL config"))
            .expect("window");
        let window = window.unwrap();
        let handle = window.window_handle().unwrap().as_raw();
        let display = config.display();
        let ctx = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::Gles(Some(Version::new(2, 0))))
            .build(Some(handle));
        let surface = unsafe {
            display
                .create_window_surface(&config, &window.build_surface_attributes(Default::default()).unwrap())
                .expect("surface")
        };
        let context = unsafe { display.create_context(&config, &ctx).expect("OpenGL ES context") }
            .make_current(&surface)
            .unwrap();
        let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));
        let gl = unsafe {
            town_core::glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s))
        };

        if let Some(q) = self.arg("--quality").and_then(|q| q.parse().ok()) {
            self.game.set_quality(Some(q), 0);
        } else {
            self.game.set_quality(Some(3), 0);
        }
        unsafe { self.game.attach(gl).unwrap_or_else(|e| panic!("{e}")) };
        let s = window.inner_size();
        self.game.resize(s.width as i32, s.height as i32);
        self.game.set_density(if shot.is_some() { 1.0 } else { window.scale_factor() as f32 });
        if let Some(code) = self.arg("--code").map(str::to_owned) {
            assert!(self.game.load_code(&code), "bad code");
        } else if let Some(n) = self.arg("--lesson").and_then(|n| n.parse().ok()) {
            self.lesson(n);
        } else if !self.args.iter().any(|a| a == "--empty") {
            self.game.surprise(self.num("--seed", 4));
        }
        self.day = self.num("--day", 0.42);
        let season = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter][self.num("--season", 1usize)];
        let forecast = [Forecast::Changing, Forecast::Clear, Forecast::Wet, Forecast::Fog][self.num("--weather", 1usize)];
        let festive = self.args.iter().any(|a| a == "--festive");
        self.game.set_world(season, forecast, festive, shot.is_some());
        if self.args.iter().any(|a| a == "--clearing") {
            self.game.set_world(season, Forecast::Clear, festive, false);
        }
        self.game.set_day(self.day, true);
        if let Some(v) = self.arg("--view") {
            let v: Vec<f32> = v.split(',').map(|x| x.parse().expect("number")).collect();
            self.game.set_view(v[0], v[1], v[2]);
        }
        self.gl = Some(Gl { window, surface, context });
        if let Some(path) = self.arg("--film") {
            use std::io::Write;
            let mut out = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
            let start = Instant::now();
            self.game.film_start(720, 1280).unwrap();
            while let Some(frame) = self.game.film_frame() {
                out.write_all(&frame).unwrap();
            }
            self.game.film_end();
            println!("filmed in {:?}", start.elapsed());
        }
        if let Some(path) = shot {
            self.shot(&path);
            el.exit();
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some(gl) = &self.gl else { return };
        match e {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                if let (Some(w), Some(h)) = (NonZeroU32::new(s.width), NonZeroU32::new(s.height)) {
                    gl.surface.resize(&gl.context, w, h);
                    self.game.resize(s.width as i32, s.height as i32);
                }
            }
            WindowEvent::CursorMoved { position: p, .. } => {
                let old = self.cursor;
                self.cursor = (p.x as f32, p.y as f32);
                let (dx, dy) = (self.cursor.0 - old.0, self.cursor.1 - old.1);
                self.game.touch_move(0, self.cursor.0, self.cursor.1);
                // The right button drags the town with a second, fixed finger.
                self.game.touch_move(2, self.cursor.0 + dx * 0.0 + 300.0, self.cursor.1 + dy * 0.0);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (x, y) = self.cursor;
                match (button, state) {
                    (MouseButton::Left, ElementState::Pressed) => self.game.touch_down(0, x, y),
                    (MouseButton::Left, ElementState::Released) => self.game.touch_up(0, false),
                    (MouseButton::Right, ElementState::Pressed) => {
                        self.game.touch_down(0, x, y);
                        self.game.touch_down(2, x + 300.0, y);
                    }
                    (MouseButton::Right, ElementState::Released) => {
                        self.game.touch_up(0, true);
                        self.game.touch_up(2, true);
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 60.0,
                };
                self.game.zoom(0.88f32.powf(y));
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(k), state: ElementState::Pressed, .. },
                ..
            } => match k {
                KeyCode::KeyZ => self.game.undo(),
                KeyCode::KeyY => self.game.redo(),
                KeyCode::KeyR => self.game.surprise(self.last.elapsed().subsec_nanos()),
                KeyCode::KeyC => self.game.clear(),
                KeyCode::KeyE => self.game.set_erase(true),
                KeyCode::Space => {
                    self.color = (self.color + 1) % town_core::town::COLORS as u8;
                    self.game.set_color(self.color);
                }
                KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                    let d = if k == KeyCode::ArrowLeft { -0.05 } else { 0.05 };
                    self.day = (self.day + d).clamp(0.0, 1.0);
                    self.game.set_day(self.day, false);
                }
                KeyCode::Escape => el.exit(),
                _ => {}
            },
            WindowEvent::RedrawRequested => {
                let dt = self.last.elapsed().as_secs_f32();
                self.last = Instant::now();
                self.game.frame(dt);
                while self.game.poll_event().is_some() {}
                let _ = gl.surface.swap_buffers(&gl.context);
                gl.window.request_redraw();
            }
            _ => {}
        }
    }
}

fn main() {
    let mut app = App {
        game: Game::new(),
        gl: None,
        args: std::env::args().skip(1).collect(),
        last: Instant::now(),
        cursor: (0.0, 0.0),
        color: 0,
        day: 0.42,
    };
    EventLoop::new().unwrap().run_app(&mut app).unwrap();
}
