//! What Soranix asks Windows itself for: the media keys and the song in Windows' volume flyout,
//! the buttons and the progress on the taskbar, one running copy, starting with Windows,
//! `spotify:` links, and whether someone is talking in a voice chat app.
use super::{integration::Orders, *};
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use windows::{
    core::{Interface, HSTRING, PWSTR},
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsTimelineProperties,
    },
    Storage::Streams::{IRandomAccessStream, RandomAccessStreamReference},
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{
            CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER,
            DIB_RGB_COLORS,
        },
        Media::Audio::{
            eCommunications, eMultimedia, eRender, Endpoints::IAudioMeterInformation,
            IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
        },
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
                COINIT_MULTITHREADED,
            },
            DataExchange::GetClipboardSequenceNumber,
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
                PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
            },
            Registry::{
                RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
                HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
            },
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            },
            WinRT::{
                CreateRandomAccessStreamOverStream, ISystemMediaTransportControlsInterop,
                BSOS_DEFAULT,
            },
        },
        UI::{
            Shell::{
                DefSubclassProc, ITaskbarList3, SHCreateMemStream, SetWindowSubclass, TaskbarList,
                TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, THBF_ENABLED, THBN_CLICKED, THB_FLAGS,
                THB_ICON, THB_TOOLTIP, THUMBBUTTON,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, CreateIconIndirect, GetSystemMetrics,
                RegisterWindowMessageW, HICON, ICONINFO, SM_CXSMICON, WM_COMMAND,
            },
        },
    },
};

extern "C" {
    fn gdk_win32_window_get_handle(window: *mut gtk::gdk::ffi::GdkWindow) -> *mut std::ffi::c_void;
}
fn wide(s: &str) -> HSTRING {
    HSTRING::from(s)
}

// ---- the taskbar button and the media keys ------------------------------------------------

/// The buttons under the taskbar preview, left to right.
const BUTTONS: [(&str, &str); 5] = [
    ("prev", "Previous"),
    ("play", "Play"),
    ("pause", "Pause"),
    ("stop", "Stop"),
    ("next", "Next"),
];
const FIRST_BUTTON: u32 = 0x5300;

struct Hook {
    orders: Orders,
    taskbar: Option<ITaskbarList3>,
    icons: Vec<HICON>,
    tips: Vec<String>,
    created: u32,
}
impl Hook {
    /// Windows takes the buttons only once the taskbar button exists, and again each time it
    /// makes a new one (after the tray, or when Explorer restarts).
    fn add_buttons(&self, hwnd: HWND) {
        let Some(taskbar) = &self.taskbar else { return };
        let buttons: Vec<_> = (0..BUTTONS.len())
            .map(|i| {
                let mut b = THUMBBUTTON {
                    dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                    iId: FIRST_BUTTON + i as u32,
                    hIcon: self.icons[i],
                    dwFlags: THBF_ENABLED,
                    ..Default::default()
                };
                for (to, from) in b.szTip[..259].iter_mut().zip(self.tips[i].encode_utf16()) {
                    *to = from;
                }
                b
            })
            .collect();
        // SAFETY: a live window of this thread, and icons that are kept for good.
        let _ = unsafe { taskbar.ThumbBarAddButtons(hwnd, &buttons) };
    }
}
unsafe extern "system" fn on_message(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    hook: usize,
) -> LRESULT {
    // SAFETY: `hook` is the Hook that `Shell::new` leaked for this window.
    let hook = unsafe { &*(hook as *const Hook) };
    if msg == hook.created {
        hook.add_buttons(hwnd);
    } else if msg == WM_COMMAND && (w.0 >> 16) as u32 == THBN_CLICKED {
        let i = (w.0 as u32 & 0xffff).wrapping_sub(FIRST_BUTTON) as usize;
        if let Some((command, _)) = BUTTONS.get(i) {
            let _ = hook.orders.try_send((None, (*command).into(), None));
            return LRESULT(0);
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

/// A white button picture: rectangles and triangles in 32 × 32 points, with smooth edges.
fn button_icon(which: usize) -> Option<HICON> {
    let side = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64);
    let mut image =
        gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, side, side).ok()?;
    {
        let c = gtk::cairo::Context::new(&image).ok()?;
        c.scale(f64::from(side) / 32., f64::from(side) / 32.);
        c.set_source_rgb(1., 1., 1.);
        let rect = |x1: f64, y1: f64, x2: f64, y2: f64| c.rectangle(x1, y1, x2 - x1, y2 - y1);
        // From a side at `x1` to a point at `x2`.
        let arrow = |x1: f64, y1: f64, x2: f64, y2: f64| {
            c.move_to(x1, y1);
            c.line_to(x2, (y1 + y2) / 2.);
            c.line_to(x1, y2);
            c.close_path();
        };
        match which {
            0 => {
                rect(6., 7., 9., 25.);
                arrow(26., 7., 9., 25.);
            }
            1 => arrow(8., 6., 26., 26.),
            2 => {
                rect(8., 7., 13., 25.);
                rect(19., 7., 24., 25.);
            }
            3 => rect(8., 8., 24., 24.),
            _ => {
                arrow(6., 7., 23., 25.);
                rect(23., 7., 26., 25.);
            }
        }
        c.fill().ok()?;
    }
    let stride = image.stride() as usize;
    let pixels = image.data().ok()?;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            biHeight: -side,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: the bitmap has side × side four-byte pixels, the same as the picture's rows.
    unsafe {
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let row = side as usize * 4;
        for y in 0..side as usize {
            std::ptr::copy_nonoverlapping(
                pixels[y * stride..].as_ptr(),
                bits.cast::<u8>().add(y * row),
                row,
            );
        }
        let mask = CreateBitmap(side, side, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            hbmMask: mask,
            hbmColor: color,
            ..Default::default()
        });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon.ok()
    }
}

