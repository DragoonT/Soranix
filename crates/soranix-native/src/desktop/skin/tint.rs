//! PNG pictures as a browser shows them: with the colours a file says it was made for, and as far
//! as a damaged one can be read.
use super::picture::Pic;

/// The colours of a file that says how it was made (gAMA and cHRM), for an ordinary screen (sRGB).
/// A file that says it is sRGB, has its own profile or says only half of it stays as it is.
struct Tint {
    gamma: f32,
    to: [[f32; 3]; 3],
}
fn number(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
type M3 = [[f64; 3]; 3];
fn times(a: M3, b: M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}
fn on(m: M3, v: [f64; 3]) -> [f64; 3] {
    m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
}
fn inverse(m: M3) -> Option<M3> {
    let c = |a: usize, b: usize, c: usize, d: usize| m[a][b] * m[c][d] - m[a][d] * m[c][b];
    let det = m[0][0] * c(1, 1, 2, 2) - m[0][1] * c(1, 0, 2, 2) + m[0][2] * c(1, 0, 2, 1);
    let all = [
        [c(1, 1, 2, 2), -c(0, 1, 2, 2), c(0, 1, 1, 2)],
        [-c(1, 0, 2, 2), c(0, 0, 2, 2), -c(0, 0, 1, 2)],
        [c(1, 0, 2, 1), -c(0, 0, 2, 1), c(0, 0, 1, 1)],
    ];
    (det.abs() > 1e-12).then(|| all.map(|r| r.map(|v| v / det)))
}
/// What sRGB's red, green and blue are, under the light all of them are compared in (D50).
const SRGB: M3 = [
    [0.436065674, 0.385147095, 0.143066406],
    [0.222488403, 0.716873169, 0.060607910],
    [0.013916016, 0.097076416, 0.714096069],
];
/// The same for others, from where they lie (cHRM: white, red, green, blue; x and y).
fn d50(c: [f64; 8]) -> Option<M3> {
    let xyz = |i: usize| [c[i] / c[i + 1], 1., (1. - c[i] - c[i + 1]) / c[i + 1]];
    if c.iter().any(|v| !(0. ..=1.).contains(v)) || [1, 3, 5, 7].iter().any(|i| c[*i] == 0.) {
        return None;
    }
    let (r, g, b) = (xyz(2), xyz(4), xyz(6));
    let p: M3 = std::array::from_fn(|i| [r[i], g[i], b[i]]);
    let white = xyz(0);
    let by = on(inverse(p)?, white);
    let p = p.map(|r| [r[0] * by[0], r[1] * by[1], r[2] * by[2]]);
    // (from its own white to that one: Bradford)
    const EYE: M3 = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]];
    let (from, to) = (on(EYE, white), on(EYE, [0.96422, 1., 0.82521]));
    let k: M3 = std::array::from_fn(|i| std::array::from_fn(|j| if i == j { to[i] / from[i] } else { 0. }));
    Some(times(times(inverse(EYE)?, times(k, EYE)), p))
}
fn said(b: &[u8]) -> Option<Tint> {
    let (mut at, mut gamma, mut places) = (8, None, None);
    loop {
        let (len, name) = (number(b, at)? as usize, b.get(at + 4..at + 8)?);
        match name {
            b"sRGB" | b"iCCP" => return None,
            b"gAMA" => gamma = number(b, at + 8),
            b"cHRM" => places = (0..8).map(|i| Some(number(b, at + 8 + i * 4)? as f64 / 100_000.)).collect::<Option<Vec<_>>>(),
            b"IDAT" | b"IEND" => break,
            _ => {}
        }
        at = at.checked_add(len)?.checked_add(12)?
    }
    let gamma = gamma.filter(|g| *g > 0)? as f32 / 100_000.;
    let to = times(inverse(SRGB)?, d50(places?.try_into().ok()?)?);
    Some(Tint { gamma: 1. / gamma, to: to.map(|r| r.map(|v| v as f32)) })
}
/// `x` to the power `y`, as roughly as browsers do it: the last step of 256 depends on that.
fn power(x: f32, y: f32) -> f32 {
    if x == 0. || x == 1. {
        return x;
    }
    let bits = x.to_bits();
    let m = f32::from_bits(bits & 0x007f_ffff | 0x3f00_0000);
    let log = bits as f32 * (1. / 8_388_608.) - 124.225_52 - 1.498_030_3 * m - 1.725_88 / (0.352_088_7 + m);
    let p = log * y;
    let part = p - p.floor();
    let out = 8_388_608. * (p + 121.274_06 - 1.490_129_1 * part + 27.728_024 / (4.842_525_5 - part));
    f32::from_bits(out.max(0.) as u32)
}
impl Tint {
    fn on(&self, rgb: [u8; 3]) -> [u8; 3] {
        let v = rgb.map(|v| power(v as f32 * (1. / 255.), self.gamma));
        self.to.map(|r| {
            let l = r[0].mul_add(v[0], r[1].mul_add(v[1], r[2] * v[2]));
            let a = l.abs();
            let s = if a < 0.003_130_8 { 12.92 * a } else { power(1.137_283_3 * a, 0.416_666_66) - 0.054_969_788 };
            (s.copysign(l).clamp(0., 1.) * 255.).round_ties_even() as u8
        })
    }
}
/// Its colours are made right.
pub fn right(file: &[u8], px: &mut [u8]) {
    if !file.starts_with(b"\x89PNG") {
        return;
    }
    let Some(t) = said(file) else { return };
    let mut last = None;
    for p in px.chunks_exact_mut(4) {
        let c = [p[0], p[1], p[2]];
        let new = match last {
            Some((was, new)) if was == c => new,
            _ => t.on(c),
        };
        last = Some((c, new));
        p[..3].copy_from_slice(&new)
    }
}
/// A PNG that ends too soon: its rows as far as they go, the others see-through. One that is damaged
/// further up is see-through as a whole, but as big as it says.
pub fn half(file: &[u8]) -> Option<Pic> {
    let mut options = png::DecodeOptions::default();
    options.set_ignore_checksums(true);
    let mut d = png::Decoder::new_with_options(std::io::Cursor::new(file), options);
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().ok()?;
    let (w, h) = (r.info().width, r.info().height);
    if w == 0 || h == 0 || w > 8192 || h > 8192 || r.info().interlaced {
        return None;
    }
    let kind = r.output_color_type().0;
    let mut out = Pic::new(w as i32, h as i32);
    let mut ok = true;
    for to in out.px.chunks_exact_mut(w as usize * 4) {
        let row = match r.next_row() {
            Ok(Some(row)) => row,
            Ok(None) => break,
            Err(e) => {
                ok = matches!(e, png::DecodingError::IoError(_));
                break;
            }
        };
        let from = row.data().chunks_exact(kind.samples());
        for (to, p) in to.chunks_exact_mut(4).zip(from) {
            to.copy_from_slice(&match *p {
                [g] => [g, g, g, 255],
                [g, a] => [g, g, g, a],
                [r, g, b] => [r, g, b, 255],
                [r, g, b, a] => [r, g, b, a],
                _ => [0; 4],
            })
        }
    }
    if !ok {
        out.px.fill(0)
    }
    Some(out)
}
