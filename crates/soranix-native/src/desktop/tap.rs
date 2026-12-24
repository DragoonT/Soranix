//! Hears what one other program plays, and only that program, through Windows itself (process
//! loopback, Windows 10 2004 and later). Together with that program's own volume in Windows'
//! mixer its sound can take a way through the equalizer without a virtual sound card: it is
//! turned down until nobody can hear it, copied as 32-bit floats, and brought back up.
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};
use windows::{
    core::{implement, IUnknown, Interface, Ref, HRESULT},
    Win32::{
        Foundation::{CloseHandle, E_FAIL, HANDLE},
        Media::Audio::*,
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, StructuredStorage::PROPVARIANT, BLOB,
                CLSCTX_ALL, COINIT_MULTITHREADED,
            },
            Threading::{CreateEventW, WaitForSingleObject},
            Variant::VT_BLOB,
        },
    },
};

pub const RATE: u32 = 48_000;
const FORMAT: WAVEFORMATEX = WAVEFORMATEX {
    wFormatTag: 3, // IEEE float
    nChannels: 2,
    nSamplesPerSec: RATE,
    nAvgBytesPerSec: RATE * 8,
    nBlockAlign: 8,
    wBitsPerSample: 32,
    cbSize: 0,
};

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(mpsc::Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(
        &self,
        _: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Listening goes on until this is dropped.
pub struct Tap(Arc<AtomicBool>);
impl Drop for Tap {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

struct Open {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    ready: HANDLE,
}
impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: the client and the event are ours, and nothing uses them after this.
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.ready);
        }
    }
}
fn open(pid: u32) -> windows::core::Result<Open> {
    // SAFETY: every pointer handed over lives until the call that reads it has returned.
    unsafe {
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        // Never dropped: that would free the blob, which is `params` here on the stack.
        let mut variant = std::mem::ManuallyDrop::new(PROPVARIANT::default());
        let inner = &mut *variant.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB {
            cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: std::ptr::from_mut(&mut params).cast(),
        };
        let (tx, rx) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Done(tx).into();
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*variant),
            &handler,
        )?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| windows::core::Error::from(E_FAIL))?;
        let (mut result, mut found) = (HRESULT(0), None::<IUnknown>);
        operation.GetActivateResult(&mut result, &mut found)?;
        result.ok()?;
        let client: IAudioClient = found
            .ok_or_else(|| windows::core::Error::from(E_FAIL))?
            .cast()?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            200_000, // 20 ms
            0,
            &FORMAT,
            None,
        )?;
        let capture = client.GetService()?;
        let ready = CreateEventW(None, false, false, None)?;
        let open = Open {
            client,
            capture,
            ready,
        };
        open.client.SetEventHandle(ready)?;
        open.client.Start()?;
        Ok(open)
    }
}

