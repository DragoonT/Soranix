//! The visualizer's looks in the skin's own colours (its viscolor.txt, the bars from top to
//! bottom): each look keeps its light and shade. What a pixel becomes depends only on its row and
//! how light it is, so it is all in one table.
use super::super::skin::{
    colors::{readable, toned},
    picture::{contrast, mix, Rgb},
    VisColors,
};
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
        let part = |c: Rgb| c.map(|v| v as f64 / 255.);
        let rgb = |c: C| c.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
        let bg = vis[0];
        let under = part(bg);
        let [r, g, b] = bg.map(u32::from);
        let light = ground && (r * 3 + g * 6 + b) / 10 > 110;
        let tint = |ink: C, shade: usize| {
            let l = shade as f64 / 255.;
            let c = with_lum(ink, if light { 1. - l } else { l });
            rgb(std::array::from_fn(|k| match (ground, light) {
                (false, _) => c[k],
                (true, false) => c[k].max(under[k]),
                (true, true) => c[k] * under[k],
            }))
        };
        // On saturated displays the channel limits can swallow the bases of the bars.
        // Give those palettes a visible low tone while still fading to the display at zero.
        const BASE: usize = 40;
        let weak = ground && vis[2..18].iter().any(|&c| contrast(tint(part(c), BASE), bg) < 1.4);
        let end = readable(bg, 21., &[]);
        let mid_light = (lum(under) + lum(part(end))) * 0.5;
        let row = |y: i32| {
            let at = (y as f64 + 0.5) / h as f64 * 15.;
            let i = (at as usize).min(14);
            let (a, b, t) = (part(vis[2 + i]), part(vis[3 + i]), at - i as f64);
            let own = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
            let low = weak.then(|| toned(rgb(with_lum(own, mid_light)), bg, 2.2));
            std::array::from_fn(|shade| {
                let c = match low {
                    Some(low) if shade <= BASE => mix(bg, low, shade as f64 / BASE as f64),
                    Some(low) => mix(low, end, (shade - BASE) as f64 / (255 - BASE) as f64),
                    None => tint(own, shade),
                };
                let [r, g, b] = c.map(u32::from);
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

#[test]
fn skin_visibility_keeps_tinted_bars_visible_on_saturated_displays() {
    let mut tint = Tint::default();
    for (display, band) in [
        ([255, 0, 0], [255, 0, 0]),
        ([0, 220, 0], [0, 220, 0]),
        ([0, 0, 75], [0, 0, 75]),
        ([224, 0, 0], [0, 96, 160]),
    ] {
        let mut vis = [band; 24];
        vis[0] = display;
        tint.make(vis, 2, true);
        let rgb = |shade| {
            let [_, r, g, b] = u32::to_be_bytes(tint.table[1][shade]);
            [r, g, b]
        };
        assert_eq!(rgb(0), display);
        for (shade, minimum) in [(40, 1.4), (64, 2.), (128, 2.), (255, 4.5)] {
            let bar = rgb(shade);
            assert!(contrast(bar, display) >= minimum, "{bar:?} on {display:?} at {shade}");
        }
        tint.make(vis, 2, false);
        assert_eq!(tint.table[1][0], 0xff00_0000);
    }
}