/// The player as Windows shows it.
pub(super) struct Shell {
    hwnd: HWND,
    hook: &'static Hook,
    media: Option<SystemMediaTransportControls>,
    /// The state and the position that Windows was told last, and when.
    told: Cell<Option<(State, u64, std::time::Instant)>>,
    progress: Cell<Option<(u64, bool)>>,
}
impl Shell {
    pub fn new(window: &gtk::Window, orders: Orders, tips: Vec<String>) -> Option<Self> {
        window.realize();
        let gdk = window.window()?;
        // SAFETY: a realized GTK window on Windows has a window handle, and it keeps it.
        let hwnd = HWND(unsafe {
            gdk_win32_window_get_handle(glib::translate::ToGlibPtr::to_glib_none(&gdk).0)
        });
        if hwnd.0.is_null() {
            return None;
        }
        // SAFETY: GTK started COM on this thread. The hook is leaked: it lives as long as the
        // window, and there is one of it.
        let hook: &'static Hook = Box::leak(Box::new(Hook {
            taskbar: unsafe {
                CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                    .and_then(|t| t.HrInit().map(|()| t))
                    .ok()
            }
            .filter(|_| tips.len() == BUTTONS.len()),
            icons: (0..BUTTONS.len())
                .map(|i| button_icon(i).unwrap_or_default())
                .collect(),
            tips,
            created: unsafe { RegisterWindowMessageW(&wide("TaskbarButtonCreated")) },
            orders: orders.clone(),
        }));
        unsafe {
            let _ = SetWindowSubclass(hwnd, Some(on_message), 1, std::ptr::from_ref(hook) as usize);
        }
        // The button may be there already.
        hook.add_buttons(hwnd);
        let media = media_controls(hwnd, orders)
            .inspect_err(|e| eprintln!("Media keys: {e}"))
            .ok();
        Some(Self {
            hwnd,
            hook,
            media,
            told: Cell::new(None),
            progress: Cell::new(None),
        })
    }
    /// The song's name and artist in Windows' volume flyout and on the lock screen.
    pub fn song(&self, t: Option<&Track>) {
        self.told.set(None);
        let Some(media) = &self.media else { return };
        let _ = (|| {
            // Without a song there is nothing to show: no empty player in the flyout.
            media.SetIsEnabled(t.is_some())?;
            let show = media.DisplayUpdater()?;
            show.ClearAll()?;
            if let Some(t) = t {
                show.SetType(MediaPlaybackType::Music)?;
                let music = show.MusicProperties()?;
                music.SetTitle(&wide(&t.title))?;
                music.SetArtist(&wide(&t.artist))?;
                music.SetAlbumTitle(&wide(&t.album))?;
            }
            show.Update()
        })();
    }
    pub fn cover(&self, picture: &[u8]) {
        let Some(media) = &self.media else { return };
        let _ = (|| {
            // SAFETY: Windows copies the bytes into a stream of its own.
            let stream: IRandomAccessStream = unsafe {
                let memory = SHCreateMemStream(Some(picture))
                    .ok_or_else(windows::core::Error::from_win32)?;
                CreateRandomAccessStreamOverStream(&memory, BSOS_DEFAULT)?
            };
            let show = media.DisplayUpdater()?;
            show.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
            show.Update()
        })();
    }
    /// What plays and how far it is, in milliseconds. Windows moves its own time bar on, so it
    /// is told only when something changed, and every ten seconds.
    pub fn state(&self, state: State, at: u64, len: u64) {
        let now = std::time::Instant::now();
        if let Some((old, pos, when)) = self.told.get() {
            let passed = if old == State::Playing {
                when.elapsed().as_millis() as u64
            } else {
                0
            };
            if old == state && passed < 10_000 && (pos + passed).abs_diff(at) < 1500 {
                return;
            }
        }
        self.told.set(Some((state, at, now)));
        let Some(media) = &self.media else { return };
        let _ = (|| {
            media.SetPlaybackStatus(match state {
                State::Playing => MediaPlaybackStatus::Playing,
                State::Paused => MediaPlaybackStatus::Paused,
                _ => MediaPlaybackStatus::Stopped,
            })?;
            let line = SystemMediaTransportControlsTimelineProperties::new()?;
            let span = |ms: u64| TimeSpan {
                Duration: ms.min(i64::MAX as u64 / 10_000) as i64 * 10_000,
            };
            line.SetStartTime(span(0))?;
            line.SetMinSeekTime(span(0))?;
            line.SetEndTime(span(len))?;
            line.SetMaxSeekTime(span(len))?;
            line.SetPosition(span(at.min(len)))?;
            media.UpdateTimelineProperties(&line)
        })();
    }
    /// How far the song is, drawn across the taskbar button (yellow while paused).
    pub fn taskbar(&self, part: Option<(f64, bool)>) {
        // In steps of half a percent: finer ones don't show.
        let part = part.map(|(f, paused)| ((f.clamp(0., 1.) * 200.) as u64, paused));
        if self.progress.replace(part) == part {
            return;
        }
        let Some(taskbar) = &self.hook.taskbar else {
            return;
        };
        // SAFETY: a live window of this thread.
        unsafe {
            let _ = match part {
                None => taskbar.SetProgressState(self.hwnd, TBPF_NOPROGRESS),
                Some((at, paused)) => taskbar
                    .SetProgressValue(self.hwnd, at.max(1), 200)
                    .and_then(|()| {
                        taskbar.SetProgressState(
                            self.hwnd,
                            if paused { TBPF_PAUSED } else { TBPF_NORMAL },
                        )
                    }),
            };
        }
    }
}
fn media_controls(
    hwnd: HWND,
    orders: Orders,
) -> windows::core::Result<SystemMediaTransportControls> {
    let make = windows::core::factory::<
        SystemMediaTransportControls,
        ISystemMediaTransportControlsInterop,
    >()?;
    // SAFETY: a live top-level window of this process.
    let media: SystemMediaTransportControls = unsafe { make.GetForWindow(hwnd)? };
    media.SetIsEnabled(false)?;
    media.SetIsPlayEnabled(true)?;
    media.SetIsPauseEnabled(true)?;
    media.SetIsStopEnabled(true)?;
    media.SetIsNextEnabled(true)?;
    media.SetIsPreviousEnabled(true)?;
    // These arrive on a thread of Windows'.
    let to = orders.clone();
    media.ButtonPressed(&TypedEventHandler::new(
        move |_,
              e: windows::core::Ref<
            '_,
            windows::Media::SystemMediaTransportControlsButtonPressedEventArgs,
        >| {
            let command = match e.ok()?.Button()? {
                Button::Play => "play",
                Button::Pause => "pause",
                Button::Stop => "stop",
                Button::Next => "next",
                Button::Previous => "prev",
                _ => return Ok(()),
            };
            let _ = to.try_send((None, command.into(), None));
            Ok(())
        },
    ))?;
    media.PlaybackPositionChangeRequested(&TypedEventHandler::new(
        move |_,
              e: windows::core::Ref<
            '_,
            windows::Media::PlaybackPositionChangeRequestedEventArgs,
        >| {
            let ms = e.ok()?.RequestedPlaybackPosition()?.Duration / 10_000;
            let _ = orders.try_send((None, "seek".into(), Some(json!(ms.max(0)))));
            Ok(())
        },
    ))?;
    Ok(media)
}

