//! Draws without a window of its own. On Windows the graphics card then shows the picture itself
//! (`straight`). Where that does not work, finished pictures are fetched and handed over: GTK's
//! own widget for OpenGL turns the whole window over to the graphics card, frame and all, and
//! that goes wrong with some drivers; a picture can go anywhere, but takes longer on a full screen.
//! On Windows all this happens in a program of its own (`apart`), if that can be started.
use super::{
    draw::{Ready, Stage},
    gl::{self, Canvas, Gl},
    run::{Now, Size},
};
use glow::HasContext;
use gtk::cairo::{Format, ImageSurface};
use std::{
    cell::OnceCell,
    collections::VecDeque,
    time::{Duration, Instant},
};

#[cfg(not(windows))]
mod straight {
    //! Not here.
    pub type Place = (i32, i32, i32, i32);
    pub enum Straight {}
    impl Straight {
        pub fn begin(&self) {
            match *self {}
        }
        pub fn put(&self, _: Place) -> i32 {
            match *self {}
        }
        pub fn away(&self) {
            match *self {}
        }
        pub fn swap(&self) -> bool {
            match *self {}
        }
    }
}
#[cfg(windows)]
use super::straight;
use straight::{Place, Straight};

fn clock(gl: &Gl) -> bool {
    let version = gl.version();
    (version.major, version.minor) >= (3, 3)
}
pub struct Screen {
    // (the window belongs to the context; both stay until Soranix ends. None: `straight` has one)
    context: Option<std::mem::ManuallyDrop<(gtk::gdk::Window, gtk::gdk::GLContext)>>,
    pub(super) gl: Gl,
    straight: OnceCell<Option<Straight>>,
    /// The graphics card can tell how long it took.
    clock: bool,
}
/// Pictures of 4K would come too slowly on a laptop. They are drawn smaller and stretched, and
/// those of a heavy preset too: `fine` is the part of each side that is left.
fn drawn(size: Size, fine: f64) -> Size {
    const MOST: f64 = 2560. * 1440.;
    let by = (MOST / (size.w as f64 * size.h as f64)).sqrt().min(1.) * fine;
    Size { w: ((size.w as f64 * by) as i32).max(1), h: ((size.h as f64 * by) as i32).max(1) }
}
/// How fine the pictures are drawn, so that they come in time on every computer.
struct Pace {
    fine: f64,
    /// How long the last ones took the graphics card, in ms.
    took: VecDeque<f64>,
    /// For so many pictures it could have been finer.
    easy: u32,
}
impl Pace {
    const STEPS: [f64; 5] = [1., 0.85, 0.7, 0.6, 0.5];
    /// There are 16.7 ms for a picture, and the rest of the screen needs some too.
    const LONG: f64 = 11.;
    const GOOD: f64 = 8.;
    fn new() -> Self {
        Self { fine: 1., took: VecDeque::new(), easy: 0 }
    }
    fn note(&mut self, ms: f64) {
        self.took.push_back(ms);
        if self.took.len() < 30 {
            return;
        }
        // (one that had to wait for something else says nothing)
        let mut all: Vec<f64> = self.took.iter().copied().collect();
        self.took.pop_front();
        all.sort_by(f64::total_cmp);
        let now = all[all.len() / 2];
        let fits = |fine: &f64| now * (fine / self.fine).powi(2) <= Self::GOOD;
        let best = Self::STEPS.into_iter().find(fits).unwrap_or(0.5);
        self.easy = if best > self.fine { self.easy + 1 } else { 0 };
        // Smaller at once, larger only when it stays easy.
        if now > Self::LONG && best < self.fine || self.easy > 240 {
            *self = Self { fine: best, ..Self::new() }
        }
    }
}
/// What is open while the window is: everything here goes when it closes.
pub struct Picture {
    stage: Stage,
    /// Upside down, as cairo wants it.
    turned: Canvas,
    /// The way back from the graphics card. A picture is fetched when the next one is made: by
    /// then it is ready and nobody has to wait.
    ways: [glow::Buffer; 2],
    on_its_way: Option<usize>,
    pub surface: Option<ImageSurface>,
    /// There was one already.
    pub drawn: bool,
    pace: Pace,
    clocks: Vec<glow::Query>,
    running: VecDeque<glow::Query>,
    /// The letters over the picture: what they say, and how high they are.
    letters: Option<(String, i32)>,
    paper: glow::Texture,
    /// The size that is wanted now, and since when.
    wanted: (Size, Instant),
}
/// Each new size takes new pictures. While a window is dragged larger there would be a hundred
/// sets of them, so the last one is stretched until the size stays for so long.
const SETTLED: Duration = Duration::from_millis(180);
impl Screen {
    pub fn open() -> Result<Self, String> {
        let hidden = std::mem::ManuallyDrop::new(gl::hidden()?);
        let gl = gl::open()?;
        Ok(Self { context: Some(hidden), clock: clock(&gl), gl, straight: OnceCell::new() })
    }
    /// One that draws right into a window from the beginning, without GTK.
    #[cfg(windows)]
    pub fn of(straight: Straight, gl: Gl) -> Self {
        Self { context: None, clock: clock(&gl), gl, straight: OnceCell::from(Some(straight)) }
    }
    /// From now on the graphics card draws right into this window, if it can.
    pub fn over(&self, window: &gtk::gdk::Window) {
        #[cfg(not(windows))]
        {
            let _ = window;
            let _ = self.straight.set(None);
        }
        #[cfg(windows)]
        {
            if self.straight.get().is_some() {
                return;
            }
            self.straight.get_or_init(|| {
                // GTK sends its windows to the screen whole, from memory, for every change (they are
                // "layered"), and then nothing of the graphics card is seen in them. It leaves that
                // for a window with a context of its own: that is all this one is for.
                let own = window.create_gl_context().and_then(|c| c.realize().map(|_| c));
                std::mem::forget(own.inspect_err(|e| eprintln!("MilkDrop: {e}")));
                self.own();
                Straight::new(window).inspect_err(|e| eprintln!("MilkDrop takes the longer way: {e}")).ok()
            });
            // (what GTK had painted went with the old way)
            window.invalidate_rect(None, true)
        }
    }
    pub fn is_straight(&self) -> bool {
        matches!(self.straight.get(), Some(Some(_)))
    }
    #[cfg(all(test, windows))]
    pub fn mouse_goes_through(&self) -> bool {
        self.straight.get().unwrap().as_ref().unwrap().mouse_goes_through()
    }
    /// Everything about OpenGL happens after this.
    fn begin(&self) {
        match self.straight.get() {
            Some(Some(s)) => s.begin(),
            _ => self.own(),
        }
    }
    fn own(&self) {
        if let Some(context) = &self.context {
            context.1.make_current()
        }
    }
    pub fn picture(&self, size: Size, seed: u64) -> Result<Picture, String> {
        self.begin();
        let gl = &self.gl;
        let stage = Stage::new(gl.clone(), drawn(size, 1.), seed)?;
        let turned = Canvas::plain(gl, 1, 1)?;
        let ways = unsafe { [gl.create_buffer()?, gl.create_buffer()?] };
        let paper = unsafe { gl.create_texture()? };
        let mut clocks = vec![];
        for _ in 0..if self.clock { 4 } else { 0 } {
            clocks.push(unsafe { gl.create_query()? })
        }
        Ok(Picture {
            stage,
            turned,
            ways,
            on_its_way: None,
            surface: None,
            drawn: false,
            pace: Pace::new(),
            clocks,
            running: VecDeque::new(),
            letters: None,
            paper,
            wanted: (drawn(size, 1.), Instant::now()),
        })
    }
    pub fn show(&self, p: &mut Picture, ready: Ready, long: f64) -> Vec<String> {
        self.begin();
        p.stage.show(ready, long)
    }
    /// Makes the next picture. When it can't be shown straight, the one before is fetched.
    pub fn draw(&self, p: &mut Picture, size: Size, sound: &[f32], rate: u32, passed: f64) -> Result<(), String> {
        self.begin();
        let gl = &self.gl;
        while let Some(clock) = p.running.front().copied() {
            let ms = unsafe {
                if gl.get_query_parameter_u32(clock, glow::QUERY_RESULT_AVAILABLE) == 0 {
                    break;
                }
                gl.get_query_parameter_u64(clock, glow::QUERY_RESULT) as f64 / 1e6
            };
            p.running.pop_front();
            p.clocks.push(clock);
            p.pace.note(ms)
        }
        let wanted = drawn(size, p.pace.fine);
        if p.wanted.0 != wanted {
            p.wanted = (wanted, Instant::now())
        }
        if !p.drawn || p.wanted.1.elapsed() >= SETTLED {
            p.stage.resize(wanted)?
        }
        let clock = p.clocks.pop();
        unsafe { clock.inspect(|c| gl.begin_query(glow::TIME_ELAPSED, *c)) };
        p.stage.step(sound, rate, passed);
        if let Some(clock) = clock {
            unsafe { gl.end_query(glow::TIME_ELAPSED) }
            p.running.push_back(clock)
        }
        p.drawn = true;
        if self.is_straight() { Ok(()) } else { self.hand_over(p, size) }
    }
    /// Shows the last picture there. `words` say what stands over it, and `write` writes that.
    pub fn present(&self, p: &mut Picture, place: Place, words: &str, write: impl FnOnce() -> Option<ImageSurface>) {
        if !self.is_straight() {
            return;
        }
        self.begin();
        let key = if words.is_empty() { String::new() } else { format!("{words}\0{place:?}") };
        if p.letters.as_ref().map_or("", |l| &l.0[..]) != key {
            p.letters = None;
            if let Some(mut paper) = Some(()).filter(|_| !key.is_empty()).and_then(|_| write()) {
                paper.flush();
                let (w, h, row) = (paper.width(), paper.height(), paper.stride());
                if let Ok(data) = paper.data() {
                    self.write(p, (w, h, row), &data);
                    p.letters = Some((key, h))
                };
            }
        }
        self.put(p, place)
    }
    /// What stands over the picture from now on: how wide and high it is, how long a row, and
    /// the dots.
    fn write(&self, p: &Picture, (w, h, row): (i32, i32, i32), data: &[u8]) {
        let gl = &self.gl;
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(p.paper));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, row / 4);
            let (kind, dots) = (glow::RGBA8 as i32, glow::PixelUnpackData::Slice(Some(data)));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, kind, w, h, 0, glow::BGRA, glow::UNSIGNED_INT_8_8_8_8_REV, dots);
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
            gl.generate_mipmap(glow::TEXTURE_2D)
        }
    }
    /// The same for letters that are drawn already; 0 dots high: none.
    #[cfg(windows)]
    pub fn letters(&self, p: &mut Picture, (w, h): (i32, i32), data: &[u8]) {
        self.begin();
        p.letters = None;
        if w > 0 && h > 0 && data.len() == w as usize * h as usize * 4 {
            self.write(p, (w, h, w * 4), data);
            p.letters = Some((String::new(), h))
        }
    }
    /// Shows the last picture there, with the letters.
    pub fn put(&self, p: &mut Picture, place: Place) {
        let Some(Some(s)) = self.straight.get() else { return };
        self.begin();
        let up = s.put(place);
        let letters = p.letters.as_ref().map(|l| (p.paper, l.1));
        p.stage.onto(None, up, (place.2, place.3), letters);
        s.swap();
    }
    /// Nothing is shown: what GTK paints there is to be seen.
    pub fn away(&self) {
        if let Some(Some(s)) = self.straight.get() {
            s.away()
        }
    }
    fn hand_over(&self, p: &mut Picture, size: Size) -> Result<(), String> {
        let gl = &self.gl;
        let Size { w, h } = size;
        if (p.turned.w, p.turned.h) != (w, h) {
            let old = std::mem::replace(&mut p.turned, Canvas::plain(gl, w, h)?);
            old.free(gl);
            p.on_its_way = None;
            unsafe {
                for way in p.ways {
                    gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(way));
                    gl.buffer_data_size(glow::PIXEL_PACK_BUFFER, w * h * 4, glow::STREAM_READ)
                }
            }
        }
        p.stage.turn_to(&p.turned);
        let next = p.on_its_way.map_or(0, |n| 1 - n);
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(p.turned.frame));
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(p.ways[next]));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
            let to = glow::PixelPackData::BufferOffset(0);
            gl.read_pixels(0, 0, w, h, glow::BGRA, glow::UNSIGNED_INT_8_8_8_8_REV, to);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None)
        }
        // (the first one is waited for)
        let ready = p.on_its_way.replace(next).unwrap_or(next);
        self.fetch(p, ready, (w, h))
    }
    fn fetch(&self, p: &mut Picture, way: usize, (w, h): (i32, i32)) -> Result<(), String> {
        let fits = |s: &ImageSurface| (s.width(), s.height()) == (w, h);
        let mut surface = match p.surface.take().filter(fits) {
            Some(s) => s,
            None => ImageSurface::create(Format::Rgb24, w, h).map_err(|e| e.to_string())?,
        };
        if surface.data().is_err() {
            // (somebody still looks at it)
            surface = ImageSurface::create(Format::Rgb24, w, h).map_err(|e| e.to_string())?
        }
        let mut data = surface.data().map_err(|e| e.to_string())?;
        let gl = &self.gl;
        unsafe {
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(p.ways[way]));
            let at = gl.map_buffer_range(glow::PIXEL_PACK_BUFFER, 0, w * h * 4, glow::MAP_READ_BIT);
            // (four bytes for a dot: a row has no gap at its end in cairo either)
            if !at.is_null() && data.len() == (w * h * 4) as usize {
                std::ptr::copy_nonoverlapping(at, data.as_mut_ptr(), data.len())
            }
            if !at.is_null() {
                gl.unmap_buffer(glow::PIXEL_PACK_BUFFER)
            }
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None)
        }
        drop(data);
        p.surface = Some(surface);
        Ok(())
    }
    pub fn close(&self, p: Picture) {
        self.begin();
        p.turned.free(&self.gl);
        unsafe {
            for way in p.ways {
                self.gl.delete_buffer(way)
            }
            for clock in p.clocks.into_iter().chain(p.running) {
                self.gl.delete_query(clock)
            }
            self.gl.delete_texture(p.paper)
        }
        p.stage.free();
        // (the graphics card lets go of it all only when it is told to finish)
        unsafe { self.gl.finish() }
    }
}
impl Picture {
    pub fn moment(&self) -> Now {
        self.stage.moment()
    }
    pub fn changing(&self) -> bool {
        self.stage.changing()
    }
    pub fn too_slow(&self) -> bool {
        self.stage.too_slow()
    }
}
#[test]
fn heavy_presets_are_drawn_smaller_and_light_ones_stay_sharp() {
    let after = |took: fn(f64) -> f64, pictures: usize, pace: &mut Pace| {
        for _ in 0..pictures {
            pace.note(took(pace.fine))
        }
        pace.fine
    };
    let mut pace = Pace::new();
    assert_eq!(after(|fine| 7. * fine * fine, 500, &mut pace), 1.);
    // One that takes 20 ms becomes smaller within a second, and does not go to and fro.
    assert_eq!(after(|fine| 20. * fine * fine, 40, &mut pace), 0.6);
    assert_eq!(after(|fine| 20. * fine * fine, 2000, &mut pace), 0.6);
    assert_eq!(after(|fine| 200. * fine * fine, 60, &mut pace), 0.5);
    // A light one comes: soon it is sharp again.
    assert_eq!(after(|fine| 4. * fine * fine, 300, &mut pace), 1.);
    // A single long one changes nothing.
    pace.note(90.);
    assert_eq!(after(|_| 6., 60, &mut pace), 1.)
}
