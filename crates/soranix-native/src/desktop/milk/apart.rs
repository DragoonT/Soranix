//! MilkDrop in a program of its own. The graphics driver takes 50 to 500 MB in the program that
//! uses it and gives them back only when that ends; and while it reads a heavy shader everything
//! in that program waits. So Soranix starts itself a second time, without its windows: that one
//! draws into the MilkDrop window and is gone, with everything the driver took, as soon as the
//! window closes. The music never waits for it.
//!
//! What they say to each other goes through the second one's input and output: the length of the
//! words and of the numbers after them (4 bytes each), then both.
use super::{
    draw::{Ready, SOFTLY},
    list, more,
    run::Size,
    screen::{Picture, Screen},
    sound::LONG,
    straight::{Place, Straight},
};
use crate::desktop::{crash, tap::Job};
use gtk::cairo::ImageSurface;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    io::{Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        HiDpi::{GetWindowDpiAwarenessContext, SetProcessDpiAwarenessContext},
        WindowsAndMessaging::IsWindow,
    },
};

pub const CALLED: &str = "--milkdrop=";

#[derive(Serialize, Deserialize)]
enum Ask {
    /// Reads this preset and shows it.
    Show(u32, String),
    /// Tries a preset sent in the trailing bytes without saving it.
    Try(u32, String),
    /// The next picture, so many seconds after the last one. The numbers are what sounds now.
    Next { passed: f64, rate: u32, place: Place },
    /// The same picture again: the window or the letters have changed.
    Again { place: Place },
    /// What stands over the picture: how wide and high it is, and the dots. 0: nothing.
    Letters { wide: i32, high: i32 },
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub enum Says {
    /// It can draw here.
    Open,
    /// It can't, and never will on this computer.
    Unable(String),
    /// The preset that was asked for last is shown now, or why not.
    Came(u32, Result<(), String>),
    /// The picture that was asked for is there.
    Done { slow: bool, changing: bool },
    /// It ended by itself.
    Gone,
}
fn send(to: &mut impl Write, what: &impl Serialize, numbers: &[u8]) -> std::io::Result<()> {
    let words = serde_json::to_vec(what)?;
    let mut all = Vec::with_capacity(8 + words.len() + numbers.len());
    all.extend((words.len() as u32).to_le_bytes());
    all.extend((numbers.len() as u32).to_le_bytes());
    all.extend(words);
    all.extend(numbers);
    to.write_all(&all)?;
    to.flush()
}
fn receive<T: DeserializeOwned>(from: &mut impl Read) -> Option<(T, Vec<u8>)> {
    let mut long = [0; 8];
    from.read_exact(&mut long).ok()?;
    let [words, numbers] = [0, 4].map(|i| u32::from_le_bytes(long[i..i + 4].try_into().unwrap()) as usize);
    // (letters over the widest screens are a few MB)
    if words > 1 << 20 || numbers > 1 << 28 {
        return None;
    }
    let mut words = vec![0; words];
    from.read_exact(&mut words).ok()?;
    let mut rest = vec![0; numbers];
    from.read_exact(&mut rest).ok()?;
    Some((serde_json::from_slice(&words).ok()?, rest))
}

/// The other program, as Soranix sees it.
pub struct Apart {
    child: Child,
    _together: Job,
    to: Sender<(Ask, Vec<u8>)>,
    from: Receiver<Says>,
    closing: Arc<AtomicBool>,
    /// It works on a picture: the next one is not asked for before that is done.
    busy: bool,
    /// Which preset load request is current, so stale replies are discarded.
    turn: u32,
    words: String,
    /// There was a picture.
    pub drawn: bool,
}
impl Apart {
    /// Starts it for this window.
    pub fn start(below: isize) -> std::io::Result<Self> {
        use std::os::windows::process::CommandExt;
        let mut child = Command::new(std::env::current_exe()?)
            .arg(format!("{CALLED}{below}"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .creation_flags(0x0800_0000) // no console window
            .spawn()?;
        let together = Job::hold(&child);
        let (mut its_in, mut its_out) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        // Nothing here waits for it: threads do.
        let (to, asked) = channel::<(Ask, Vec<u8>)>();
        std::thread::spawn(move || {
            for (ask, numbers) in asked {
                if send(&mut its_in, &ask, &numbers).is_err() {
                    break;
                }
            }
        });
        let (says, from) = channel();
        let closing = Arc::new(AtomicBool::new(false));
        let closed = closing.clone();
        std::thread::spawn(move || {
            let mut unable = false;
            while let Some((one, _)) = receive(&mut its_out) {
                unable |= matches!(&one, Says::Unable(_));
                if says.send(one).is_err() {
                    return;
                }
            }
            if !unable && !closed.load(Ordering::Acquire) {
                crash::milkdrop_ended();
            }
            let _ = says.send(Says::Gone);
        });
        Ok(Self { child, _together: together, to, from, closing, busy: false, turn: 0, words: String::new(), drawn: false })
    }
    fn ask(&self, ask: Ask, numbers: Vec<u8>) {
        let _ = self.to.send((ask, numbers));
    }
    pub fn show(&mut self, id: &str) {
        self.turn = self.turn.wrapping_add(1);
        self.ask(Ask::Show(self.turn, id.to_owned()), vec![])
    }
    pub fn try_preset(&mut self, name: &str, bytes: Vec<u8>) {
        self.turn = self.turn.wrapping_add(1);
        self.ask(Ask::Try(self.turn, name.to_owned()), bytes)
    }
    /// The next thing it said, if there is one.
    pub fn says(&mut self) -> Option<Says> {
        loop {
            let one = self.from.try_recv().ok()?;
            if !keep_reply(&one, self.turn) {
                continue;
            }
            if matches!(one, Says::Done { .. }) {
                (self.busy, self.drawn) = (false, true)
            }
            return Some(one);
        }
    }
    /// Whether the last picture is done.
    pub fn free(&self) -> bool {
        !self.busy
    }
    pub fn next(&mut self, sound: &[f32], rate: u32, passed: f64, place: Place) {
        self.busy = true;
        // (a preset hears only the middle)
        let spare = sound.len().saturating_sub(LONG) / 2;
        let heard: Vec<u8> = sound[spare..].iter().take(LONG).flat_map(|v| v.to_le_bytes()).collect();
        self.ask(Ask::Next { passed, rate, place }, heard)
    }
    pub fn again(&self, place: Place) {
        if self.drawn {
            self.ask(Ask::Again { place }, vec![])
        }
    }
    /// `words` say what stands over the picture, and `write` writes that.
    pub fn letters(&mut self, words: &str, place: Place, write: impl FnOnce() -> Option<ImageSurface>) {
        let key = if words.is_empty() { String::new() } else { format!("{words}\0{place:?}") };
        if key == self.words {
            return;
        }
        self.words = key;
        let (mut wide, mut high, mut dots) = (0, 0, vec![]);
        if let Some(mut paper) = Some(()).filter(|_| !words.is_empty()).and_then(|_| write()) {
            paper.flush();
            // (four bytes for a dot: a row has no gap at its end)
            (wide, high) = (paper.width(), paper.height());
            if let Ok(data) = paper.data() {
                dots = data.to_vec()
            };
        }
        self.ask(Ask::Letters { wide, high }, dots)
    }
}
impl Drop for Apart {
    fn drop(&mut self) {
        // (the driver needs a moment to end, and nobody waits for it)
        self.closing.store(true, Ordering::Release);
        let _ = self.child.kill();
    }
}

/// The other program itself: `None` when it isn't one.
pub fn run(args: &[String]) -> Option<()> {
    let below = args.iter().find_map(|a| a.strip_prefix(CALLED))?;
    crash::watch_milkdrop();
    let below = HWND(below.parse::<isize>().unwrap_or(0) as *mut _);
    let mut out = std::io::stdout();
    // SAFETY: only asks about a window, and says that this program sees sizes the same way as
    // the one it belongs to (or everything would be stretched on dense screens).
    unsafe {
        if !IsWindow(Some(below)).as_bool() {
            return Some(());
        }
        let _ = SetProcessDpiAwarenessContext(GetWindowDpiAwarenessContext(below));
    }
    let screen = match Straight::over(below) {
        Ok((straight, gl)) => Screen::of(straight, gl),
        Err(e) => {
            let _ = send(&mut out, &Says::Unable(e), &[]);
            return Some(());
        }
    };
    if send(&mut out, &Says::Open, &[]).is_ok() {
        work(&screen, &mut out);
    }
    // (without the driver's own tidying up, which can take a second)
    std::process::exit(0)
}
enum Event {
    Asked(Ask, Vec<u8>),
    /// A preset was read, or not; and how many had been asked for when that began.
    Read(u32, Result<Ready, String>),
    End,
}
/// Has a preset read by a thread.
fn read(id: String, turn: u32, p: &Picture, to: &Sender<Event>) {
    let (now, to) = (p.moment(), to.clone());
    std::thread::spawn(move || {
        let got = list::read(&id).and_then(|p| Ready::new(p, now, rand::random()));
        let _ = to.send(Event::Read(turn, got));
    });
}
/// Has an in-memory preset read by a thread, under the same limits as saved presets.
fn read_bytes(bytes: Vec<u8>, turn: u32, p: &Picture, to: &Sender<Event>) {
    let (now, to) = (p.moment(), to.clone());
    std::thread::spawn(move || {
        let got = if bytes.len() > more::MAX_PRESET_BYTES {
            Err("preset is too big".into())
        } else {
            more::parse_preset(&bytes).and_then(|p| Ready::new(p, now, rand::random()))
        };
        let _ = to.send(Event::Read(turn, got));
    });
}
enum Wait {
    Show(String),
    Try(Vec<u8>),
}
/// Does what it is asked until nobody is there any more.
fn work(screen: &Screen, out: &mut impl Write) -> Option<()> {
    let (to, events) = channel();
    let asked = to.clone();
    std::thread::spawn(move || {
        while let Some((ask, numbers)) = receive(&mut std::io::stdin()) {
            if asked.send(Event::Asked(ask, numbers)).is_err() {
                return;
            }
        }
        let _ = asked.send(Event::End);
    });
    // The first picture says how large all this has to be; what comes before it waits.
    let (mut picture, mut waits, mut written) = (None::<Picture>, None::<Wait>, None);
    let (mut turn, mut shown) = (0, false);
    loop {
        match events.recv().ok()? {
            Event::End => return None,
            Event::Asked(Ask::Letters { wide, high }, dots) => match picture.as_mut() {
                Some(p) => screen.letters(p, (wide, high), &dots),
                None => written = Some((wide, high, dots)),
            },
            Event::Asked(Ask::Show(asked_turn, id), _) => {
                turn = asked_turn;
                match &picture {
                    Some(p) => read(id, turn, p, &to),
                    None => waits = Some(Wait::Show(id)),
                }
            }
            Event::Asked(Ask::Try(asked_turn, _), bytes) => {
                turn = asked_turn;
                match &picture {
                    Some(p) => read_bytes(bytes, turn, p, &to),
                    None => waits = Some(Wait::Try(bytes)),
                }
            }
            Event::Read(of, got) => {
                let Some(p) = picture.as_mut().filter(|_| of == turn) else { continue };
                let came = got.map(|ready| {
                    // (the first one is there at once)
                    let long = if shown { SOFTLY.as_secs_f64() } else { 0. };
                    shown = true;
                    for wrong in screen.show(p, ready, long) {
                        eprintln!("MilkDrop: {wrong}")
                    }
                });
                send(out, &Says::Came(of, came), &[]).ok()?
            }
            Event::Asked(Ask::Next { passed, rate, place }, heard) => {
                let size = Size { w: place.2.max(1), h: place.3.max(1) };
                if picture.is_none() {
                    let mut p = match screen.picture(size, rand::random()) {
                        Ok(p) => p,
                        Err(e) => {
                            let _ = send(out, &Says::Unable(e), &[]);
                            return None;
                        }
                    };
                    if let Some((wide, high, dots)) = written.take() {
                        screen.letters(&mut p, (wide, high), &dots)
                    }
                    if let Some(wait) = waits.take() {
                        match wait {
                            Wait::Show(id) => read(id, turn, &p, &to),
                            Wait::Try(bytes) => read_bytes(bytes, turn, &p, &to),
                        }
                    }
                    picture = Some(p)
                }
                let p = picture.as_mut()?;
                let sound: Vec<f32> = heard.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
                if let Err(e) = screen.draw(p, size, &sound, rate, passed) {
                    eprintln!("MilkDrop: {e}");
                    return None;
                }
                screen.put(p, place);
                send(out, &Says::Done { slow: p.too_slow(), changing: p.changing() }, &[]).ok()?
            }
            Event::Asked(Ask::Again { place }, _) => {
                if let Some(p) = picture.as_mut().filter(|p| p.drawn) {
                    screen.put(p, place)
                }
            }
        }
    }
}
fn keep_reply(one: &Says, turn: u32) -> bool {
    !matches!(one, Says::Came(of, _) if *of != turn)
}
#[test]
fn what_is_said_arrives_whole() {
    let mut pipe = vec![];
    send(&mut pipe, &Ask::Next { passed: 0.016, rate: 48000, place: (1, -2, 3, 4) }, &[1, 2, 3]).unwrap();
    send(&mut pipe, &Ask::Show(1, "a \u{2605} \0 name".into()), &[]).unwrap();
    send(&mut pipe, &Ask::Try(2, "demo".into()), br#"{"baseVals":{}}"#).unwrap();
    send(&mut pipe, &Says::Came(2, Err("why".into())), &[]).unwrap();
    let mut from = &pipe[..];
    let (first, numbers) = receive::<Ask>(&mut from).unwrap();
    assert!(matches!(first, Ask::Next { rate: 48000, place: (1, -2, 3, 4), .. }) && numbers == [1, 2, 3]);
    assert!(matches!(receive::<Ask>(&mut from), Some((Ask::Show(1, id), _)) if id == "a \u{2605} \0 name"));
    assert!(matches!(
        receive::<Ask>(&mut from),
        Some((Ask::Try(2, name), bytes)) if name == "demo" && bytes == br#"{"baseVals":{}}"#
    ));
    assert_eq!(receive::<Says>(&mut from).unwrap().0, Says::Came(2, Err("why".into())));
    assert!(receive::<Says>(&mut from).is_none());
    assert!(!keep_reply(&Says::Came(1, Ok(())), 2));
    assert!(keep_reply(&Says::Came(2, Err("why".into())), 2));
    assert!(keep_reply(&Says::Done { slow: false, changing: false }, 2));
    // Something cut off, or lengths that make no sense: nothing.
    assert!(receive::<Ask>(&mut &pipe[..20]).is_none());
    assert!(receive::<Ask>(&mut &[255u8; 64][..]).is_none())
}
