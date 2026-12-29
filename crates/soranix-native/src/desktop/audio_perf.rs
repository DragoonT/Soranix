use super::*;
use crate::desktop::{cache::Covers, skin, ui::Table, SP, YT};
use gtk::glib;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::FILETIME,
    System::Threading::{GetCurrentProcess, GetProcessTimes},
};

// PROCESS_MEMORY_COUNTERS_EX, including the combined private allocation.
#[repr(C)]
struct ProcessMemory {
    size: u32,
    page_faults: u32,
    bytes: [usize; 9],
}

extern "system" {
    fn K32GetProcessMemoryInfo(process: *mut std::ffi::c_void, to: *mut usize, size: u32) -> i32;
}

fn private_mib() -> f64 {
    let size = std::mem::size_of::<ProcessMemory>() as u32;
    let mut info = ProcessMemory {
        size,
        page_faults: 0,
        bytes: [0; 9],
    };
    // SAFETY: the output buffer has the documented layout and size for this process.
    assert_ne!(
        unsafe {
            K32GetProcessMemoryInfo(
                GetCurrentProcess().0,
                std::ptr::from_mut(&mut info).cast(),
                size,
            )
        },
        0
    );
    info.bytes[8] as f64 / 1_048_576.
}

fn cpu_time() -> Duration {
    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the process handle and all four output pointers are valid.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    }
    .unwrap();
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

#[test]
#[ignore = "measures process resources with unmapped widgets and a silent sink"]
fn measure_unmapped_resources() {
    let started = Instant::now();
    gtk::init().unwrap();
    gst::init().unwrap();
    let table = Table::new(true);
    let mut audio = Audio::new(true).unwrap();
    let played = silent_output(&mut audio, true);
    let bus = audio.player.bus().unwrap();
    let wavs = [signal_file(2, |_| 8192), signal_file(2, |_| -8192)];
    let tracks = wavs.each_ref().map(|wav| Track::file(wav.path()).unwrap());
    let mut art = skin::wear("Soranix", true).unwrap();
    assert!(art.get("main").is_some());
    eprintln!(
        "GTK, Library table, silent GStreamer and built-in skin: {:.2?}",
        started.elapsed()
    );

    audio.load(&tracks[0]).unwrap();
    played.recv_timeout(Duration::from_secs(5)).unwrap();
    audio.set(State::Paused).unwrap();
    audio.player.state(ClockTime::from_seconds(5)).0.unwrap();
    let wall = Instant::now();
    let cpu = cpu_time();
    let main = glib::MainLoop::new(None, false);
    let done = main.clone();
    glib::timeout_add_local_once(Duration::from_secs(10), move || done.quit());
    main.run();
    eprintln!(
        "paused silent pipeline with unmapped Library: {:.2?} CPU over {:.2?}",
        cpu_time() - cpu,
        wall.elapsed()
    );

    let dir = tempfile::tempdir().unwrap();
    let cache = Covers::new(dir.path().to_path_buf());
    let duration = std::env::var("SORANIX_PERF_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .map(Duration::from_secs)
        .unwrap_or_default();
    let rounds = 480;
    let start = Instant::now();
    eprintln!("before repeated changes: {:.1} MiB private", private_mib());
    for i in 0..rounds {
        let from = i as usize % tracks.len();
        audio.set(State::Null).unwrap();
        while played.try_recv().is_ok() {}
        audio.load(&tracks[from]).unwrap();
        let (_, samples) = played.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(samples[0].is_sign_negative(), from == 1);
        assert!(bus.pop_filtered(&[gst::MessageType::Error]).is_none());

        let service = [SP, YT, 0][(i / 12) as usize % 3];
        if i % 12 == 0 {
            let name = ["Soranix", "Classic", "Classic Amber"][(i / 36) as usize % 3];
            art = skin::wear(name, true).unwrap();
            assert!(art.get("main").is_some());
            let rows: Vec<_> = (0..5000)
                .map(|n| Track {
                    service,
                    title: format!("Track {n} in round {i}"),
                    artist: format!("Artist {}", n % 30),
                    ..Track::empty()
                })
                .collect();
            table.fill(&rows);
        }
        let key = format!("cover-{service}-{i}");
        let color = (i % 256) as u8;
        cache.remember(key.clone(), Arc::new(vec![color; 256 * 1024]));
        assert!(cache.remembered(&key).is_some());
        let pixbuf = skin::small_pixbuf(&vec![color; 22 * 22 * 3], 22);
        table.set_picture(i as usize % 5000, &pixbuf);
        audio.set(State::Null).unwrap();
        std::thread::sleep((duration / rounds * (i + 1)).saturating_sub(start.elapsed()));
        if (i + 1) % 80 == 0 {
            eprintln!(
                "{} changes at {:.2?}: {:.1} MiB private",
                i + 1,
                start.elapsed(),
                private_mib()
            );
        }
    }
}
