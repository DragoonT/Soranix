//! The way to OpenGL. GTK brings the library libepoxy along, which knows every function of
//! OpenGL; they are taken from there, so nothing new has to be shipped.
use glow::HasContext;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    rc::Rc,
};

pub type Gl = Rc<glow::Context>;

/// The address of something that a loaded library offers under this name.
#[cfg(windows)]
fn offered(name: &CStr) -> *const c_void {
    use windows::{core::PCSTR, Win32::System::LibraryLoader as lib};
    let name = PCSTR(name.as_ptr() as *const u8);
    // (GTK is linked with it, so it is there for as long as Soranix runs)
    unsafe {
        let found = lib::GetModuleHandleW(windows::core::w!("libepoxy-0.dll"))
            .ok()
            .and_then(|epoxy| lib::GetProcAddress(epoxy, name));
        found.map_or(std::ptr::null(), |f| f as *const c_void)
    }
}
#[cfg(not(windows))]
fn offered(name: &CStr) -> *const c_void {
    extern "C" {
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    // "Any library of this program": 0, or -2 on macOS.
    let any = if cfg!(target_os = "macos") { -2isize } else { 0 };
    unsafe { dlsym(any as *mut c_void, name.as_ptr()) }
}
fn function(name: &CStr) -> *const c_void {
    let Ok(name) = CString::new([b"epoxy_", name.to_bytes()].concat()) else {
        return std::ptr::null();
    };
    // Behind each name is not the function itself but a pointer to it.
    let at = offered(&name) as *const *const c_void;
    if at.is_null() { std::ptr::null() } else { unsafe { *at } }
}
/// OpenGL as it is in the context that is current now; an error if it is missing or too old.
pub fn open() -> Result<Gl, String> {
    open_with(function)
}
/// The same, with another way to its functions.
pub fn open_with(function: fn(&CStr) -> *const c_void) -> Result<Gl, String> {
    // (glow would stop the program if it could not ask for the version)
    let ask = function(c"glGetString");
    if ask.is_null() {
        return Err("OpenGL's functions are missing".into());
    }
    let ask: extern "system" fn(u32) -> *const c_char = unsafe { std::mem::transmute(ask) };
    let version = ask(glow::VERSION);
    if version.is_null() {
        return Err("no OpenGL".into());
    }
    let version = unsafe { CStr::from_ptr(version) }.to_string_lossy().into_owned();
    if !recent(&version) {
        return Err(format!("OpenGL {version}"));
    }
    Ok(Rc::new(unsafe { glow::Context::from_loader_function_cstr(function) }))
}
/// Whether it is OpenGL 3.2 or newer. ("OpenGL ES 3.2" speaks another language.)
fn recent(version: &str) -> bool {
    let mut parts = version.split(['.', ' ']).map_while(|n| n.parse::<u32>().ok());
    let (Some(major), Some(minor)) = (parts.next(), parts.next()) else {
        return false;
    };
    (major, minor) >= (3, 2)
}
#[test]
fn old_versions_are_told_from_new_ones() {
    for yes in ["3.2", "3.3.0 NVIDIA 610.1", "4.6.0 - Build 31.0", "3.2 Mesa"] {
        assert!(recent(yes), "{yes}")
    }
    for no in ["1.1.0", "2.1 Mesa 20", "3.1.0", "OpenGL ES 3.2", "", "x"] {
        assert!(!recent(no), "{no}")
    }
}

/// A context without a window on the screen. The window has to be kept as long as it.
pub fn hidden() -> Result<(gtk::gdk::Window, gtk::gdk::GLContext), String> {
    use gtk::gdk;
    let attributes = gdk::WindowAttr {
        window_type: gdk::WindowType::Toplevel,
        width: 16,
        height: 16,
        ..Default::default()
    };
    let w = gdk::Window::new(None, &attributes);
    let context = w.create_gl_context().map_err(|e| e.to_string())?;
    context.set_required_version(3, 2);
    context.realize().map_err(|e| e.to_string())?;
    context.make_current();
    Ok((w, context))
}

/// A shader program. `names` are what each corner brings along, in this order.
pub fn program(gl: &Gl, corner: &str, pixel: &str, names: &[&str]) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        let mut parts = vec![];
        let mut wrong = None;
        for (kind, text) in [(glow::VERTEX_SHADER, corner), (glow::FRAGMENT_SHADER, pixel)] {
            let shader = match gl.create_shader(kind) {
                Ok(shader) => shader,
                Err(e) => {
                    wrong = Some(e);
                    break;
                }
            };
            gl.shader_source(shader, text);
            gl.compile_shader(shader);
            gl.attach_shader(program, shader);
            parts.push(shader);
            if !gl.get_shader_compile_status(shader) {
                wrong = Some(gl.get_shader_info_log(shader));
                break;
            }
        }
        if wrong.is_none() {
            for (i, name) in names.iter().enumerate() {
                gl.bind_attrib_location(program, i as u32, name)
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                wrong = Some(gl.get_program_info_log(program))
            }
        }
        for shader in parts {
            gl.detach_shader(program, shader);
            gl.delete_shader(shader)
        }
        match wrong {
            None => Ok(program),
            Some(e) => {
                gl.delete_program(program);
                Err(e)
            }
        }
    }
}
/// A picture that can be drawn on and then used as a texture.
pub struct Canvas {
    pub texture: glow::Texture,
    pub frame: glow::Framebuffer,
    pub w: i32,
    pub h: i32,
}
impl Canvas {
    pub fn new(gl: &Gl, w: i32, h: i32) -> Result<Self, String> {
        Self::made(gl, w, h, true)
    }
    /// One that is only copied: it needs no smaller copies of itself, and a quarter less room.
    pub fn plain(gl: &Gl, w: i32, h: i32) -> Result<Self, String> {
        Self::made(gl, w, h, false)
    }
    fn made(gl: &Gl, w: i32, h: i32, copies: bool) -> Result<Self, String> {
        unsafe {
            let texture = gl.create_texture()?;
            let frame = gl.create_framebuffer()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            let nothing = glow::PixelUnpackData::Slice(None);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, nothing);
            for (what, how) in [
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, what, how as i32)
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(frame));
            let (to, two) = (glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D);
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, to, two, Some(texture), 0);
            let whole = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            let canvas = Self { texture, frame, w, h };
            if !whole {
                canvas.free(gl);
                return Err("the graphics card has no room for the picture".into());
            }
            gl.clear_color(0., 0., 0., 1.);
            gl.clear(glow::COLOR_BUFFER_BIT);
            if copies {
                gl.generate_mipmap(glow::TEXTURE_2D)
            } else {
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, 0)
            }
            Ok(canvas)
        }
    }
    /// From now on everything is drawn on it.
    pub fn on(&self, gl: &Gl) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.frame));
            gl.viewport(0, 0, self.w, self.h)
        }
    }
    pub fn free(&self, gl: &Gl) {
        unsafe {
            gl.delete_framebuffer(self.frame);
            gl.delete_texture(self.texture)
        }
    }
}
/// The numbers as the graphics card wants them.
pub fn bytes<T: Plain>(v: &[T]) -> &[u8] {
    // These types are nothing but numbers in a row, without gaps.
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}
pub trait Plain {}
impl Plain for u16 {}
impl Plain for f32 {}
impl Plain for [f32; 2] {}
impl Plain for [f32; 4] {}