// ---- one running copy ---------------------------------------------------------------------

/// Where the first copy listens for what later ones were started with.
pub(super) struct Inbox(HANDLE);
// SAFETY: a handle is a number; one thread uses it at a time.
unsafe impl Send for Inbox {}

const MOST: u64 = 1 << 20;

/// The first copy gets the inbox. A later one hands `args` over to it and gets nothing: it
/// has nothing left to do. `name` tells apart copies that keep their data in other places.
pub(super) fn first_copy(name: &str, args: &[String]) -> Option<Inbox> {
    let path = format!(r"\\.\pipe\soranix-{name}");
    // (the first copy may be closing just now: then its place is free a moment later)
    for _ in 0..30 {
        // SAFETY: plain values, and a name that lives through the call.
        let pipe = unsafe {
            CreateNamedPipeW(
                &wide(&path),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                65536,
                0,
                None,
            )
        };
        if !pipe.is_invalid() {
            return Some(Inbox(pipe));
        }
        // SAFETY: lets the first copy come to the front, which Windows allows only to the
        // program the user just started.
        unsafe {
            let _ = AllowSetForegroundWindow(u32::MAX);
        }
        if let Ok(mut to) = std::fs::OpenOptions::new().write(true).open(&path) {
            use std::io::Write;
            if serde_json::to_vec(args)
                .map_err(std::io::Error::other)
                .and_then(|v| to.write_all(&v))
                .is_ok()
            {
                return None;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Something else holds the name. Better a second copy than none.
    Some(Inbox(HANDLE::default()))
}
impl Inbox {
    pub fn listen(self, orders: Orders) {
        if self.0.is_invalid() || self.0 .0.is_null() {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("other-copies".into())
            .spawn(move || {
                let inbox = self;
                // SAFETY: the pipe is this thread's own from here on.
                let mut from = unsafe { std::fs::File::from_raw_handle(inbox.0 .0) };
                loop {
                    use std::io::Read;
                    // (an error here: the other copy was there already)
                    let _ = unsafe { ConnectNamedPipe(inbox.0, None) };
                    let mut text = vec![];
                    let _ = (&mut from).take(MOST).read_to_end(&mut text);
                    if let Ok(args) = serde_json::from_slice::<Vec<String>>(&text) {
                        if orders
                            .blocking_send((None, "open".into(), Some(json!(args))))
                            .is_err()
                        {
                            return;
                        }
                    } else {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    let _ = unsafe { DisconnectNamedPipe(inbox.0) };
                }
            });
    }
}
/// Started by "Restart Soranix": wait until the old copy has gone.
pub(super) fn wait_for(pid: u32) {
    // SAFETY: a handle of our own, closed right after.
    unsafe {
        if let Ok(old) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(old, 10_000);
            let _ = CloseHandle(old);
        }
    }
}

// ---- the registry: starting with Windows, spotify: links ----------------------------------

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "Soranix Native";
const SPOTIFY: &str = r"Software\Classes\spotify";
const SPOTIFY_OPEN: &str = r"Software\Classes\spotify\shell\open\command";

fn reg_get(key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(name));
    let mut size = 0u32;
    // SAFETY: asks for the size first, then fills a buffer of that size.
    unsafe {
        let read = |to: Option<*mut std::ffi::c_void>, size: &mut u32| {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &key,
                &name,
                RRF_RT_REG_SZ,
                None,
                to,
                Some(size),
            )
            .ok()
            .ok()
        };
        read(None, &mut size)?;
        let mut text = vec![0u16; size as usize / 2 + 1];
        size = text.len() as u32 * 2;
        read(Some(text.as_mut_ptr().cast()), &mut size)?;
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        Some(String::from_utf16_lossy(&text[..end]))
    }
}
fn reg_set(key: &str, name: &str, value: &str) -> windows::core::Result<()> {
    let text: Vec<u16> = value.encode_utf16().chain([0]).collect();
    // SAFETY: the text and its size in bytes, with the closing zero.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &wide(key),
            &wide(name),
            REG_SZ.0,
            Some(text.as_ptr().cast()),
            text.len() as u32 * 2,
        )
        .ok()
    }
}
fn my_exe() -> Option<String> {
    std::env::current_exe().ok()?.to_str().map(String::from)
}
pub(super) fn starts_with_windows() -> bool {
    my_exe().is_some_and(|exe| {
        reg_get(RUN, RUN_NAME).is_some_and(|v| v.eq_ignore_ascii_case(&run_line(&exe)))
    })
}
fn run_line(exe: &str) -> String {
    format!("\"{exe}\" --tray")
}
pub(super) fn start_with_windows(on: bool) -> Result<(), String> {
    let done = if on {
        reg_set(
            RUN,
            RUN_NAME,
            &run_line(&my_exe().ok_or("Unknown program path")?),
        )
    } else {
        // SAFETY: removes the one value this app wrote.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &wide(RUN), &wide(RUN_NAME)) }.ok()
    };
    done.map_err(|e| e.message())
}
/// `spotify:` links open Soranix instead of the Spotify app. What was there before is kept in
/// `spotify-links.json` and put back when this is turned off.
pub(super) fn spotify_links(on: bool) -> Result<bool, String> {
    let saved = root().join("spotify-links.json");
    let mine = format!("\"{}\" \"%1\"", my_exe().ok_or("Unknown program path")?);
    let now = reg_get(SPOTIFY_OPEN, "").unwrap_or_default();
    let done = |r: windows::core::Result<()>| r.map_err(|e| e.message());
    if on {
        if now != mine {
            if !now.is_empty() {
                soranix_core::storage::write_private_file(
                    &saved,
                    json!({ "prev": now }).to_string().as_bytes(),
                )
                .map_err(|e| e.to_string())?;
            }
            done(reg_set(SPOTIFY, "URL Protocol", ""))?;
            done(reg_set(SPOTIFY_OPEN, "", &mine))?;
        }
        return Ok(reg_get(SPOTIFY_OPEN, "").as_deref() == Some(&mine));
    }
    if now == mine {
        let before = std::fs::read(&saved)
            .ok()
            .and_then(|s| serde_json::from_slice::<Value>(&s).ok())
            .and_then(|v| v["prev"].as_str().map(String::from))
            .filter(|s| !s.is_empty());
        match before {
            Some(before) => done(reg_set(SPOTIFY_OPEN, "", &before))?,
            // SAFETY: the key holds nothing but what this app wrote.
            None => done(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &wide(SPOTIFY)) }.ok())?,
        }
    }
    Ok(false)
}