/// Calls `heard` with stereo samples at `RATE`, about every 10 ms, on a thread of its own.
pub fn listen(pid: u32, mut heard: impl FnMut(&[f32]) + Send + 'static) -> Result<Tap, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let over = stop.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("spotify-sound".into())
        .spawn(move || {
            // SAFETY: this thread's own COM, and buffers that are used only until released.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                quickly();
                let open = match open(pid) {
                    Ok(o) => {
                        let _ = tx.send(Ok(()));
                        o
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e.code()));
                        return;
                    }
                };
                let mut silence = vec![];
                while !over.load(Ordering::Relaxed) {
                    WaitForSingleObject(open.ready, 100);
                    while open.capture.GetNextPacketSize().is_ok_and(|n| n > 0) {
                        let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                        let got =
                            open.capture
                                .GetBuffer(&mut data, &mut frames, &mut flags, None, None);
                        if got.is_err() {
                            break;
                        }
                        let n = frames as usize * 2;
                        if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                            silence.resize(n, 0.);
                            heard(&silence[..n]);
                        } else {
                            heard(std::slice::from_raw_parts(data as *const f32, n));
                        }
                        let _ = open.capture.ReleaseBuffer(frames);
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;
    rx.recv_timeout(Duration::from_secs(8))
        .map_err(|_| "Windows did not answer".to_string())?
        .map_err(|code| format!("Windows refused ({code})"))?;
    Ok(Tap(stop))
}

/// Sound comes every 10 ms and leaves every 10 ms, not at the same moment.
const SPARE: usize = RATE as usize / 100 * 2;

/// What waits to be played: as little as possible.
#[derive(Default)]
struct Line {
    sound: std::collections::VecDeque<f32>,
    runs: bool,
    /// The least that was left over lately, and for how many blocks that was counted.
    least: usize,
    blocks: u32,
}
impl Line {
    /// Fills a block to play. The two clocks aren't exactly the same: when there is always
    /// something left over, single samples are skipped until there isn't.
    fn fill(&mut self, out: &mut [f32]) {
        if !self.runs && self.sound.len() < SPARE + out.len() {
            out.fill(0.);
            return;
        }
        if self.sound.len() < out.len() {
            // It ran dry (a pause, or a hiccup): collect the spare again.
            self.runs = false;
            let n = self.sound.len();
            for (o, x) in out.iter_mut().zip(self.sound.drain(..)) {
                *o = x
            }
            out[n..].fill(0.);
            return;
        }
        if !self.runs {
            // Start with the newest.
            let extra = (self.sound.len() - SPARE - out.len()) & !1;
            self.sound.drain(..extra);
            (self.runs, self.least, self.blocks) = (true, usize::MAX, 0);
        }
        let n = out.len();
        for (o, x) in out.iter_mut().zip(self.sound.drain(..n)) {
            *o = x
        }
        self.least = self.least.min(self.sound.len());
        self.blocks += 1;
        if self.blocks == 20 {
            if self.least > SPARE * 2 {
                self.sound.drain(..(self.least - SPARE) & !1);
            } else if self.least > SPARE + SPARE / 2 {
                self.sound.drain(..2);
            }
            (self.least, self.blocks) = (usize::MAX, 0)
        }
    }
}
/// Where the sound for a `Speaker` goes.
#[derive(Clone)]
pub struct Waiting(Arc<std::sync::Mutex<Line>>);
impl Waiting {
    pub fn push(&self, sound: impl Iterator<Item = f32>) {
        let mut l = self.0.lock().unwrap();
        l.sound.extend(sound);
        // (nothing takes it when the output is gone)
        let over = l.sound.len().saturating_sub(RATE as usize / 5 * 2) & !1;
        l.sound.drain(..over);
    }
}
/// The shortest way to a sound output Windows has for every sound card. Follows the system's
/// choice when no output is named.
pub struct Speaker {
    line: Waiting,
    over: Arc<AtomicBool>,
}
impl Drop for Speaker {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
    }
}
impl Speaker {
    /// `device`: as GStreamer names it.
    pub fn open(device: Option<String>) -> Result<Self, String> {
        let over = Arc::new(AtomicBool::new(false));
        let line = Waiting(Default::default());
        let (to, stop) = (line.clone(), over.clone());
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("spotify-speaker".into())
            .spawn(move || {
                // SAFETY: only this thread's COM.
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                quickly();
                let mut tell = Some(tx);
                while !stop.load(Ordering::Relaxed) {
                    let done = play(device.as_deref(), &to, &stop, &mut tell);
                    if let (Some(tx), Err(e)) = (tell.take(), &done) {
                        let _ = tx.send(Err(e.to_string()));
                        return;
                    }
                    if done.is_err() {
                        // Unplugged, for one: there is another output in a moment.
                        std::thread::sleep(Duration::from_millis(200))
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| "The sound output does not answer".to_string())??;
        Ok(Self { line, over })
    }
    pub fn queue(&self) -> Waiting {
        self.line.clone()
    }
}
/// Sound threads go first, as Windows wants it for sound.
fn quickly() {
    use windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
    let mut n = 0;
    // SAFETY: for the calling thread; Windows takes it back when the thread ends.
    unsafe {
        let _ = AvSetMmThreadCharacteristicsW(windows::core::w!("Pro Audio"), &mut n);
    }
}
/// `\\?\SWD#MMDEVAPI#{0.0.0.00000000}.{...}#{...}` or `{0.0.0.00000000}.{...}`: the part Windows'
/// device list knows.
fn endpoint(device: &str) -> &str {
    device
        .split('#')
        .find(|p| p.starts_with("{0.0."))
        .unwrap_or(device)
}
/// Plays until it is over or the system's choice is another output (then Ok).
fn play(
    device: Option<&str>,
    line: &Waiting,
    over: &AtomicBool,
    tell: &mut Option<mpsc::Sender<Result<(), String>>>,
) -> windows::core::Result<()> {
    // SAFETY: COM calls on interfaces held here; the buffer is used only until it's released.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let usual = || -> windows::core::Result<(IMMDevice, String)> {
            let d = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let id = d.GetId()?;
            let name = id.to_string().unwrap_or_default();
            windows::Win32::System::Com::CoTaskMemFree(Some(id.0 as _));
            Ok((d, name))
        };
        let picked = device.and_then(|d| {
            all.GetDevice(&windows::core::HSTRING::from(endpoint(d)))
                .ok()
        });
        let follows = picked.is_none();
        let (out, id) = match picked {
            Some(d) => (d, String::new()),
            None => usual()?,
        };
        let client: IAudioClient = out.Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            0,
            0,
            &FORMAT,
            None,
        )?;
        struct Event(HANDLE);
        impl Drop for Event {
            fn drop(&mut self) {
                // SAFETY: ours, and closed once.
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
        let ready = Event(CreateEventW(None, false, false, None)?);
        client.SetEventHandle(ready.0)?;
        let mut period = 0;
        client.GetDevicePeriod(Some(&mut period), None)?;
        // One block is played while the next one waits: more would only be delay.
        let block = (period * RATE as i64 / 10_000_000) as u32;
        let size = client.GetBufferSize()?;
        let full = (block * 2).min(size);
        let render: IAudioRenderClient = client.GetService()?;
        let fill = |n: u32, silent: bool| -> windows::core::Result<()> {
            let to = render.GetBuffer(n)? as *mut f32;
            let to = std::slice::from_raw_parts_mut(to, n as usize * 2);
            if silent {
                to.fill(0.)
            } else {
                line.0.lock().unwrap().fill(to)
            }
            render.ReleaseBuffer(n, 0)
        };
        fill(block.min(size), true)?;
        client.Start()?;
        if let Some(tx) = tell.take() {
            let _ = tx.send(Ok(()));
        }
        let mut looked = std::time::Instant::now();
        while !over.load(Ordering::Relaxed) {
            WaitForSingleObject(ready.0, 100);
            let room = full.saturating_sub(client.GetCurrentPadding()?);
            if room > 0 {
                fill(room, false)?
            }
            if follows && looked.elapsed() > Duration::from_secs(1) {
                looked = std::time::Instant::now();
                if usual().is_ok_and(|(_, now)| now != id) {
                    break;
                }
            }
        }
        let _ = client.Stop();
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    /// The program has no sound open.
    NoSound,
    Same,
    Changed,
}
/// A program's place in Windows' volume mixer. Stays on one thread.
pub struct Mixer {
    pid: u32,
    found: Vec<ISimpleAudioVolume>,
}
impl Mixer {
    pub fn new(pid: u32) -> Self {
        // SAFETY: only this thread's COM.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        Self { pid, found: vec![] }
    }
    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }
    /// Look again: it may play on another output now.
    pub fn forget(&mut self) {
        self.found.clear()
    }
    fn look(&self) -> windows::core::Result<Vec<ISimpleAudioVolume>> {
        let mut found = vec![];
        let all_of_it = family(self.pid);
        // SAFETY: COM calls on interfaces held here.
        unsafe {
            let all: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..devices.GetCount()? {
                let sessions = devices
                    .Item(i)?
                    .Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                    .and_then(|m| m.GetSessionEnumerator());
                let Ok(sessions) = sessions else { continue };
                for j in 0..sessions.GetCount()? {
                    let one = sessions.GetSession(j)?;
                    let whose = one.cast::<IAudioSessionControl2>()?.GetProcessId()?;
                    if all_of_it.contains(&whose) {
                        found.push(one.cast()?)
                    }
                }
            }
        }
        Ok(found)
    }
    pub fn set(&mut self, level: f32) -> Level {
        if self.found.is_empty() {
            self.found = self.look().unwrap_or_default()
        }
        let mut answer = Level::NoSound;
        for v in &self.found {
            // SAFETY: as above.
            unsafe {
                match v.GetMasterVolume() {
                    Ok(now) if (now - level).abs() <= level * 0.01 => {
                        if answer == Level::NoSound {
                            answer = Level::Same
                        }
                    }
                    Ok(_) if v.SetMasterVolume(level, std::ptr::null()).is_ok() => {
                        answer = Level::Changed
                    }
                    _ => {}
                }
            }
        }
        if answer == Level::NoSound {
            self.found.clear()
        }
        answer
    }
}

/// Every program that runs: its number, the one that started it, and its file's name.
fn programs() -> Vec<(u32, u32, String)> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut all = vec![];
    // SAFETY: the snapshot is ours and closed at the end; the entry says its own size.
    unsafe {
        if let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut one = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(list, &mut one).is_ok();
            while more {
                let name = one.szExeFile.iter().take_while(|c| **c != 0);
                let name = String::from_utf16_lossy(&name.copied().collect::<Vec<_>>());
                all.push((one.th32ProcessID, one.th32ParentProcessID, name));
                more = Process32NextW(list, &mut one).is_ok()
            }
            let _ = CloseHandle(list);
        }
    }
    all
}
/// Does a program with this file name run?
pub fn runs(exe: &str) -> bool {
    programs().iter().any(|(_, _, n)| n.eq_ignore_ascii_case(exe))
}
/// A program and everything it started: Soloist's sound may come from its second process.
fn family(pid: u32) -> Vec<u32> {
    let all: Vec<_> = programs().into_iter().map(|(id, by, _)| (id, by)).collect();
    with_children(pid, &all)
}
fn with_children(pid: u32, all: &[(u32, u32)]) -> Vec<u32> {
    let mut found = vec![pid];
    let mut i = 0;
    while i < found.len() {
        for (child, parent) in all {
            if *parent == found[i] && !found.contains(child) {
                found.push(*child)
            }
        }
        i += 1
    }
    found
}

