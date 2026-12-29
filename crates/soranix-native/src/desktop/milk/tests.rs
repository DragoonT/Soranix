use super::{
    draw::{Ready, Stage},
    names::{Shape, Wave, QS},
    preset::{from_json, starts, Piece, Preset, Tongue},
    run::{Now, Running, Size},
    screen::Screen,
    sound::Sound,
    *,
};
use std::{
    path::PathBuf,
    sync::{mpsc, Mutex, OnceLock},
    time::Instant,
};

type Job = Box<dyn FnOnce(&Screen) + Send>;
/// Does something with OpenGL, all on one thread: GTK wants that. Without OpenGL on this
/// computer it says so and passes.
fn drawing(job: impl FnOnce(&gl::Gl) + Send + 'static) {
    on_screen(move |s| job(&s.gl))
}
fn on_screen(job: impl FnOnce(&Screen) + Send + 'static) {
    static WORK: OnceLock<Mutex<Option<mpsc::Sender<Job>>>> = OnceLock::new();
    let work = WORK.get_or_init(|| {
        let (to, from) = mpsc::channel::<Job>();
        let (ready, is_ready) = mpsc::channel();
        std::thread::spawn(move || {
            // (kept to the end: taking them down on another thread than the main one hangs)
            let screen = gtk::init().map_err(|e| e.to_string()).and_then(|_| Screen::open());
            let gl = std::mem::ManuallyDrop::new(screen);
            let _ = ready.send(gl.as_ref().map(drop).map_err(Clone::clone));
            if let Ok(gl) = &*gl {
                for job in from {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(gl)));
                }
            }
        });
        Mutex::new(match is_ready.recv() {
            Ok(Ok(())) => Some(to),
            e => {
                eprintln!("no OpenGL here, so nothing is drawn: {e:?}");
                None
            }
        })
    });
    let Some(to) = work.lock().unwrap().clone() else {
        return;
    };
    let (done, is_done) = mpsc::channel();
    let _ = to.send(Box::new(move |gl| {
        job(gl);
        let _ = done.send(());
    }));
    is_done.recv().expect("the drawing failed, see above");
}
fn moment(size: Size) -> Now {
    Now { frame: 0, time: 0., fps: 30., loud: [1.; 3], soft: [1.; 3], size }
}
fn collection() -> PathBuf {
    let own = std::env::var_os("SORANIX_MILK_PRESETS").map(PathBuf::from);
    own.unwrap_or("D:/Soranix-night-tools/ref/butterchurn-presets/presets/converted".into())
}
fn setting(name: &str, usual: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(usual)
}
/// How deep programs may be nested while they are read asks for a large stack, as in the app.
fn roomy<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(code::STACK).spawn(job).unwrap().join().unwrap()
}
const SMALL: Size = Size { w: 64, h: 48 };
/// What `q1` is after the first picture.
fn answer(tongue: Tongue, frame: &str) -> f64 {
    let p = Preset { tongue, frame: frame.into(), ..Default::default() };
    roomy(move || {
        let mut run = Running::new(&p, &moment(SMALL), 1).unwrap();
        run.frame(&moment(SMALL));
        run.seen[QS]
    })
}
fn refused(tongue: Tongue, frame: String) -> bool {
    // (one in a .milk file is left out, and the rest is shown)
    if tongue == Tongue::Eel {
        return roomy(move || {
            let mut memory = code::Memory::new(1);
            let mut scope = names::Scope::new(&mut memory, &[]).unwrap();
            let read = eel::read(&frame, &mut scope);
            read.and_then(|p| code::compile(&p.ex, scope.memory)).is_err()
        });
    }
    let p = Preset { tongue, frame, ..Default::default() };
    roomy(move || Running::new(&p, &moment(SMALL), 1).is_err())
}
fn near(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-9 * b.abs().max(1.) || (a.is_nan() && b.is_nan())
}
#[test]
fn milkdrops_own_programs_give_the_right_numbers() {
    // MilkDrop divides by nothing without a fuss, and has whole numbers for % | &
    for (text, right) in [
        ("1 + 2 * 3", 7.),
        ("(1 + 2) * 3", 9.),
        ("-2 + 5", 3.),
        ("10 - 4 - 3", 3.),
        ("2 / 0", 0.),
        ("7 % 4", 3.),
        ("7 % 0", 0.),
        ("6 & 3", 2.),
        ("6 | 3", 7.),
        ("sqr(-3)", 9.),
        ("sqrt(-16)", 4.),
        ("pow(2, 10)", 1024.),
        ("sigmoid(0, 1)", 0.5),
        ("sin(0.5)", 0.5f64.sin()),
        ("atan2(1, 2)", 1f64.atan2(2.)),
        ("log10(1000)", 3.),
        ("sign(-4)", -1.),
        ("min(3, max(1, 2))", 2.),
        ("above(2, 1) + below(2, 1) * 10 + equal(3, 3) * 100", 101.),
        ("bnot(0) + band(1, 0) * 10 + bor(1, 0) * 100", 101.),
        ("if(above(1, 2), 5, 6)", 6.),
        ("int(3.9)", 3.),
        ("$PI", std::f64::consts::PI),
        (".5 + 1.", 1.5),
        ("1 /* one */ + 1 // two", 2.),
        ("undefined_name", 0.),
        ("exec2(q2 = 4, q2 + 1)", 5.),
        ("time + frame + bass", 1.),
    ] {
        let got = answer(Tongue::Eel, &format!("q1 = {text}\n;"));
        assert!(near(got, right), "{text}: {got}, not {right}")
    }
    for (text, right) in [
        ("x = 3; X += 4; q1 = x", 7.),
        ("megabuf(5) = 8; q1 = megabuf(5) + megabuf(6)", 8.),
        ("gmegabuf(5) = 8; gmegabuf(5) *= 2; q1 = gmegabuf(5)", 16.),
        ("loop(10, q1 = q1 + 1)", 10.),
        ("n = 5; while(q1 = q1 + 2; n = n - 1; n > 0)", 10.),
        ("reg07 = 3; q1 = reg07", 3.),
        ("if(0, q1 = 1, q1 = 2)", 2.),
        ("q1 = 1;;; ; q1 = q1 + 1;", 2.),
        ("q1 = 1; 0 && (q1 = 5); 1 || (q1 = 6)", 1.),
    ] {
        let got = answer(Tongue::Eel, text);
        assert!(near(got, right), "{text}: {got}, not {right}")
    }
}
#[test]
fn converted_programs_give_the_right_numbers() {
    for (text, right) in [
        ("a.q1=1+2*3;", 7.),
        ("a.q1=div(1,0)+mod(7,0)+mod(7,4);", 3.),
        ("a.q1=.00001<Math.abs(above(2,1))?5:6;", 5.),
        ("a.q1=.00001<Math.abs(0)?5:.00001<Math.abs(1)?7:8;", 7.),
        ("a.q1=Math.floor(-1.5)+Math.max(1,2)+pow(2,3)+sqrt(-9)+sqr(3);", 20.),
        ("a.q1=1;a.q1+=2;a.q1*=3;a.q1-=1;a.q1/=4;", 2.),
        ("a.megabuf[3]=4;a.q1=a.megabuf[3]+a.megabuf[4];", 4.),
        ("a.n=0;do{a.n+=1;a.q1=a.n;var b=1}while(a.n<6);", 6.),
        ("for(var i=0;i<5;i++)a.q1+=i;", 10.),
        ("a.x1=2;a.q1=a.x1+(a.x1=5)+a.x1;", 12.),
        ("a[\"q1\"]=3;", 3.),
        ("if(1<2){a.q1=4}else{a.q1=5}", 4.),
        ("a.q1=a.never;", 0.),
        ("a.q1=true+true*2+false;", 3.),
    ] {
        let got = answer(Tongue::Js, text);
        assert!(near(got, right), "{text}: {got}, not {right}")
    }
}
#[test]
fn values_live_as_long_as_they_should() {
    let text = |s: &str| s.to_owned();
    let wave = |frame: &str, point: &str| {
        let mut values = starts(Wave::ALL);
        values[Wave::enabled as usize] = 1.;
        values[Wave::samples as usize] = 4.;
        values[Wave::usedots as usize] = 1.;
        Piece { values, init: text("t1 = 2;"), frame: text(frame), point: text(point) }
    };
    let mut shape = starts(Shape::ALL);
    shape[Shape::enabled as usize] = 1.;
    shape[Shape::num_inst as usize] = 3.;
    let p = Preset {
        tongue: Tongue::Eel,
        // q2 is set at the beginning, q3 only in the pictures: it is forgotten each time.
        init: text("q2 = 5; mine = 10; reg20 = 1;"),
        frame: text("q1 = q2; q2 = q2 + 1; q3 = q3 + 1; mine = mine + 1; q4 = mine; zoom = zoom + 0.5; q5 = zoom; reg20 = reg20 + 1; q6 = reg20;"),
        // What a point changes in a q isn't seen by the next picture.
        pixel: text("q1 = 77;"),
        waves: vec![
            wave("t1 = t1 + 1; t2 = t1; r = q4; reg30 = 9;", "x = t2; t2 = t2 + 1; y = r;"),
            wave("", "x = t1; y = reg30; "),
        ],
        shapes: vec![Piece { values: shape, frame: text("own = own + 1; t1 = t1 + 1; x = instance; y = t1; r = own; g = q2; g2 = g2 + 0.25;"), ..Default::default() }],
        ..Default::default()
    };
    roomy(move || {
        let now = moment(Size { w: 100, h: 100 });
        let mut run = Running::new(&p, &now, 1).unwrap();
        let mut sound = Sound::default();
        sound.hear(&sound::made_up(0), 48000, 30., 0);
        for round in 1..4 {
            run.frame(&now);
            let q: Vec<f64> = run.seen[QS..QS + 6].to_vec();
            // (the first round ran once while the preset was read)
            let n = round as f64;
            assert_eq!(q, [5., 6., 1., 11. + n, 1.5, 2. + n], "round {round}");
            run.mesh(&now, &mut vec![]);
            let lines = run.waves(&now, &sound, 1.);
            let place = |v: [f32; 2]| [(v[0] + 1.) / 2., (1. - v[1]) / 2.];
            // t1 begins at 2 each time; t2 goes on from point to point.
            let xs: Vec<f32> = lines[0].at.iter().map(|v| place(*v)[0]).collect();
            assert_eq!(xs, [3., 4., 5., 6.]);
            assert_eq!(place(lines[0].at[0])[1], q[3] as f32);
            // ... and another wave has its own t, but the same reg.
            assert_eq!(place(lines[1].at[0]), [2., 9.]);
            let mut forms = vec![];
            run.shapes(&now, 1., |f| forms.push(f));
            assert_eq!(forms.len(), 3);
            for (i, f) in forms.iter().enumerate() {
                assert_eq!(place(f.middle), [i as f32, 1. + i as f32], "t goes on, x is the instance");
                assert_eq!(f.inner[0], ((round - 1) * 3 + i + 1) as f32, "own names stay for good");
                assert_eq!(f.inner[1], 6.);
                assert_eq!(f.outer[1], 1.25, "values begin anew")
            }
        }
    })
}
#[test]
fn endless_loops_and_huge_numbers_end() {
    let begin = Instant::now();
    for text in [
        "while(1)",
        "loop(1e30, loop(1e30, q1 = q1 + 1))",
        "while(megabuf(q1) = rand(10); q1 = q1 + 1; 1)",
        "memset(0, 1, 1e30); loop(1e9, memcpy(0, 100, 1e9))",
        "megabuf(1e30) = 1; megabuf(-5) = 2; gmegabuf(0/0) = 1; q1 = megabuf(-5);",
        "loop(1e9, megabuf(rand(8000000)) = 1)",
        "q1 = 1e300 * 1e300 * 1e300; q1 = q1 - q1; q1 = int(q1) | 5; q1 = 1e300 % 1e-300; q1 = int(1e300) & 7;",
        "q1 = rand(-5) + rand(1e300) + rand(0) + (-7 % -1) + ((-9e18) % (-1));",
        "zoom = 1e300; rot = 1e300; warp = -1e300; sx = 0; sy = 0/0; cx = 1e38; zoomexp = 1e10; wave_mode = 1e30; wave_a = 1e30; mv_x = 1e30; mv_y = 1e30; mv_a = 1; ob_size = 1e30; ib_size = -1e30; ob_a = 1; decay = 1e30; echo_zoom = 0; gamma = 1e30; b1n = 1e30; b1x = -1e30;",
    ] {
        let p = Preset { tongue: Tongue::Eel, frame: text.into(), ..Default::default() };
        roomy(move || {
            let mut run = match Running::new(&p, &moment(SMALL), 1) {
                Ok(run) => run,
                Err(_) => return,
            };
            let sound = Sound::default();
            for _ in 0..3 {
                run.frame(&moment(SMALL));
                run.mesh(&moment(SMALL), &mut vec![]);
                run.waves(&moment(SMALL), &sound, 1.);
            }
            assert!(run.cells_size() <= 64 << 20)
        })
    }
    let p = Preset { tongue: Tongue::Js, init: "while(true){while(true){a.x1+=1}}".into(), ..Default::default() };
    assert!(roomy(move || Running::new(&p, &moment(SMALL), 1).is_err()), "it never begins");
    assert!(begin.elapsed().as_secs() < 30, "{:?}", begin.elapsed())
}
#[test]
fn broken_programs_are_refused_not_a_crash() {
    let deep = |a: &str, b: &str, n: usize| format!("a.q1={}1{};", a.repeat(n), b.repeat(n));
    for n in [300, 5000, 200_000] {
        assert!(refused(Tongue::Js, deep("(", ")", n)));
        assert!(refused(Tongue::Eel, deep("(", ")", n).replace("a.", "")));
        // (these may be read or not, but have to come to an end)
        refused(Tongue::Js, deep("-", "", n));
        refused(Tongue::Js, deep("1+", "", n));
        refused(Tongue::Js, deep("Math.sin(", ")", n));
        refused(Tongue::Eel, deep("!", "", n).replace("a.", ""));
        refused(Tongue::Eel, deep("1+", "", n).replace("a.", ""));
        refused(Tongue::Eel, format!("q1 = {}1{};", "if(1,2,".repeat(n), ")".repeat(n)));
        refused(Tongue::Js, format!("a.q1={}1;", "a.q2=".repeat(n)));
        refused(Tongue::Js, format!("a.q1={}1;", "1?2:".repeat(n)));
        refused(Tongue::Js, "if(1){".repeat(n));
    }
    for bad in ["a.q1=;", "a.q1=(1;", "a.q1=1+;", "document.x=1;", "a.q1=eval(\"1\");", "a.q1=\"", "fetch(1);", "a.q1=function(){};", "}", "for(", "a.constructor.x=1;"] {
        assert!(refused(Tongue::Js, bad.into()), "{bad}")
    }
    for bad in ["q1 = (1", "q1 = nothing_like_it(2)", "q1 = sin(", "= 5", "q1 = 1 2", "\u{1F980}", "if(1)", "1 = 2"] {
        assert!(refused(Tongue::Eel, bad.into()), "{bad}")
    }
    // Every beginning of a program, as in a file that was cut off.
    let whole = "a.q1=.00001<Math.abs(above(a.bass,1))?Math.sin(2.5E-1)*a[\"q2\"]:mod(7,3);for(var i=0;i<3;i++){a.megabuf[i]+=1}";
    let own = "q1 = if(above(bass,1.2), sin(.5)*$PI, 7%3); /* x */ megabuf(3) += loop(3, q2 = q2 + 1); // end";
    roomy(move || {
        for (tongue, text) in [(Tongue::Js, whole), (Tongue::Eel, own)] {
            for end in 0..=text.len() {
                let p = Preset { tongue, frame: text[..end].into(), ..Default::default() };
                let all = Running::new(&p, &moment(SMALL), 1).is_ok();
                assert!(all || end < text.len())
            }
        }
    })
}
#[test]
fn broken_files_are_refused_not_a_crash() {
    for bad in ["", "{", "[]", "{}", "null", "{\"baseVals\": 3}", "\u{0}\u{1}"] {
        assert!(from_json(bad).is_err(), "{bad}")
    }
    assert!(from_json(&"[".repeat(200_000)).is_err());
    // (parts of another kind count as missing)
    let odd = from_json(r#"{"baseVals": {"zoom": "x", "rot": null}, "shapes": 5, "waves": [1, {}, {}, {}, {}, {}], "warp": []}"#).unwrap();
    assert_eq!((odd.shapes.len(), odd.waves.len(), odd.warp.as_str()), (0, 4, ""))
}
/// How bright a picture is on the whole, from 0 to 255.
fn light(picture: &[u8]) -> f64 {
    picture.chunks(4).map(|p| p[..3].iter().map(|v| *v as f64).sum::<f64>() / 3.).sum::<f64>() / (picture.len() / 4) as f64
}
/// All of one colour, whatever was there before.
fn plain(color: &str) -> Preset {
    Preset { comp: format!("shader_body {{ ret = vec3({color}); }}"), ..Default::default() }
}
fn ready(p: Preset, size: Size) -> Ready {
    roomy(move || Ready::new(p, moment(size), 3)).unwrap()
}
#[test]
fn a_preset_without_shaders_is_drawn_in_all_sizes() {
    drawing(|gl| {
        let plain = Preset {
            tongue: Tongue::Eel,
            frame: "wave_r = 1; wave_g = 0.5; wave_mode = frame % 8; ob_a = 1; ob_r = 1; ib_a = 0.5; ib_g = 1; mv_a = 1; zoom = 1.02;".into(),
            pixel: "rot = 0.1 * rad;".into(),
            ..Default::default()
        };
        let sizes = [(1, 1), (640, 400), (3840, 2160), (1, 700), (700, 1), (333, 777)];
        let mut stage = Stage::new(gl.clone(), Size { w: 1, h: 1 }, 7).unwrap();
        for (w, h) in sizes {
            let size = Size { w, h };
            stage.resize(size).unwrap();
            assert_eq!((stage.size().w, stage.size().h), (w, h));
            assert_eq!(stage.show(ready(plain.clone(), size), 0.), Vec::<String>::new());
            for i in 0..12 {
                stage.step(&sound::made_up(i), 48000, 1. / 30.)
            }
            assert_eq!(stage.error(), 0, "{w} x {h}");
            let picture = stage.picture_now();
            assert_eq!(picture.len(), (w * h * 4) as usize);
            assert!(light(&picture) > 1., "{w} x {h} is black")
        }
        // Smaller and larger while it runs, too, and in the middle of a change.
        stage.show(ready(plain, Size { w: 333, h: 777 }), 1.);
        for (i, (w, h)) in sizes.into_iter().enumerate() {
            stage.resize(Size { w, h }).unwrap();
            stage.step(&sound::made_up(i as u64), 48000, 0.05);
            assert_eq!(stage.error(), 0)
        }
        stage.free()
    })
}
#[test]
fn a_change_begins_with_the_old_one_and_ends_with_the_new_one() {
    drawing(|gl| {
        let size = Size { w: 160, h: 100 };
        for seed in 0..6 {
            let mut stage = Stage::new(gl.clone(), size, seed).unwrap();
            let quiet = [0.; 2048];
            stage.show(ready(plain("1., 0., 0."), size), 0.);
            stage.step(&quiet, 48000, 0.1);
            stage.show(ready(plain("0., 0., 1."), size), 2.7);
            let mut blue = vec![];
            for _ in 0..30 {
                stage.step(&quiet, 48000, 0.1);
                let picture = stage.picture_now();
                let sum = |k: usize| picture.chunks(4).map(|p| p[k] as f64).sum::<f64>() / (160. * 100. * 255.);
                blue.push(sum(2));
                assert!((sum(0) + sum(2) - 1.).abs() < 0.02, "no holes: {} + {}", sum(0), sum(2))
            }
            assert!(blue[0] < 0.2, "{blue:?}");
            assert!((0.1..0.9).contains(&blue[13]), "{blue:?}");
            assert_eq!(blue[29], 1.);
            assert!(blue.windows(2).all(|w| w[1] >= w[0] - 0.01), "{blue:?}");
            assert!(!stage.changing());
            stage.free()
        }
    })
}
#[test]
fn a_broken_shader_gives_way_to_the_standard_one() {
    drawing(|gl| {
        let size = Size { w: 160, h: 100 };
        let mut stage = Stage::new(gl.clone(), size, 1).unwrap();
        let wave = "a.wave_a=1;a.wave_mode=6;a.mv_a=0;";
        for bad in ["shader_body { ret = nothing; }", "shader_body {", "}}}}", "shader_body { while (true) ret; }", "#error", "\u{1F980}"] {
            let p = Preset { frame: wave.into(), warp: bad.into(), comp: bad.into(), ..Default::default() };
            let wrong = stage.show(ready(p, size), 0.);
            assert_eq!(wrong.len(), 2, "{bad}: {wrong:?}");
            for i in 0..5 {
                stage.step(&sound::made_up(i), 48000, 1. / 30.)
            }
            assert_eq!(stage.error(), 0);
            assert!(light(&stage.picture_now()) > 0.2, "{bad}")
        }
        // An endless one ends by itself.
        let p = Preset { comp: "shader_body { while (true) { ret += 0.001; } }".into(), ..Default::default() };
        assert_eq!(stage.show(ready(p, size), 0.), Vec::<String>::new());
        stage.step(&sound::made_up(0), 48000, 1. / 30.);
        assert!(light(&stage.picture_now()) > 200.);
        stage.free()
    })
}
/// What one dot in the middle shows for a shader in HLSL. `head` stands before it.
fn shown(stage: &mut Stage, head: &str, body: &str) -> Result<[u8; 3], String> {
    let text = format!("{head}\nshader_body\n{{\n{body}\n}}");
    let comp = hlsl::translate(shader::Kind::Comp, &text)?;
    let p = Preset { comp, ..Default::default() };
    let wrong = stage.show(Ready::new(p, moment(SMALL), 1)?, 0.);
    if !wrong.is_empty() {
        return Err(wrong.join("\n"));
    }
    stage.step(&sound::made_up(0), 48000, 1. / 30.);
    let at = (SMALL.w * SMALL.h / 2 + SMALL.w / 2) as usize * 4;
    let picture = stage.picture_now();
    Ok(picture[at..at + 3].try_into().unwrap())
}
#[test]
fn direct3ds_shaders_mean_the_same_in_opengl() {
    drawing(|gl| {
        let mut stage = Stage::new(gl.clone(), SMALL, 7).unwrap();
        let mut all_right = true;
        for (head, body, right) in [
            // Numbers become what is needed
            ("", "ret = 0.4;", [0.4; 3]),
            ("", "ret = float4(0.2, 0.4, 0.6, 0.8);", [0.2, 0.4, 0.6]),
            ("", "ret = 1/2; ret.y = 1/2.0; ret.z = .5f;", [0., 0.5, 0.5]),
            ("", "float a = float3(0.3, 0.6, 0.9); ret = a;", [0.3; 3]),
            ("", "float2 a = float4(0.3, 0.6, 0.9, 1); ret = 0; ret.xy = a + float3(0.1, 0.1, 5);", [0.4, 0.7, 0.]),
            ("", "int i = 2.9; ret = i * 0.25;", [0.5; 3]),
            ("", "bool b = 3; ret = b * 0.5; ret.x += true;", [1., 0.5, 0.5]),
            ("", "ret = (float3)0.2 + 0.2.xxx + 1.xxx * 0.1;", [0.5; 3]),
            ("", "ret = float3(0.1, float2(0.2, 0.3)); ret.rb = ret.br;", [0.3, 0.2, 0.1]),
            ("", "ret = float3(0.6, 0.6, 0.6) - 0.1; ret /= 2; ret.x *= 2;", [0.5, 0.25, 0.25]),
            ("", "ret = 0x10 / 32.0;", [0.5; 3]),
            ("", "ret = 7 % 4 * 0.25; ret.y = 0.9 % 0.4; ret.z = fmod(-0.9, 0.4) + 0.5;", [0.75, 0.1, 0.4]),
            ("", "ret = 5e-1; ret.x = 1.0h*0.5;", [0.5; 3]),
            // Choices
            ("", "ret = float3(0.1, 0.5, 0.9) > 0.4 ? float3(0.2, 0.3, 0.4) : 1;", [1., 0.3, 0.4]),
            ("", "ret = (time < 100 && !(bass < -1)) ? 0.4 : 0.8;", [0.4; 3]),
            ("", "ret = float3(1, 0, 1) && float3(1, 1, 0); ret *= 0.5;", [0.5, 0., 0.]),
            ("", "ret = 0.2; if (1) ret.x = 0.4; else ret.y = 1; if (ret.x == 5) { ret = 1; }", [0.4, 0.2, 0.2]),
            ("", "ret = (float3(1, 2, 3) == 2) * 0.5;", [0., 0.5, 0.]),
            ("", "ret = any(float3(0, 0, 1)) * 0.5 + all(float2(1, 0));", [0.5; 3]),
            // Loops; `i` is still there after them
            ("", "ret = 0; for (int i = 0; i < 4; i++) ret += 0.1; ret.x = i * 0.1; for (int i = 0; i < 2; i++) { ret.y += 0.1; }", [0.4, 0.6, 0.4]),
            ("", "int n = 0; [loop] while (n < 5) { n++; if (n == 3) break; } ret = n * 0.2;", [0.6; 3]),
            ("", "int n = 0; do n += 2; while (n < 5); ret = n * 0.1;", [0.6; 3]),
            // Names of its own, also those that GLSL needs itself
            ("float mix = 0.3; static const float3 input = {0.1, 0.2, 0.3};", "float fract = 0.1; ret = input + mix + fract;", [0.5, 0.6, 0.7]),
            ("float later;", "later = 0.5; ret = later; uv = 0; ret.x = uv.x; rad = 1; ret.y = rad;", [0., 1., 0.5]),
            ("float a__b;", "float __c = 0.2; a__b = 0.1; ret = a__b + __c;", [0.3; 3]),
            ("", "float x = 0.1; { float x = 0.7; ret = x; } ret.x = x;", [0.1, 0.7, 0.7]),
            // Lists
            ("static const int N = 3; static float w[N] = {0.1, 0.2, 0.3};", "ret = 0; for (int i = 0; i < N; i++) ret += w[i];", [0.6; 3]),
            ("", "float2 p[2] = { {0.1, 0.2}, float2(0.3, 0.4) }; ret = p[1].y; ret.x = p[0].x;", [0.1, 0.4, 0.4]),
            ("", "float p[2]; p[1] = 0.4; ret = p[1] + p[0]; ret[2] = 0.8;", [0.4, 0.4, 0.8]),
            // Functions
            (
                "float2 turn(float2 p, float a) { return float2(p.x * a, p.y); }\nfloat one() { return 0.5; }\nvoid two(in float a, out float b, inout float c) { b = a; c += a; }",
                "float b, c = 0.1; two(0.3, b, c); ret = float3(b, c, one()); ret.x = turn(float3(0.2, 0.3, 0.4), 2);",
                [0.4, 0.4, 0.5],
            ),
            (
                "float f(float a) { return 0.2; } float f(float3 a) { return 0.8; } float3 f(float a, float b) { return b; }",
                "ret = f(1.0); ret.y = f(ret); ret.z = f(1, 0.4);",
                [0.2, 0.8, 0.4],
            ),
            ("float3 see(sampler2D s, float2 p) { return tex2D(s, p) * 0 + 0.5; }", "ret = see(sampler_main, uv);", [0.5; 3]),
            // Matrices: rows come first
            ("", "float2x2 m = float2x2(0.1, 0.2, 0.3, 0.4); ret = 0; ret.xy = mul(m, float2(1, 2));", [0.5, 1., 0.]),
            ("", "float2x2 m = {0.1, 0.2, 0.3, 0.4}; ret = 0; ret.xy = mul(float2(1, 2), m);", [0.7, 1., 0.]),
            ("", "float2x2 m = float2x2(0.1, 0.2, 0.3, 0.4); ret = float3(m[1].x, m._m01, m._22);", [0.3, 0.2, 0.4]),
            ("", "float2x3 m = float2x3(0.1, 0.2, 0.3, 0.4, 0.5, 0.6); ret = mul(float2(0, 1), m); ret.x = mul(m, float3(1, 0, 1)).y;", [1., 0.5, 0.6]),
            ("", "float2x2 a = {1, 2, 3, 4}, b = {0, 1, 1, 0}; ret = 0; ret.xy = mul(a, b)[0] * 0.3; ret.z = transpose(a)._12 * 0.1;", [0.6, 0.3, 0.3]),
            ("", "ret = abs(length(mul(float3(1, 0, 0), (float3x3)rot_s1))) * 0.5; ret.y += mul(float4(0, 0, 0, 0), rot_rand4).x + rot_d2[0][0] * 0 + rot_uf3[1].y * 0;", [0.5; 3]),
            // Functions GLSL calls differently
            ("", "ret = float3(saturate(3), frac(1.25), lerp(0.2, 0.4, 0.5));", [1., 0.25, 0.3]),
            ("", "ret = float3(pow(-0.5, 2), sqrt(-0.25), atan2(1, 1) / M_PI);", [0.25, 0.5, 0.25]),
            ("", "ret = float3(rsqrt(4), log10(10) * 0.5, step(0.5, 0.6));", [0.5, 0.5, 1.]),
            ("", "float s, c; sincos(0, s, c); ret = float3(s, c, lum(float3(1, 1, 0)));", [0., 1., 0.81]),
            ("", "ret = dot(float4(1, 1, 1, 1), float3(0.1, 0.2, 0.3)); ret.y = cross(float3(1, 0, 0), float3(0, 1, 0)).z; ret.z = max(0.1, float3(0.7, 1, 1)).x;", [0.6, 1., 0.7]),
            ("", "ret = clamp(float3(-1, 0.5, 2), 0, 0.8); ret.x = smoothstep(0, 1, 0.5) + min(1, 2) * 0.25;", [0.75, 0.5, 0.8]),
            // #define
            ("#define TWICE(a, b) ((a) * 2 + (b))\n#define HALF 0.5\n#define X TWICE(HALF, \\\n 0) * 0.3", "ret = TWICE(0.1, TWICE(0.1, 0)); ret.x = X; // the end", [0.3, 0.4, 0.4]),
            ("#define A 1\n#if A\n#define B 0.5\n#else\n#define B 0.9\n#endif\n#ifdef NOT\nnonsense\n#elif defined(A)\nfloat c = 0.2;\n#endif", "ret = B; ret.x = c; /* no\n#define C */", [0.2, 0.5, 0.5]),
            ("#define sat2 saturate\n#define look GetPixel", "ret = sat2(2) * 0.5 + look(uv) * 0;", [0.5; 3]),
            // Pictures
            (
                "sampler sampler_pw_noise_lq;\nsampler2D sampler_FC_main;\nsampler sampler_myown = sampler_state { AddressU = WRAP; };\nfloat4 texsize_myown;",
                "ret = tex2D(sampler_pw_noise_lq, uv) * 0 + tex2d(sampler_FC_main, uv.xyxy) * 0 + tex2Dlod(sampler_myown, float4(uv, 0, 0)) * 0 + texsize_myown.x / 512 + tex3D(sampler_noisevol_hq, float3(uv, time)) * 0 + tex2Dbias(sampler_wf_noise_mq, float4(uv, 0, 1)).xyz * 0;",
                [0.5; 3],
            ),
            ("", "ret = (GetBlur1(uv) + GetBlur2(uv) + GetBlur3(uv) + GetMain(uv)) * 0 + 0.5;", [0.5; 3]),
            // What MilkDrop tells
            ("", "ret = (q1 + _qa.x + _qh.w + slow_roam_cos.x + roam_sin.y + rand_frame.x + rand_preset.w + aspect.x + texsize.z + hue_shader.x + vol_att + progress + mip_xy + ang + uv_orig.x) * 0 + 0.5;", [0.5; 3]),
        ] {
            match shown(&mut stage, head, body) {
                Err(e) => {
                    eprintln!("{head} | {body}: {e}");
                    all_right = false
                }
                Ok(got) => {
                    if (0..3).any(|i| (got[i] as f64 - right[i] * 255.).abs() > 2.) {
                        eprintln!("{head} | {body}: {:?}, not {right:?}", got.map(|c| c as f64 / 255.));
                        all_right = false
                    }
                }
            }
        }
        assert_eq!(stage.error(), 0);
        stage.free();
        assert!(all_right, "see above")
    })
}
#[test]
fn broken_shaders_are_refused() {
    let made = |text: String| roomy(move || hlsl::translate(shader::Kind::Warp, &text));
    for text in [
        "", "ret = 1;", "shader_body", "shader_body {", "shader_body { ret = ; }", "shader_body { ret = nothing; }",
        "shader_body { ret = nothing(1); }", "shader_body { ret = float2(1, 2); }", "shader_body { float3 a = float2(1, 2).xyz; }",
        "shader_body { return; }", "shader_body { float a[q1]; }", "shader_body { ret = uv.q; }", "shader_body { if (1 { } }",
        "struct A { float b; }; shader_body { }", "shader_body { float a[100000]; }", "#define A(x x\nshader_body { }",
        "#if\nshader_body { }", "#endif\nshader_body { }", "shader_body { ret = \u{e4}; }", "shader_body { ret = float3(1, 2, 3, 4); }",
        "shader_body { ret = tex2D(uv, uv); }", "shader_body { ret = mul(float2x3(1, 2, 3, 4, 5, 6), float2x2(1, 2, 3, 4)); }",
    ] {
        assert!(made(text.into()).is_err(), "{text}")
    }
    // Neither do very deep or very long ones hurt.
    let around = |s: &str| format!("shader_body {{ {s} }}");
    assert!(made(around(&format!("ret = {}1{};", "(".repeat(100_000), ")".repeat(100_000)))).is_err());
    assert!(made(around(&"{".repeat(100_000))).is_err());
    assert!(made(around(&format!("ret = {}1;", "-".repeat(100_000)))).is_err());
    assert!(made(around(&format!("ret = {}1;", "1 + ".repeat(200_000)))).is_err());
    let bomb: String = (1..60).map(|i| format!("#define a{i} a{} a{}\n", i - 1, i - 1)).collect();
    assert!(made(format!("{bomb}shader_body {{ ret = a59; }}")).is_err());
    let twice: String = (0..90).map(|_| "sincos(uv.x, ret.x, ret.y); ").collect();
    assert!(made(around(&twice)).is_ok());
    assert!(made(around("ret = -(-0x7fffffffffffffff - 1);")).is_ok());
    assert!(made("#define a a + b\n#define b a\nfloat a = 1, b;\nshader_body { }".into()).is_err());
}
const FIRST: &str = "[preset00]\r\nfRating=3.0\r\nfGammaAdj=1.5\r\nfDecay=0.9\r\nfVideoEchoZoom=1.2\r\nnWaveMode=6\r\nbAdditiveWaves=1\r\nbTexWrap=0\r\nzoom=1.01abc\r\nwave_r=0.25\r\nnMotionVectorsX=7\r\nfShader=0.5\r\n\
wavecode_1_enabled=1\r\nwavecode_1_samples=100\r\nwavecode_1_bAdditive=1\r\nwavecode_1_bDrawThick=1\r\nwavecode_1_g=0.5\r\nwave_1_init1=t1 = 3;\r\nwave_1_per_frame1=t2 = t1 + 1;\r\nwave_1_per_point1=x = sample;\r\nwave_1_per_point2=y = 0.5 + value1;\r\n\
shapecode_0_enabled=1\r\nshapecode_0_sides=5\r\nshapecode_0_thickOutline=1\r\nshapecode_0_num_inst=3\r\nshapecode_0_a2=0.5\r\nshape_0_init1=t1 = 1;\r\nshape_0_per_frame1=ang = time; thick = 0;\r\n\
per_frame_init_1=q2 = 5;\r\nper_frame_2=q1 = q1 + q2; // caf\u{e9}\r\nper_frame_1=q1 = 1; gamma = 1.75; wave_additive = 0;\r\nper_frame_10=q1 = q1 * 10;\r\nper_pixel_1=zoom = zoom + rad*0.1;\r\n";
#[test]
fn files_of_the_first_milkdrop_are_read() {
    let old = FIRST.chars().map(|c| c as u8).collect::<Vec<_>>();
    let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain(FIRST.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let marked = [b"\xef\xbb\xbf", FIRST.as_bytes()].concat();
    for bytes in [FIRST.as_bytes(), &old, &utf16, &marked] {
        let (p, left_out) = milk::read(bytes).unwrap();
        assert!(left_out.is_empty() && p.warp.is_empty() && p.comp.is_empty());
        use names::Main as M;
        for (value, right) in [
            (M::gammaadj, 1.5), (M::decay, 0.9), (M::echo_zoom, 1.2), (M::wave_mode, 6.), (M::additivewave, 1.),
            (M::wrap, 0.), (M::zoom, 1.01), (M::wave_r, 0.25), (M::mv_x, 7.), (M::fshader, 0.5), (M::mv_a, 0.),
            // What the file doesn't say
            (M::wave_a, 0.8), (M::warp, 1.), (M::mv_l, 0.9),
        ] {
            assert_eq!(p.values[value as usize], right, "{value:?}")
        }
        let (w, s) = (&p.waves[1], &p.shapes[0]);
        assert_eq!((p.waves.len(), p.shapes.len()), (4, 4));
        assert_eq!([Wave::samples, Wave::additive, Wave::thick, Wave::g].map(|n| w.values[n as usize]), [100., 1., 1., 0.5]);
        assert_eq!([Shape::sides, Shape::thickoutline, Shape::num_inst, Shape::a2].map(|n| s.values[n as usize]), [5., 1., 3., 0.5]);
        assert_eq!(w.point, "x = sample;\ny = 0.5 + value1;");
        // In the order of the numbers, not of the lines; and `gamma` is what it says.
        let seen = roomy(move || {
            let mut run = Running::new(&p, &moment(SMALL), 1).unwrap();
            run.frame(&moment(SMALL));
            (run.seen[QS], run.seen[M::gammaadj], run.seen[M::additivewave])
        });
        assert_eq!(seen, (60., 1.75, 0.))
    }
    for bad in ["", "hello", "zoom=1", "[playlist]\nFile1=a.mp3\nTitle1=b=c"] {
        assert!(milk::read(bad.as_bytes()).is_err(), "{bad}")
    }
    assert!(milk::read(&vec![b' '; milk::LARGEST + 1]).is_err());
}
#[test]
fn milk_files_show_something_even_with_broken_parts() {
    drawing(|gl| {
        let size = Size { w: 160, h: 120 };
        let mut stage = Stage::new(gl.clone(), size, 7).unwrap();
        let second = "MILKDROP_PRESET_VERSION=201\nPSVERSION=3\nPSVERSION_WARP=3\nPSVERSION_COMP=3\n[preset00]\nfDecay=0.98\nnWaveMode=2\nfWaveAlpha=3\nzoom=1.0\n";
        let warp = "warp_1=`shader_body\nwarp_2=`{\nwarp_3=`    // sample previous frame\nwarp_4=`    ret = tex2D( sampler_main, uv ).xyz;\nwarp_5=`    ret *= 0.98;\nwarp_6=`}\n";
        let comp = "comp_1=`shader_body\ncomp_2=`{\ncomp_3=`    ret = GetPixel(uv) + float3(0, 0.3, 0);\ncomp_4=`}\n";
        let green = |p: &[u8]| p.chunks(4).all(|c| c[1] >= 75);
        for (text, broken, is_green) in [
            (FIRST.to_owned(), 0, false),
            (format!("{second}{warp}{comp}"), 0, true),
            // A broken shader: the usual one instead. A broken program: none.
            (format!("{second}{warp}{}", comp.replace("GetPixel(uv)", "GetPixel(uv")), 1, false),
            (format!("{second}{}{comp}", warp.replace("sampler_main", "uv")), 1, true),
            (format!("{second}{warp}{comp}per_frame_1=zoom = (1 +;\nper_pixel_1=rot = 0.1;\n"), 0, true),
            // One that is told to be none
            (format!("{}{warp}{comp}", second.replace("COMP=3", "COMP=0")), 0, false),
        ] {
            let (p, left_out) = milk::read(text.as_bytes()).unwrap();
            assert_eq!(left_out.len(), broken, "{left_out:?}");
            stage.wipe();
            assert_eq!(stage.show(Ready::new(p, moment(size), 1).unwrap(), 0.), Vec::<String>::new());
            for i in 0..8 {
                stage.step(&sound::made_up(i), 48000, 1. / 30.)
            }
            let picture = stage.picture_now();
            assert!(light(&picture) > 0.2, "{text}");
            assert_eq!(green(&picture), is_green, "{text}")
        }
        assert_eq!(stage.error(), 0);
        stage.free()
    })
}
#[test]
fn every_preset_in_the_program_shows_something() {
    drawing(|gl| {
        // (one draws from a border that a very small picture has no room for)
        let size = Size { w: 480, h: 360 };
        let mut stage = Stage::new(gl.clone(), size, 7).unwrap();
        for id in list::all(&[]) {
            stage.wipe();
            let ready = Ready::new(list::read(&id).unwrap(), moment(size), 1).unwrap();
            assert_eq!(stage.show(ready, 0.), Vec::<String>::new(), "{id}");
            let mut most = 0f64;
            for i in 0..40 {
                stage.step(&sound::made_up(i), 48000, 1. / 30.);
                if i % 10 == 9 {
                    most = most.max(light(&stage.picture_now()))
                }
            }
            assert!(most > 1., "{id} stays dark: {most}")
        }
        assert_eq!(stage.error(), 0);
        stage.free()
    })
}
/// One of Butterchurn's shaders, which are in GLSL, as somebody would write it in HLSL. None: it
/// has something that can't be turned back word by word.
fn as_hlsl(text: &str) -> Option<String> {
    if text.is_empty() || text.contains("mat") && regex::Regex::new(r"\bmat[234]").unwrap().is_match(text) {
        return (text.is_empty()).then(String::new);
    }
    let mut text = regex::Regex::new(r"uniform sampler[23]D \w+;").unwrap().replace_all(text, "").into_owned();
    for (from, to) in [
        (r"\bvec([234])\b", "float$1"), (r"\bivec([234])\b", "int$1"), (r"\bbvec([234])\b", "bool$1"),
        (r"\bmix\b", "lerp"), (r"\bfract\b", "frac"), (r"\binversesqrt\b", "rsqrt"), (r"\bmod\b", "fmod"),
        (r"\btexture *\( *sampler_noisevol", "tex3D(sampler_noisevol"), (r"\btexture(2D)? *\(", "tex2D("),
        (r"\bdFdx\b", "ddx"), (r"\bdFdy\b", "ddy"), (r"\batan *\(([^,()]*),", "atan2($1,"),
    ] {
        text = regex::Regex::new(from).unwrap().replace_all(&text, to).into_owned()
    }
    Some(text)
}
/// Draws every preset of Butterchurn's collection for 60 pictures and writes down how it went,
/// with small pictures of all, to target/milk.
/// SORANIX_MILK_EVERY=20 takes only each 20th, SORANIX_MILK_FROM says with which to begin,
/// SORANIX_MILK_ONLY="name|name" takes only those, SORANIX_MILK_FRAMES draws more pictures.
#[test]
#[ignore = "needs Butterchurn's presets; takes minutes"]
fn the_whole_collection() {
    let mut files: Vec<PathBuf> = std::fs::read_dir(collection()).unwrap().map(|f| f.unwrap().path()).collect();
    let only = std::env::var("SORANIX_MILK_ONLY").unwrap_or_default();
    files.retain(|f| {
        let name = f.file_stem().unwrap().to_string_lossy();
        f.extension().is_some_and(|e| e == "json") && (only.is_empty() || only.split('|').any(|o| o == name))
    });
    files.sort();
    let (every, from) = (setting("SORANIX_MILK_EVERY", 1), setting("SORANIX_MILK_FROM", 0));
    let files: Vec<_> = files.into_iter().skip(from).step_by(every).collect();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/milk");
    std::fs::create_dir_all(&out).unwrap();
    drawing(move |gl| {
        const SMALL: (u32, u32) = (160, 100);
        let size = Size { w: 640, h: 400 };
        let mut stage = Stage::new(gl.clone(), size, 7).unwrap();
        let mut list = String::new();
        let mut counts = std::collections::BTreeMap::<&str, u32>::new();
        let mut sheet = image::RgbImage::new(SMALL.0 * 10, SMALL.1 * 10);
        let sounds: Vec<_> = (0..setting("SORANIX_MILK_FRAMES", 60) as u64).map(sound::made_up).collect();
        for (n, file) in files.iter().enumerate() {
            let name = file.file_stem().unwrap().to_string_lossy().into_owned();
            let begin = Instant::now();
            let ready = std::fs::read_to_string(file)
                .map_err(|e| e.to_string())
                .and_then(|text| from_json(&text))
                .and_then(|mut p| {
                    // SORANIX_MILK_HLSL=1: written as for MilkDrop first, and then translated
                    if setting("SORANIX_MILK_HLSL", 0) == 1 {
                        for (kind, text) in [(shader::Kind::Warp, &mut p.warp), (shader::Kind::Comp, &mut p.comp)] {
                            let other = as_hlsl(text).ok_or("matrix")?;
                            if !other.is_empty() {
                                *text = roomy(move || hlsl::translate(kind, &other))?
                            }
                        }
                    }
                    Ok(p)
                })
                .and_then(|p| Ready::new(p, moment(size), n as u64 + 1));
            let read = begin.elapsed().as_secs_f64() * 1000.;
            let (mut how, mut note, mut took, mut compiled) = ("good", String::new(), 0., 0.);
            stage.wipe();
            match ready {
                Err(e) => (how, note) = ("unread", e),
                Ok(ready) => {
                    let begin = Instant::now();
                    let wrong = stage.show(ready, 0.);
                    compiled = begin.elapsed().as_secs_f64() * 1000.;
                    if !wrong.is_empty() {
                        how = "shader";
                        note = wrong.join(" ").lines().take(3).collect::<Vec<_>>().join(" ")
                    }
                    stage.step(&sounds[0], 48000, 1. / 30.);
                    stage.finish();
                    let begin = Instant::now();
                    for sound in &sounds[1..] {
                        stage.step(sound, 48000, 1. / 30.)
                    }
                    stage.finish();
                    took = begin.elapsed().as_secs_f64() * 1000. / (sounds.len() - 1) as f64;
                    let picture = stage.picture_now();
                    let most = *picture.chunks(4).map(|p| p[..3].iter().max().unwrap()).max().unwrap();
                    let whole = image::RgbaImage::from_raw(size.w as u32, size.h as u32, picture).unwrap();
                    let small = image::imageops::thumbnail(&whole, SMALL.0, SMALL.1);
                    let (x, y) = (n as u32 % 100 % 10 * SMALL.0, n as u32 % 100 / 10 * SMALL.1);
                    for (dx, dy, p) in small.enumerate_pixels() {
                        sheet.put_pixel(x + dx, y + dy, image::Rgb([p[0], p[1], p[2]]))
                    }
                    if how == "good" && most < 8 {
                        how = "black"
                    } else if how == "good" && took > 16.7 {
                        how = "slow"
                    }
                    if stage.too_slow() {
                        note += " (its programs take too long)"
                    }
                }
            }
            let error = stage.error();
            if error != 0 {
                note += &format!(" OpenGL error {error:x}")
            }
            *counts.entry(how).or_default() += 1;
            list += &format!("{n}\t{how}\t{took:.1}\t{read:.0}\t{compiled:.0}\t{}\t{name}\t{note}\n", stage.cells_size());
            if n % 100 == 99 || n + 1 == files.len() {
                sheet.save(out.join(format!("sheet-{from}-{:02}.png", n / 100))).unwrap();
                sheet = image::RgbImage::new(SMALL.0 * 10, SMALL.1 * 10);
                std::fs::write(out.join(format!("list-{from}.tsv")), &list).unwrap()
            }
        }
        println!("{counts:?} of {}", files.len());
        stage.free()
    })
}
/// How long pictures take, with the way to cairo and onto a window's picture. Release build!
/// SORANIX_MILK_ONLY says with which presets.
#[test]
#[ignore = "needs Butterchurn's presets; measures"]
fn how_long_a_picture_takes() {
    on_screen(|screen| {
        println!("{}", unsafe { glow::HasContext::get_parameter_string(&*screen.gl, glow::RENDERER) });
        let names = std::env::var("SORANIX_MILK_ONLY").expect("SORANIX_MILK_ONLY");
        let sounds: Vec<_> = (0..120).map(sound::made_up).collect();
        for size in [Size { w: 800, h: 600 }, Size { w: 1920, h: 1080 }, Size { w: 3840, h: 2160 }] {
            let target = gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, size.w, size.h).unwrap();
            let c = gtk::cairo::Context::new(&target).unwrap();
            let begin = Instant::now();
            let mut picture = screen.picture(size, 1).unwrap();
            println!("{} x {}: opens in {:.0} ms", size.w, size.h, begin.elapsed().as_secs_f64() * 1000.);
            let mut all = vec![];
            for name in names.split('|') {
                let text = std::fs::read_to_string(collection().join(format!("{name}.json"))).unwrap();
                let ready = Ready::new(from_json(&text).unwrap(), moment(size), 1).unwrap();
                screen.show(&mut picture, ready, 0.);
                let (mut made, mut painted) = (0., 0.);
                for (i, sound) in sounds.iter().enumerate() {
                    let begin = Instant::now();
                    screen.draw(&mut picture, size, sound, 48000, 1. / 60.).unwrap();
                    let middle = Instant::now();
                    c.set_source_surface(picture.surface.as_ref().unwrap(), 0., 0.).unwrap();
                    c.paint().unwrap();
                    c.set_source_rgb(0., 0., 0.);
                    if i >= 20 {
                        made += (middle - begin).as_secs_f64() * 10.;
                        painted += middle.elapsed().as_secs_f64() * 10.
                    }
                }
                println!("  {made:5.1} ms + {painted:4.1} ms  {name}");
                all.push(made + painted)
            }
            all.sort_by(f64::total_cmp);
            println!("  middle {:.1} ms, longest {:.1} ms", all[all.len() / 2], all[all.len() - 1]);
            screen.close(picture)
        }
    })
}
/// How long the program's own presets take on a full screen, and which part of it takes long.
/// Release build!
#[test]
#[ignore = "measures"]
fn how_long_a_full_screen_takes() {
    on_screen(|screen| {
        println!("{}", unsafe { glow::HasContext::get_parameter_string(&*screen.gl, glow::RENDERER) });
        let sounds: Vec<_> = (0..40).map(sound::made_up).collect();
        let full = Size { w: 1920, h: 1080 };
        for size in [Size { w: 640, h: 360 }, Size { w: 1280, h: 720 }, full] {
            let mut all = vec![];
            for id in list::all(&[]) {
                let mut stage = Stage::new(screen.gl.clone(), size, 1).unwrap();
                stage.show(Ready::new(list::read(&id).unwrap(), moment(size), 1).unwrap(), 0.);
                for s in &sounds[..5] {
                    stage.step(s, 48000, 1. / 60.)
                }
                stage.finish();
                let begin = Instant::now();
                for s in &sounds[5..25] {
                    stage.step(s, 48000, 1. / 60.)
                }
                let asked = begin.elapsed().as_secs_f64() * 50.;
                stage.finish();
                all.push((begin.elapsed().as_secs_f64() * 50., asked, id));
                stage.free()
            }
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            let over = |ms: f64| all.iter().filter(|a| a.0 > ms).count();
            println!("{} x {}: {} presets, middle {:.1} ms, over 8 ms: {}, over 16 ms: {}, over 33 ms: {}",
                size.w, size.h, all.len(), all[all.len() / 2].0, over(8.), over(16.), over(33.));
            for (ms, asked, id) in all.iter().rev().take(6) {
                println!("  {ms:5.1} ms (processor {asked:4.1})  {id}")
            }
        }
        // The way to the window, without the preset.
        let target = gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, full.w, full.h).unwrap();
        let c = gtk::cairo::Context::new(&target).unwrap();
        let mut picture = screen.picture(full, 1).unwrap();
        let (mut made, mut painted) = (0., 0.);
        for (i, s) in sounds.iter().enumerate() {
            let begin = Instant::now();
            screen.draw(&mut picture, full, s, 48000, 1. / 60.).unwrap();
            let middle = Instant::now();
            c.set_source_surface(picture.surface.as_ref().unwrap(), 0., 0.).unwrap();
            c.paint().unwrap();
            c.set_source_rgb(0., 0., 0.);
            if i >= 10 {
                made += (middle - begin).as_secs_f64() * 1000. / 30.;
                painted += middle.elapsed().as_secs_f64() * 1000. / 30.
            }
        }
        println!("no preset at all: {made:.1} ms with the way back, {painted:.1} ms painting");
        screen.close(picture)
    })
}
/// The picture the way it goes to a window, with letters over its lower edge.
#[test]
fn a_window_gets_the_picture_and_the_letters() {
    drawing(|gl| {
        let size = Size { w: 320, h: 200 };
        let mut stage = Stage::new(gl.clone(), size, 7).unwrap();
        for i in 0..20 {
            stage.step(&sound::made_up(i), 48000, 1. / 60.)
        }
        let own = stage.picture_now();
        let to = gl::Canvas::new(gl, 640, 400).unwrap();
        // Paper of two rows: the upper one clear, the lower one full and blue.
        let paper = gl::Canvas::new(gl, 1, 2).unwrap();
        let seen = |letters| unsafe {
            stage.onto(Some(to.frame), 0, (to.w, to.h), letters);
            let mut out = vec![0u8; 640 * 400 * 4];
            glow::HasContext::bind_framebuffer(&**gl, glow::FRAMEBUFFER, Some(to.frame));
            let place = glow::PixelPackData::Slice(Some(&mut out));
            glow::HasContext::read_pixels(&**gl, 0, 0, 640, 400, glow::RGBA, glow::UNSIGNED_BYTE, place);
            out.chunks(640 * 4).rev().flatten().copied().collect::<Vec<u8>>()
        };
        unsafe {
            glow::HasContext::bind_texture(&**gl, glow::TEXTURE_2D, Some(paper.texture));
            let dots = [0u8, 0, 0, 0, 0, 0, 255, 255];
            let data = glow::PixelUnpackData::Slice(Some(&dots));
            glow::HasContext::tex_image_2d(&**gl, glow::TEXTURE_2D, 0, glow::RGBA8 as i32, 1, 2, 0, glow::RGBA, glow::UNSIGNED_BYTE, data);
            glow::HasContext::generate_mipmap(&**gl, glow::TEXTURE_2D);
        }
        let plain = seen(None);
        // The same picture, the right way up, twice as large.
        let far: u64 = (0..200usize).flat_map(|y| (0..320usize).map(move |x| (x, y))).map(|(x, y)| {
            let (a, b) = ((y * 320 + x) * 4, (y * 2 * 640 + x * 2) * 4);
            (0..3).map(|c| own[a + c].abs_diff(plain[b + c]) as u64).sum::<u64>()
        }).sum();
        assert!(light(&own) > 0.2, "nothing to compare");
        assert!((far as f64 / 192000.) < 8., "{far}");
        let with = seen(Some((paper.texture, 40)));
        let dot = |p: &[u8], y: usize| <[u8; 4]>::try_from(&p[(y * 640 + 300) * 4..][..4]).unwrap();
        assert_eq!(dot(&with, 395), [0, 0, 255, 255]);
        for y in [10, 200, 355, 365] {
            assert_eq!(dot(&with, y), dot(&plain, y), "{y}")
        }
        assert_eq!(stage.error(), 0);
        (to.free(gl), paper.free(gl));
        stage.free()
    })
}
/// A small window on the real screen for two seconds, and what is really to be seen there.
#[cfg(windows)]
#[test]
#[ignore = "shows a window"]
fn the_picture_is_on_the_screen() {
    on_screen(|_| {
        use gtk::prelude::*;
        use windows::Win32::Graphics::Gdi::*;
        // (one of its own: from here on it belongs to this window)
        let screen = Box::leak(Box::new(Screen::open().unwrap()));
        let w = gtk::Window::new(gtk::WindowType::Toplevel);
        w.set_decorated(false);
        w.set_accept_focus(false);
        w.connect_draw(|_, c| {
            c.set_source_rgb(0., 0., 128. / 255.);
            let _ = c.paint();
            gtk::glib::Propagation::Stop
        });
        w.set_default_size(420, 260);
        w.move_(40, 40);
        w.show_all();
        let turn = |ms: u64| {
            let end = Instant::now() + std::time::Duration::from_millis(ms);
            while Instant::now() < end {
                while gtk::events_pending() { gtk::main_iteration_do(false); }
                std::thread::sleep(std::time::Duration::from_millis(2))
            }
        };
        turn(100);
        screen.over(&w.window().unwrap());
        assert!(screen.is_straight());
        println!("{}", unsafe { glow::HasContext::get_parameter_string(&*screen.gl, glow::RENDERER) });
        let size = Size { w: 400, h: 220 };
        let mut p = screen.picture(size, 1).unwrap();
        let id = "Flexi - intensive shader fractal";
        screen.show(&mut p, Ready::new(list::read(id).unwrap(), moment(size), 1).unwrap(), 0.);
        for i in 0..90 {
            screen.draw(&mut p, size, &sound::made_up(i), 48000, 1. / 60.).unwrap();
            screen.present(&mut p, (10, 30, 400, 220), "x", || {
                let s = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 400, 40).unwrap();
                let c = gtk::cairo::Context::new(&s).unwrap();
                c.set_source_rgb(1., 0., 0.);
                c.rectangle(0., 20., 100., 20.);
                c.fill().unwrap();
                drop(c);
                Some(s)
            });
            turn(14)
        }
        assert!(screen.mouse_goes_through());
        let mut out = vec![0u8; 420 * 260 * 4];
        unsafe {
            let all = GetDC(None);
            let (dc, map) = (CreateCompatibleDC(Some(all)), CreateCompatibleBitmap(all, 420, 260));
            let old = SelectObject(dc, map.into());
            BitBlt(dc, 0, 0, 420, 260, Some(all), 40, 40, SRCCOPY).unwrap();
            let mut about = BITMAPINFO::default();
            about.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: 420, biHeight: -260, biPlanes: 1, biBitCount: 32, ..Default::default() };
            GetDIBits(dc, map, 0, 260, Some(out.as_mut_ptr().cast()), &mut about, DIB_RGB_COLORS);
            SelectObject(dc, old);
            let _ = (DeleteObject(map.into()), DeleteDC(dc), ReleaseDC(None, all));
        }
        for p in out.chunks_mut(4) { (p.swap(0, 2), p[3] = 255); }
        let seen = image::RgbaImage::from_raw(420, 260, out).unwrap();
        seen.save(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/milk-screen.png")).unwrap();
        w.hide();
        turn(50);
        assert_eq!(seen.get_pixel(30, 245).0[..3], [255, 0, 0], "the letters");
        for (x, y) in [(3, 3), (200, 10), (415, 150), (200, 255)] {
            assert_eq!(seen.get_pixel(x, y).0[..3], [0, 0, 128], "GTK's own part at {x}, {y}")
        }
        let inside = image::imageops::crop_imm(&seen, 10, 30, 400, 180).to_image();
        assert!(light(inside.as_raw()) > 1., "the picture is dark")
    })
}
/// What MilkDrop costs in memory: opening, many presets one after the other, closing. One test
/// at a time (`--exact`), or the others' memory is counted too.
#[cfg(windows)]
#[test]
#[ignore = "measures"]
fn how_much_memory_it_takes() {
    use windows::Win32::System::{Memory::*, Threading::GetCurrentProcess};
    extern "system" {
        fn K32GetProcessMemoryInfo(process: *mut std::ffi::c_void, to: *mut usize, size: u32) -> i32;
    }
    let say = |what: &str| unsafe {
        // (PROCESS_MEMORY_COUNTERS_EX: the third number is what is in use, the last what is private)
        let mut m = [0usize; 10];
        m[0] = 80;
        assert!(K32GetProcessMemoryInfo(GetCurrentProcess().0, m.as_mut_ptr(), 80) != 0);
        // Private memory by how it was asked for: in large pieces (drivers do), or small ones.
        let (mut large, mut small, mut shared, mut at) = (0usize, 0usize, 0usize, 0usize);
        let mut about = MEMORY_BASIC_INFORMATION::default();
        while VirtualQuery(Some(at as *const _), &mut about, std::mem::size_of_val(&about)) > 0 {
            if about.State == MEM_COMMIT {
                match about.Type {
                    MEM_PRIVATE if about.RegionSize >= 1 << 20 => large += about.RegionSize,
                    MEM_PRIVATE => small += about.RegionSize,
                    MEM_MAPPED => shared += about.RegionSize,
                    _ => {}
                }
            }
            at = about.BaseAddress as usize + about.RegionSize
        }
        println!("{what:28} private {:4}  in use {:4}  (large {:4}, small {:4}, mapped {:4})",
            m[9] >> 20, m[2] >> 20, large >> 20, small >> 20, shared >> 20);
    };
    say("before");
    on_screen(move |screen| {
        println!("{}", unsafe { glow::HasContext::get_parameter_string(&*screen.gl, glow::RENDERER) });
        say("OpenGL is open");
        let ids = list::all(&[]);
        say("the list is read");
        let size = Size { w: setting("SORANIX_MILK_W", 1920) as i32, h: setting("SORANIX_MILK_H", 1080) as i32 };
        let sounds: Vec<_> = (0..40).map(sound::made_up).collect();
        for round in 1..=2 {
            let mut p = screen.picture(size, 1).unwrap();
            say(&format!("{round}: open"));
            for (n, id) in ids.iter().step_by(ids.len() / 40).enumerate() {
                let ready = Ready::new(list::read(id).unwrap(), p.moment(), 1).unwrap();
                screen.show(&mut p, ready, if n == 0 { 0. } else { 0.2 });
                for s in &sounds {
                    screen.draw(&mut p, size, s, 48000, 1. / 60.).unwrap()
                }
                if [0, 1, 4, 9, 19, 39].contains(&n) {
                    say(&format!("{round}: {} presets", n + 1))
                }
            }
            screen.close(p);
            say(&format!("{round}: closed"));
            super::super::win::give_back_memory();
            std::thread::sleep(std::time::Duration::from_millis(1500));
            say(&format!("{round}: and given back"))
        }
    })
}
