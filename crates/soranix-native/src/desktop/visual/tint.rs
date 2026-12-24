//! The visualizer's looks in the skin's own colours (its viscolor.txt, the bars from top to
//! bottom): each look keeps its light and shade. What a pixel becomes depends only on its row and
//! how light it is, so it is all in one table.
use super::super::skin::VisColors;
use gtk::cairo::{Format, ImageSurface};

type C = [f64; 3];
fn lum([r, g, b]: C) -> f64 {
    0.3 * r + 0.59 * g + 0.11 * b
}
/// The colour `c`, as light as `l` (the blending called "color" in pictures and web pages).
fn with_lum(c: C, l: f64) -> C {
    let d = l - lum(c);
    let c = c.map(|v| v + d);
    let (low, high) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    c.map(|v| {
        if low < 0. {
            l + (v - l) * l / (l - low)
        } else if high > 1. {
            l + (v - l) * (1. - l) / (high - l)
        } else {
            v
        }
    })
}
#[derive(Default)]
pub struct Tint {
    made_for: Option<(VisColors, i32, bool)>,
    /// For each row, what each of 256 shades becomes.
    table: Vec<[u32; 256]>,
    out: Option<ImageSurface>,
}
impl Tint {
    fn make(&mut self, vis: VisColors, h: i32, ground: bool) {
        if self.made_for == Some((vis, h, ground)) {
            return;
        }
        let part = |c: [u8; 3]| c.map(|v| v as f64 / 255.);
        let under = part(vis[0]);
        let [r, g, b] = vis[0].map(u32::from);
        let light = ground && (r * 3 + g * 6 + b) / 10 > 110;
        let row = |y: i32| {
            let at = (y as f64 + 0.5) / h as f64 * 15.;
            let i = (at as usize).min(14);
            let (a, b, t) = (part(vis[2 + i]), part(vis[3 + i]), at - i as f64);
            let own = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
            std::array::from_fn(|l| {
                let l = l as f64 / 255.;
                let c = match light {
                    // (on a light display dark and light change places)
                    true => with_lum(own, 1. - l),
                    false => with_lum(own, l),
                };
                let c: C = std::array::from_fn(|k| match (ground, light) {
                    (false, _) => c[k],
                    (true, false) => c[k].max(under[k]),
                    (true, true) => c[k] * under[k],
                });
                let [r, g, b] = c.map(|v| (v.clamp(0., 1.) * 255.).round() as u32);
                0xff00_0000 | r << 16 | g << 8 | b
            })
        };
        self.table = (0..h).map(row).collect();
        self.made_for = Some((vis, h, ground))
    }
    /// `ground`: on the skin's own display instead of on black.
    pub fn over(&mut self, frame: &mut ImageSurface, vis: VisColors, ground: bool) -> Option<&ImageSurface> {
        let (w, h) = (frame.width(), frame.height());
        self.make(vis, h, ground);
        if self.out.as_ref().is_none_or(|o| (o.width(), o.height()) != (w, h)) {
            self.out = Some(ImageSurface::create(Format::Rgb24, w, h).ok()?)
        }
        frame.flush();
        let from = frame.stride() as usize;
        let data = frame.data().ok()?;
        let out = self.out.as_mut()?;
        let to = out.stride() as usize;
        {
            let mut out = out.data().ok()?;
            let rows = data.chunks(from).zip(out.chunks_mut(to)).zip(&self.table);
            for ((from, to), table) in rows {
                let pixels = from.chunks_exact(4).zip(to.chunks_exact_mut(4)).take(w as usize);
                for (p, to) in pixels {
                    let l = (p[0] as u32 * 28 + p[1] as u32 * 151 + p[2] as u32 * 77) >> 8;
                    to.copy_from_slice(&table[l as usize].to_ne_bytes())
                }
            }
        }
        self.out.as_ref()
    }
}
#[test]
fn light_stays_and_the_colour_is_the_skins() {
    let near = |a: C, b: C| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
    assert!(near(with_lum([1., 0., 0.], 0.), [0.; 3]) && near(with_lum([0.2, 0.9, 0.4], 1.), [1.; 3]));
    let red = with_lum([1., 0., 0.], 0.2);
    assert!((lum(red) - 0.2).abs() < 0.01 && red[0] > 0.6 && red[1] < 0.01);
    let mut vis = [[255, 0, 0]; 24];
    vis[0] = [0, 0, 60];
    let mut frame = ImageSurface::create(Format::ARgb32, 3, 2).unwrap();
    frame.data().unwrap()[..8].copy_from_slice(&[255, 255, 255, 255, 0, 0, 0, 255]);
    let mut t = Tint::default();
    t.over(&mut frame, vis, true).unwrap();
    let px = t.out.take().unwrap().data().unwrap().to_vec();
    assert_eq!((&px[..3], &px[4..7]), (&[255u8; 3][..], &[60u8, 0, 0][..]));
    // A light display: black becomes the display, white the darkest.
    vis[0] = [240, 240, 240];
    t.over(&mut frame, vis, true).unwrap();
    let px = t.out.take().unwrap().data().unwrap().to_vec();
    assert_eq!((&px[..3], &px[4..7]), (&[0u8; 3][..], &[240u8; 3][..]));
}