/// Changes each time something is copied. Asking for it doesn't open the clipboard, so an app
/// that holds it can't make Soranix wait.
pub(super) fn copies() -> u32 {
    // SAFETY: no arguments, no state.
    unsafe { GetClipboardSequenceNumber() }
}

// ---- voice chat ---------------------------------------------------------------------------

/// Voice chat apps whose sound means "someone is talking".
const VOICE: [&str; 15] = [
    "discord",
    "discordptb",
    "discordcanary",
    "vesktop",
    "ts3client_win64",
    "ts3client_win32",
    "teamspeak",
    "mumble",
    "ms-teams",
    "teams",
    "zoom",
    "guilded",
    "element",
    "slack",
    "skype",
];
fn is_voice(exe: &str) -> bool {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    VOICE.contains(&name.strip_suffix(".exe").unwrap_or(&name))
}
/// Every 50 ms: down quickly, back up gently.
fn next_gain(gain: f64, target: f64) -> f64 {
    if gain > target {
        (gain - 0.12).max(target)
    } else {
        (gain + 0.03).min(target)
    }
}
fn program_of(pid: u32) -> Option<String> {
    // SAFETY: a handle of our own, and a buffer whose length Windows is told.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut name = [0u16; 1024];
        let mut len = name.len() as u32;
        let got = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(name.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        got.ok()?;
        Some(String::from_utf16_lossy(&name[..len as usize]))
    }
}
/// Is a voice chat app making sound right now? Only the loudness Windows shows in its volume
/// mixer is read: no sound, and never the microphone.
fn someone_talks(
    devices: &IMMDeviceEnumerator,
    names: &mut std::collections::HashMap<u32, bool>,
) -> windows::core::Result<bool> {
    // SAFETY: COM calls on interfaces this thread holds.
    unsafe {
        let mut seen = String::new();
        for role in [eMultimedia, eCommunications] {
            let Ok(device) = devices.GetDefaultAudioEndpoint(eRender, role) else {
                continue;
            };
            let id = device.GetId()?;
            let text = id.to_string().unwrap_or_default();
            windows::Win32::System::Com::CoTaskMemFree(Some(id.0.cast()));
            if text == seen {
                continue;
            }
            seen = text;
            let all = device
                .Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?
                .GetSessionEnumerator()?;
            for i in 0..all.GetCount()? {
                let Ok(one) = all.GetSession(i) else { continue };
                let pid = one.cast::<IAudioSessionControl2>()?.GetProcessId()?;
                if names.len() > 500 {
                    names.clear();
                }
                let voice = *names
                    .entry(pid)
                    .or_insert_with(|| program_of(pid).is_some_and(|exe| is_voice(&exe)));
                if voice && one.cast::<IAudioMeterInformation>()?.GetPeakValue()? > 0.02 {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// Settings > Lower music during voice calls. The thread runs only while it's on.
#[derive(Default)]
pub(super) struct Duck {
    level: Arc<AtomicU8>,
    running: Arc<AtomicBool>,
}
impl Duck {
    /// How much quieter, in percent (0: off).
    pub fn set(&self, percent: u8, orders: &Orders) {
        self.level.store(percent.min(100), Ordering::Relaxed);
        if percent == 0 || self.running.swap(true, Ordering::AcqRel) {
            return;
        }
        let (level, running, orders) = (self.level.clone(), self.running.clone(), orders.clone());
        let _ = std::thread::Builder::new()
            .name("voice-chat".into())
            .spawn(move || {
                watch_voices(&level, &orders);
                running.store(false, Ordering::Release);
            });
    }
}
fn watch_voices(level: &AtomicU8, orders: &Orders) {
    // SAFETY: this thread's own COM apartment, for as long as the thread lives.
    let devices: IMMDeviceEnumerator = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            Ok(d) => d,
            Err(e) => return eprintln!("Voice chat: {e}"),
        }
    };
    let mut names = std::collections::HashMap::new();
    let mut gain = 1.;
    let mut heard: Option<std::time::Instant> = None;
    for turn in 0u32.. {
        let level = level.load(Ordering::Relaxed);
        if turn % 1200 == 0 {
            names.clear(); // (Windows uses process numbers again)
        }
        if level > 0 && turn % 2 == 0 && someone_talks(&devices, &mut names).unwrap_or(false) {
            heard = Some(std::time::Instant::now());
        }
        // Kept down for a moment after the last word, so the music doesn't pump up and down.
        let talking = heard.is_some_and(|t| t.elapsed() < Duration::from_millis(800));
        let next = next_gain(
            gain,
            if level > 0 && talking {
                1. - f64::from(level) / 100.
            } else {
                1.
            },
        );
        if next != gain {
            gain = next;
            if orders
                .blocking_send((None, "duck".into(), Some(json!(gain))))
                .is_err()
            {
                return;
            }
        }
        if level == 0 && gain >= 1. {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn voice_apps_are_known_by_their_program_name() {
    assert!(is_voice(
        r"C:\Users\me\AppData\Local\Discord\app-1.0.9\Discord.exe"
    ));
    assert!(is_voice("ts3client_win64.exe"));
    assert!(!is_voice(r"C:\Discord\updater.exe"));
    assert!(!is_voice(""));
}
#[test]
fn music_goes_down_quickly_and_up_gently() {
    let mut gain = 1.;
    let mut down = 0;
    while gain > 0.2 {
        gain = next_gain(gain, 0.2);
        down += 1;
    }
    let mut up = 0;
    while gain < 1. {
        gain = next_gain(gain, 1.);
        up += 1;
    }
    assert_eq!((down, up), (7, 27));
}
#[test]
fn a_second_copy_hands_over_its_arguments() {
    let name = format!("test-{}", std::process::id());
    let inbox = first_copy(&name, &[]).expect("the first copy");
    let (tx, mut rx) = tokio::sync::mpsc::channel(4);
    inbox.listen(tx);
    for args in [vec!["a.mp3".to_string(), "ü ñ.flac".into()], vec![]] {
        assert!(first_copy(&name, &args).is_none());
        let (who, command, value) = rx.blocking_recv().unwrap();
        assert_eq!((who, command.as_str()), (None, "open"));
        assert_eq!(value, Some(json!(args)));
    }
}
#[test]
fn registry_values_are_written_and_removed() {
    let key = format!(r"Software\Soranix-test-{}", std::process::id());
    assert_eq!(reg_get(&key, "a"), None);
    reg_set(&key, "a", "\"C:\\ü\\x.exe\" --tray").unwrap();
    assert_eq!(
        reg_get(&key, "a").as_deref(),
        Some("\"C:\\ü\\x.exe\" --tray")
    );
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &wide(&key)) }
        .ok()
        .unwrap();
    assert_eq!(reg_get(&key, "a"), None);
}
#[test]
fn buttons_have_pictures() {
    for i in 0..BUTTONS.len() {
        assert!(button_icon(i).is_some_and(|h| !h.is_invalid()));
    }
}
