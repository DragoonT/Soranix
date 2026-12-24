//! Shows the pictures without a way back from the graphics card: a small window of its own lies
//! over the room for them, and the graphics card draws right into it. The mouse doesn't see it.
//! Only on Windows; where it does not work, the pictures go through cairo as elsewhere.
use std::cell::Cell;
use windows::{
    core::{s, w},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::{
            Gdi::{GetDC, ValidateRect, HDC},
            OpenGL::{self as wgl, HGLRC},
        },
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        UI::WindowsAndMessaging::{self as wm, WNDCLASSW},
    },
};

pub type Place = (i32, i32, i32, i32);
/// GTK sends its windows to the screen whole, from memory, for every change (they are "layered"),
/// and then no pane is seen in them. It asks this again whenever a window gets another look or
/// place, so all that happens to MilkDrop's window happens in here.
pub fn unlayered<T>(job: impl FnOnce() -> T) -> T {
    const HOW: &str = "GDK_WIN32_LAYERED";
    let before = std::env::var_os(HOW);
    std::env::set_var(HOW, "0");
    let done = job();
    match before {
        Some(before) => std::env::set_var(HOW, before),
        None => std::env::remove_var(HOW),
    }
    done
}
/// Makes sure that panes are seen in this window. The answer is its handle.
pub fn ready_for_panes(window: &gtk::gdk::Window) -> Option<isize> {
    let below = handle(window);
    if below.is_invalid() {
        return None;
    }
    let layered = || unsafe { wm::GetWindowLongPtrW(below, wm::GWL_EXSTYLE) as u32 & wm::WS_EX_LAYERED.0 != 0 };
    let open = || unsafe { wm::GetWindowLongPtrW(below, wm::GWL_STYLE) as u32 & wm::WS_CLIPCHILDREN.0 == 0 };
    if layered() {
        // (it has none; saying it again makes GTK look once more)
        unlayered(|| window.set_decorations(gtk::gdk::WMDecoration::empty()));
        window.invalidate_rect(None, true)
    }
    if open() {
        make_room(below)
    }
    (!layered()).then_some(below.0 as isize)
}
fn handle(window: &gtk::gdk::Window) -> HWND {
    extern "C" {
        fn gdk_win32_window_get_handle(window: *mut gtk::gdk::ffi::GdkWindow) -> *mut std::ffi::c_void;
    }
    HWND(unsafe { gdk_win32_window_get_handle(gtk::glib::translate::ToGlibPtr::to_glib_none(window).0) })
}
/// What a window paints itself stays off the panes in it.
fn make_room(below: HWND) {
    unsafe {
        let style = wm::GetWindowLongPtrW(below, wm::GWL_STYLE);
        wm::SetWindowLongPtrW(below, wm::GWL_STYLE, style | wm::WS_CLIPCHILDREN.0 as isize);
        let same = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
        let _ = wm::SetWindowPos(below, None, 0, 0, 0, 0, same | wm::SWP_FRAMECHANGED);
    }
}
/// The window's own clock sets the pace; waiting for the screen would hold up the player.
fn unhurried() {
    unsafe {
        if let Some(f) = wgl::wglGetProcAddress(s!("wglSwapIntervalEXT")) {
            let interval: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            interval(0);
        }
    }
}
const STEP: i32 = 128;
pub struct Straight {
    /// Shows the part of the pane that is needed.
    around: HWND,
    pane: HWND,
    dc: HDC,
    context: HGLRC,
    place: Cell<Option<Place>>,
    size: Cell<(i32, i32)>,
}
unsafe extern "system" fn answers(pane: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    match message {
        // (what is under the pointer is the window below)
        wm::WM_NCHITTEST => LRESULT(wm::HTTRANSPARENT as isize),
        wm::WM_ERASEBKGND => LRESULT(1),
        wm::WM_PAINT => {
            let _ = ValidateRect(Some(pane), None);
            LRESULT(0)
        }
        _ => wm::DefWindowProcW(pane, message, a, b),
    }
}
fn class(program: windows::Win32::Foundation::HINSTANCE) -> windows::core::PCWSTR {
    let class = w!("SoranixMilkDrop");
    let kind = WNDCLASSW {
        style: wm::CS_OWNDC,
        lpfnWndProc: Some(answers),
        hInstance: program,
        lpszClassName: class,
        ..Default::default()
    };
    unsafe { wm::RegisterClassW(&kind) }; // (the second time it is there already)
    class
}
/// A pane in this window, and what is around it. They are hidden until they get a place.
fn panes(below: HWND) -> windows::core::Result<(HWND, HWND)> {
    // (disabled: the mouse is for the window below)
    let look = wm::WS_CHILD | wm::WS_DISABLED | wm::WS_CLIPSIBLINGS | wm::WS_CLIPCHILDREN;
    unsafe {
        let program = GetModuleHandleW(None)?.into();
        let class = class(program);
        let make = |below, look| {
            wm::CreateWindowExW(wm::WS_EX_NOPARENTNOTIFY, class, None, look, 0, 0, 1, 1, Some(below), None, Some(program), None)
        };
        let around = make(below, look)?;
        Ok((around, make(around, look | wm::WS_VISIBLE)?))
    }
}
/// The address of one of OpenGL's functions, from the driver or from Windows.
fn function(name: &std::ffi::CStr) -> *const std::ffi::c_void {
    let name = windows::core::PCSTR(name.as_ptr().cast());
    unsafe {
        let driver = wgl::wglGetProcAddress(name).map_or(0, |f| f as usize);
        // (some answer with a small number for "no")
        if !matches!(driver, 0..=3 | usize::MAX) {
            return driver as *const _;
        }
        let old = GetModuleHandleW(w!("opengl32.dll")).ok().and_then(|l| GetProcAddress(l, name));
        old.map_or(std::ptr::null(), |f| f as *const _)
    }
}
impl Straight {
    /// A pane and a context without GTK, over a window that may belong to another program. The
    /// pane gets a thread that does nothing else: a window that does not answer would hold up
    /// the one below it, and with it the player.
    pub fn over(below: HWND) -> Result<(Self, super::gl::Gl), String> {
        let (to, made) = std::sync::mpsc::channel();
        let place = below.0 as usize;
        std::thread::spawn(move || unsafe {
            let made = panes(HWND(place as *mut _));
            let there = made.is_ok();
            let _ = to.send(made.map(|p| (p.0 .0 as usize, p.1 .0 as usize)).map_err(|e| e.to_string()));
            let mut m = wm::MSG::default();
            while there && wm::GetMessageW(&mut m, None, 0, 0).as_bool() {
                wm::DispatchMessageW(&m);
            }
        });
        let (around, pane) = made.recv().map_err(|e| e.to_string())??;
        let (around, pane) = (HWND(around as *mut _), HWND(pane as *mut _));
        let e = |e: windows::core::Error| e.to_string();
        unsafe {
            let dc = GetDC(Some(pane));
            // (no room for depth: nothing here is behind anything)
            let about = wgl::PIXELFORMATDESCRIPTOR {
                nSize: std::mem::size_of::<wgl::PIXELFORMATDESCRIPTOR>() as u16,
                nVersion: 1,
                dwFlags: wgl::PFD_DRAW_TO_WINDOW | wgl::PFD_SUPPORT_OPENGL | wgl::PFD_DOUBLEBUFFER,
                iPixelType: wgl::PFD_TYPE_RGBA,
                cColorBits: 24,
                cAlphaBits: 8,
                ..Default::default()
            };
            wgl::SetPixelFormat(dc, wgl::ChoosePixelFormat(dc, &about), &about).map_err(e)?;
            // The way to a newer context leads over an old one.
            let old = wgl::wglCreateContext(dc).map_err(e)?;
            wgl::wglMakeCurrent(dc, old).map_err(e)?;
            let new = wgl::wglGetProcAddress(s!("wglCreateContextAttribsARB")).ok_or("no OpenGL 3")?;
            type Make = unsafe extern "system" fn(HDC, HGLRC, *const i32) -> HGLRC;
            let make: Make = std::mem::transmute(new);
            // Version 3.2, the core profile.
            let context = make(dc, HGLRC::default(), [0x2091, 3, 0x2092, 2, 0x9126, 1, 0].as_ptr());
            if context.is_invalid() {
                return Err("no OpenGL 3.2".into());
            }
            wgl::wglMakeCurrent(dc, context).map_err(e)?;
            let _ = wgl::wglDeleteContext(old);
            let gl = super::gl::open_with(function)?;
            unhurried();
            Ok((Self { around, pane, dc, context, place: Cell::new(None), size: Cell::new((1, 1)) }, gl))
        }
    }
    /// For the context that is current now, in this window.
    pub fn new(over: &gtk::gdk::Window) -> Result<Self, String> {
        let e = |e: windows::core::Error| e.to_string();
        unsafe {
            let below = handle(over);
            let (from, context) = (wgl::wglGetCurrentDC(), wgl::wglGetCurrentContext());
            if below.is_invalid() || from.is_invalid() || context.is_invalid() {
                return Err("no window".into());
            }
            make_room(below);
            // (a layered window would show nothing of it)
            if wm::GetWindowLongPtrW(below, wm::GWL_EXSTYLE) as u32 & wm::WS_EX_LAYERED.0 != 0 {
                return Err("a layered window".into());
            }
            let (around, pane) = panes(below).map_err(e)?;
            // (a context may draw into every window with the same kind of dots)
            let dc = GetDC(Some(pane));
            let dots = wgl::GetPixelFormat(from);
            let mut about = wgl::PIXELFORMATDESCRIPTOR::default();
            let size = std::mem::size_of_val(&about);
            wgl::DescribePixelFormat(from, dots, size as u32, Some(&mut about));
            let new = Self { around, pane, dc, context, place: Cell::new(None), size: Cell::new((1, 1)) };
            let two = about.dwFlags.contains(wgl::PFD_DOUBLEBUFFER);
            let done = if two { wgl::SetPixelFormat(dc, dots, &about) } else { Err(windows::core::Error::empty()) };
            if let Err(why) = done.and_then(|_| wgl::wglMakeCurrent(dc, context)) {
                let _ = wgl::wglMakeCurrent(from, context);
                let _ = wm::DestroyWindow(around);
                return Err(why.to_string());
            }
            unhurried();
            Ok(new)
        }
    }
    /// Everything about OpenGL happens after this.
    pub fn begin(&self) {
        unsafe {
            if wgl::wglGetCurrentDC() != self.dc || wgl::wglGetCurrentContext() != self.context {
                let _ = wgl::wglMakeCurrent(self.dc, self.context);
            }
        }
    }
    /// Where it lies in the window, in dots. The answer is how many rows are below the picture.
    pub fn put(&self, place: Place) -> i32 {
        let (x, y, w, h) = place;
        // For every size of a pane the driver makes new buffers, and some keep the old ones: a
        // window that was dragged larger took 170 MB. So the pane grows in large steps, and a
        // plain window around it shows only what is needed. It is always larger than the
        // picture: when a pane covers the screen to the dot, some drivers take the whole screen
        // for themselves, and it stands still for a second or two, then and on the way back.
        let (wide, high) = (w / STEP * STEP + STEP, h / STEP * STEP + STEP);
        let wide = if w % STEP == 0 { w } else { wide };
        if self.place.get() != Some(place) {
            let how = wm::SWP_NOACTIVATE | wm::SWP_SHOWWINDOW;
            unsafe {
                if self.size.replace((wide, high)) != (wide, high) {
                    let _ = wm::SetWindowPos(self.pane, None, 0, 0, wide, high, how | wm::SWP_NOZORDER);
                }
                let _ = wm::SetWindowPos(self.around, Some(wm::HWND_TOP), x, y, w, h, how);
            }
            self.place.set(Some(place))
        }
        high - h
    }
    pub fn away(&self) {
        if self.place.take().is_some() {
            let _ = unsafe { wm::ShowWindow(self.around, wm::SW_HIDE) };
        }
    }
    /// Whether the mouse goes through it to the window below.
    #[cfg(test)]
    pub fn mouse_goes_through(&self) -> bool {
        use windows::Win32::Foundation::{POINT, RECT};
        let mut r = RECT::default();
        unsafe {
            wm::GetWindowRect(self.around, &mut r).unwrap();
            let middle = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
            Ok(wm::WindowFromPoint(middle)) == wm::GetParent(self.around)
        }
    }
    /// What was drawn is to be seen.
    pub fn swap(&self) -> bool {
        unsafe { wgl::SwapBuffers(self.dc).is_ok() }
    }
}