/// Ends a program together with this one, even when this one crashes.
pub struct Job(Option<HANDLE>);
// SAFETY: a job handle may be used from any thread.
unsafe impl Send for Job {}
impl Job {
    pub fn hold(child: &std::process::Child) -> Self {
        use std::os::windows::io::AsRawHandle;
        Self::of(child.as_raw_handle())
    }
    /// The same for a program that is known by its handle.
    pub fn of(child: std::os::windows::io::RawHandle) -> Self {
        use windows::Win32::System::JobObjects::*;
        // SAFETY: the child's handle is alive, and `info` outlives the call that reads it.
        unsafe {
            let Ok(job) = CreateJobObjectW(None, None) else {
                return Self(None);
            };
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                size_of_val(&info) as u32,
            );
            let _ = AssignProcessToJobObject(job, HANDLE(child));
            Self(Some(job))
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if let Some(job) = self.0 {
            // SAFETY: ours, and closed once.
            unsafe {
                let _ = CloseHandle(job);
            }
        }
    }
}

/// Does the file have a signature that Windows trusts, and is it unchanged since?
pub fn signed(file: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Security::WinTrust::*;
    let name: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: windows::core::PCWSTR(name.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_IGNORE,
        ..Default::default()
    };
    let mut how = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: the structures live until the call returns; no window is involved.
    unsafe {
        WinVerifyTrust(
            windows::Win32::Foundation::HWND(std::ptr::null_mut()),
            &mut how,
            std::ptr::from_mut(&mut data).cast(),
        ) == 0
    }
}

