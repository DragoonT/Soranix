//! The clouds of dots that shaders draw with. They are made here, when the window opens for the
//! first time, after the way Butterchurn makes them (MIT).
use super::gl::Gl;
use glow::HasContext;
use rand::{rngs::StdRng, Rng, SeedableRng};

fn between(v: [[u8; 4]; 4], t: f32) -> [u8; 4] {
    std::array::from_fn(|i| {
        let [y0, y1, y2, y3] = v.map(|v| v[i] as f32 / 255.);
        let a = y3 - y2 - y0 + y1;
        let b = y0 - y1 - a;
        let v = a * t * t * t + b * t * t + (y2 - y0) * t + y1;
        (v.clamp(0., 1.) * 255.) as u8
    })
}
/// Dots in a cube (or a square: `deep` is 1). With `zoom` only every so manieth is thrown by
/// dice, and the others lie on a curve between them.
fn dots(size: usize, deep: usize, zoom: usize, dice: &mut StdRng) -> Vec<[u8; 4]> {
    let range = if zoom > 1 { 216 } else { 256 };
    let mut out: Vec<[u8; 4]> = (0..size * size * deep)
        .map(|_| std::array::from_fn(|_| (dice.gen_range(0..range) + range / 2) as u8))
        .collect();
    if zoom == 1 {
        return out;
    }
    // Along each direction in turn: (how far to the next one, how many there are)
    let ways = [(1, size), (size, size), (size * size, deep)];
    for (way, (step, long)) in ways.into_iter().enumerate().filter(|w| w.1 .1 > 1) {
        for i in 0..out.len() {
            let at = i / step % long;
            // (the directions that come later have only their thrown ones yet)
            let later = ways[way + 1..].iter().any(|(s, l)| *l > 1 && (i / s % l) % zoom != 0);
            if at % zoom == 0 || later {
                continue;
            }
            let line = i - at * step;
            let from = at / zoom * zoom + long;
            let near = [from - zoom, from, from + zoom, from + 2 * zoom];
            out[i] = between(near.map(|n| out[line + n % long * step]), (at % zoom) as f32 / zoom as f32)
        }
    }
    out
}
/// Soft clouds in colour, for presets that ask for a picture of their own.
fn clouds(size: usize, dice: &mut StdRng) -> Vec<[u8; 4]> {
    let layers: Vec<_> = [64, 32, 16, 8, 4].map(|zoom| dots(size, 1, zoom, dice)).into();
    (0..size * size)
        .map(|i| {
            let mut v = [0f32; 3];
            for (n, layer) in layers.iter().enumerate() {
                for c in 0..3 {
                    // (what the dice give wraps around; this folds it back to something smooth)
                    let one = layer[i][c] as f32 / 255.;
                    v[c] += (1. - (one * 2. - 1.).abs()) / (2 << n) as f32
                }
            }
            let [r, g, b] = v.map(|v| (v * 255.).clamp(0., 255.) as u8);
            [r, g, b, 255]
        })
        .collect()
}
pub struct Noise {
    pub lq: glow::Texture,
    pub lite: glow::Texture,
    pub mq: glow::Texture,
    pub hq: glow::Texture,
    pub vol_lq: glow::Texture,
    pub vol_hq: glow::Texture,
    pub clouds: glow::Texture,
}
impl Noise {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let mut dice = StdRng::seed_from_u64(1);
        let mut make = |size, deep, zoom| texture(gl, size, deep, &dots(size, deep, zoom, &mut dice));
        Ok(Self {
            lq: make(256, 1, 1)?,
            lite: make(32, 1, 1)?,
            mq: make(256, 1, 4)?,
            hq: make(256, 1, 8)?,
            vol_lq: make(32, 32, 1)?,
            vol_hq: make(32, 32, 4)?,
            clouds: texture(gl, 256, 1, &clouds(256, &mut dice))?,
        })
    }
    pub fn free(&self, gl: &Gl) {
        for t in [self.lq, self.lite, self.mq, self.hq, self.vol_lq, self.vol_hq, self.clouds] {
            unsafe { gl.delete_texture(t) }
        }
    }
}
fn texture(gl: &Gl, size: usize, deep: usize, dots: &[[u8; 4]]) -> Result<glow::Texture, String> {
    let kind = if deep > 1 { glow::TEXTURE_3D } else { glow::TEXTURE_2D };
    let (n, format, ty) = (size as i32, glow::RGBA, glow::UNSIGNED_BYTE);
    unsafe {
        let t = gl.create_texture()?;
        gl.bind_texture(kind, Some(t));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        let data = glow::PixelUnpackData::Slice(Some(dots.as_flattened()));
        if deep > 1 {
            gl.tex_image_3d(kind, 0, glow::RGBA8 as i32, n, n, deep as i32, 0, format, ty, data)
        } else {
            gl.tex_image_2d(kind, 0, glow::RGBA8 as i32, n, n, 0, format, ty, data)
        }
        gl.generate_mipmap(kind);
        Ok(t)
    }
}
#[test]
fn noise_is_soft_where_it_should_be() {
    let mut dice = StdRng::seed_from_u64(3);
    let jump = |v: &[[u8; 4]]| {
        let far = |w: &[[u8; 4]]| w[0][0].abs_diff(w[1][0]) as u32;
        v.windows(2).map(far).sum::<u32>() / v.len() as u32
    };
    let (rough, soft) = (dots(256, 1, 1, &mut dice), dots(256, 1, 8, &mut dice));
    assert!(jump(&rough) > 70 && jump(&soft) < 25, "{} {}", jump(&rough), jump(&soft));
    let cube = dots(32, 32, 4, &mut dice);
    assert_eq!(cube.len(), 32 * 32 * 32);
    let up: Vec<_> = (0..32).map(|z| cube[z * 1024 + 77]).collect();
    assert!(jump(&up) < 60);
    assert!(jump(&clouds(256, &mut dice)) < 12);
}
