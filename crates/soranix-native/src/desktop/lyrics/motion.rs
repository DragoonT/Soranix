//! How a line of the lyrics comes in when it is sung: ten ways besides the plain one.
use gtk::cairo::{Context, Matrix};
use std::f64::consts::{PI, TAU};

/// How long it takes, in milliseconds.
pub const LONG: i64 = 750;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Motion {
    /// The line only grows and lights up.
    #[default]
    Smooth,
    Pop,
    Bounce,
    Rise,
    Slide,
    Zoom,
    Flip,
    Swing,
    Typewriter,
    Wave,
    Glitch,
}
use Motion::*;
pub const ALL: [(Motion, &str); 11] = [
    (Smooth, "Smooth"),
    (Pop, "Pop"),
    (Bounce, "Bounce"),
    (Rise, "Rise"),
    (Slide, "Slide in"),
    (Zoom, "Zoom"),
    (Flip, "Flip"),
    (Swing, "Swing"),
    (Typewriter, "Typewriter"),
    (Wave, "Wave"),
    (Glitch, "Glitch"),
];
pub fn named(name: &str) -> Motion {
    ALL.iter().find(|m| m.1 == name).map_or(Smooth, |m| m.0)
}
/// A letter's place in its line: left, top, width and height, from the middle of the line.
pub type Letter = [f64; 4];

/// Fast first, then slower.
fn out(x: f64) -> f64 {
    1. - (1. - x).powi(3)
}
/// Goes a little too far and comes back.
fn beyond(x: f64) -> f64 {
    let y = x - 1.;
    1. + 2.7 * y * y * y + 1.7 * y * y
}
/// A ball that falls to 1 and jumps up again, lower each time.
fn ball(x: f64) -> f64 {
    let hop = |from: f64, floor: f64| 7.5625 * (x - from).powi(2) + floor;
    match x {
        _ if x < 1. / 2.75 => hop(0., 0.),
        _ if x < 2. / 2.75 => hop(1.5 / 2.75, 0.75),
        _ if x < 2.5 / 2.75 => hop(2.25 / 2.75, 0.9375),
        _ => hop(2.625 / 2.75, 0.984375),
    }
}
impl Motion {
    /// The whole line, `x` (0 to 1) of the way: how it is moved, and how much of it shows.
    fn whole(self, x: f64, wide: f64, high: f64) -> (Matrix, f64) {
        let mut m = Matrix::identity();
        let seen = out((x * 2.5).min(1.));
        match self {
            Pop => {
                let s = 0.55 + 0.45 * beyond(x);
                m.scale(s, s)
            }
            Bounce => m.translate(0., -(high * 0.9 + 14.) * (1. - ball(x))),
            Rise => m.translate(0., (high * 0.7 + 12.) * (1. - out(x))),
            Slide => m.translate(wide * 0.6 * (1. - out(x)), 0.),
            Zoom => {
                let s = 1. + 1.3 * (1. - out(x));
                m.scale(s, s)
            }
            // (never quite flat: that can't be drawn)
            Flip => m.scale(1., (PI / 2. * out(x)).sin().max(0.02)),
            Swing => m.rotate(0.16 * (1. - x).powi(2) * (x * TAU * 1.5).cos()),
            Smooth | Typewriter | Wave | Glitch => return (m, 1.),
        }
        (m, seen)
    }
    /// Draws a line that is `x` of the way in. `draw` draws it as it is when it is there; the
    /// middle of it is at `middle`.
    pub fn show(
        self,
        cr: &Context,
        x: f64,
        middle: (f64, f64),
        (wide, high): (f64, f64),
        letters: &[Letter],
        draw: &dyn Fn(&Context),
    ) {
        if self == Smooth || x >= 1. {
            return draw(cr);
        }
        let x = x.max(0.);
        let around = |part: &dyn Fn()| {
            let _ = cr.save();
            part();
            let _ = cr.restore();
        };
        let (left, top) = (middle.0 - wide / 2., middle.1 - high / 2.);
        match self {
            Typewriter => {
                let there = (letters.len() as f64 * (x / 0.8).min(1.)).ceil() as usize;
                around(&|| {
                    cr.new_path();
                    for [lx, ly, w, h] in &letters[..there] {
                        cr.rectangle(middle.0 + lx, middle.1 + ly, *w, *h)
                    }
                    cr.clip();
                    draw(cr)
                })
            }
            Wave => {
                for (i, [lx, ly, w, h]) in letters.iter().enumerate() {
                    let up = 9. * (1. - x).powf(1.3) * (i as f64 * 0.55 - x * 13.).sin();
                    around(&|| {
                        cr.translate(0., up);
                        cr.rectangle(middle.0 + lx, middle.1 + ly, *w, *h);
                        cr.clip();
                        draw(cr)
                    })
                }
            }
            Glitch => {
                // Bands that jump aside, other ones every few moments, and less and less far.
                const BANDS: usize = 7;
                let (band, step) = (high / BANDS as f64, (x * 14.) as usize);
                for i in 0..BANDS {
                    let dice = (i * 73 + step * 151 + i * step * 37) % 17;
                    let aside = (dice as f64 / 8. - 1.) * 26. * (1. - x).powi(2);
                    around(&|| {
                        cr.rectangle(left - 40., top + i as f64 * band, wide + 80., band);
                        cr.clip();
                        cr.translate(aside.round(), 0.);
                        draw(cr)
                    })
                }
            }
            _ => {
                let (matrix, seen) = self.whole(x, wide, high);
                cr.push_group();
                around(&|| {
                    cr.translate(middle.0, middle.1);
                    cr.transform(matrix);
                    cr.translate(-middle.0, -middle.1);
                    draw(cr)
                });
                if cr.pop_group_to_source().is_ok() {
                    let _ = cr.paint_with_alpha(seen);
                }
            }
        }
    }
}
#[test]
fn every_motion_ends_where_the_line_is() {
    use gtk::cairo::{Format, ImageSurface};
    let picture = |motion: Motion, x: f64| {
        let mut to = ImageSurface::create(Format::ARgb32, 200, 100).unwrap();
        let cr = Context::new(&to).unwrap();
        let letters: Vec<Letter> = (0..10).map(|i| [i as f64 * 10. - 50., -10., 10., 20.]).collect();
        motion.show(&cr, x, (100., 50.), (100., 20.), &letters, &|cr| {
            cr.set_source_rgb(1., 0., 0.);
            cr.rectangle(50., 40., 100., 20.);
            let _ = cr.fill();
        });
        assert!(cr.status().is_ok(), "{motion:?} {x}");
        drop(cr);
        let bytes = to.data().unwrap().to_vec();
        bytes
    };
    let there = picture(Smooth, 1.);
    let mut starts = vec![];
    for (motion, name) in ALL {
        assert_eq!(named(name), motion);
        assert!(picture(motion, 1.) == there, "{name}");
        // Nearly there, it is nearly the same: no jump at the end.
        let near = picture(motion, 0.995);
        let far = near.iter().zip(&there).filter(|(a, b)| a.abs_diff(**b) > 90).count();
        assert!(far < there.len() / 50, "{name}: {far}");
        // On its way it looks like no other one.
        if motion != Smooth {
            let start = picture(motion, 0.15);
            assert!(start != there && !starts.contains(&start), "{name}");
            starts.push(start)
        }
    }
    assert_eq!(starts.len(), 10);
    assert_eq!(named("an older or newer one"), Smooth);
}