/// A tone nobody can hear, from another program: what is left of it when that program is turned
/// down in Windows' mixer?
/// Another program for the tests below: this one again, playing what `SOUND` says.
#[cfg(test)]
pub fn another_program(sound: &str) -> std::process::Child {
    std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "desktop::tap::plays_a_sound"])
        .env("SORANIX_TEST_SOUND", sound)
        .arg("--nocapture")
        .spawn()
        .unwrap()
}
#[test]
#[ignore = "helps the tests below"]
fn plays_a_sound() {
    use gstreamer::prelude::*;
    let Ok(sound) = std::env::var("SORANIX_TEST_SOUND") else {
        return;
    };
    gstreamer::init().unwrap();
    let line = format!("{sound} ! audio/x-raw,rate=48000,channels=2 ! wasapi2sink");
    let player = gstreamer::parse::launch(&line).unwrap();
    player.set_state(gstreamer::State::Playing).unwrap();
    println!("{:?}", player.state(gstreamer::ClockTime::from_seconds(5)));
    if let Some(m) = player.bus().unwrap().timed_pop_filtered(
        gstreamer::ClockTime::from_seconds(40),
        &[gstreamer::MessageType::Error],
    ) {
        println!("{m:?}")
    }
    let _ = player.set_state(gstreamer::State::Null);
}
#[test]
#[ignore = "needs a sound output"]
fn a_program_turned_down_is_still_heard_exactly() {
    use std::sync::Mutex;
    let mut child = another_program("audiotestsrc freq=1000 volume=0.001");
    let pid = child.id();
    let sound = Arc::new(Mutex::new(Vec::<f32>::new()));
    let to = sound.clone();
    let tap = listen(pid, move |s| to.lock().unwrap().extend(s)).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let mut mixer = Mixer::new(pid);
    for level in [1.0f32, 0.1, 0.001, 0.0001, 0.0] {
        let found = mixer.set(level);
        std::thread::sleep(Duration::from_millis(300));
        sound.lock().unwrap().clear();
        std::thread::sleep(Duration::from_millis(400));
        let s = sound.lock().unwrap().clone();
        let left: Vec<f64> = s.iter().step_by(2).map(|x| *x as f64).collect();
        let peak = left.iter().fold(0f64, |a, x| a.max(x.abs()));
        // How much isn't the 1000 Hz tone (48 samples for one wave).
        let n = left.len() / 48 * 48;
        let (mut re, mut im, mut all) = (0., 0., 0.);
        for (i, x) in left[..n].iter().enumerate() {
            let a = i as f64 * std::f64::consts::TAU / 48.;
            re += x * a.cos();
            im += x * a.sin();
            all += x * x;
        }
        let tone = 2. * (re * re + im * im) / n.max(1) as f64;
        let rest = 10. * ((all - tone).max(1e-300) / all.max(1e-300)).log10();
        println!("level {level}: session {found:?}, {} samples, peak {peak:.3e}, noise {rest:.0} dB", s.len());
    }
    mixer.set(1.);
    drop(tap);
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn the_line_stays_short_and_starts_with_the_newest() {
    let mut l = Line::default();
    let mut out = [9f32; 960];
    l.sound.extend([1.; 960]);
    l.fill(&mut out);
    assert_eq!(out, [0.; 960], "nothing is spare yet");
    l.sound.extend([2.; 1920]);
    l.fill(&mut out);
    assert_eq!((out, l.sound.len()), ([2.; 960], SPARE));
    // A block comes for each that leaves, and one too many: it is given up bit by bit.
    l.sound.extend([3.; 960]);
    for _ in 0..200 {
        l.sound.extend([3.; 960]);
        l.fill(&mut out);
    }
    assert_eq!(l.sound.len(), SPARE + 960 - 18);
    l.sound.clear();
    l.fill(&mut out);
    assert!(!l.runs && out == [0.; 960]);
}
#[test]
fn outputs_are_found_by_either_name() {
    let id = "{0.0.0.00000000}.{8a7c2d3e-0000-0000-0000-000000000000}";
    assert_eq!(endpoint(id), id);
    let long = format!(r"\\?\SWD#MMDEVAPI#{id}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}");
    assert_eq!(endpoint(&long), id);
}
#[test]
fn a_program_comes_with_what_it_started() {
    assert_eq!(with_children(5, &[(1, 0), (6, 5), (9, 6), (5, 1), (7, 1)]), [5, 6, 9]);
    assert_eq!(with_children(5, &[(5, 5)]), [5]);
    let mut child = another_program("audiotestsrc volume=0");
    assert!(family(std::process::id()).contains(&child.id()));
    let _ = child.kill();
    let _ = child.wait();
}
#[test]
fn a_program_that_runs_is_found_by_its_name() {
    let me = std::env::current_exe().unwrap();
    let me = me.file_name().unwrap().to_string_lossy().to_uppercase();
    assert!(runs(&me));
    assert!(!runs("no-such-program-here.exe"));
}
