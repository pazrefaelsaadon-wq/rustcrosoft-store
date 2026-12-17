//! Rustcrosoft Store addition: soft round glows, worked out per pixel instead of read from a
//! picture. A 1x1 texture stretched over a shape means "glow": its uv runs from 0 to 1 across
//! the glow's width and height, and the strength is (1 - d²)² at distance d from the middle.

use egui::Vec2;

use crate::egui_texture::EguiTexture;

#[inline(always)]
pub fn is_glow(texture: &EguiTexture) -> bool {
    texture.width == 1 && texture.height == 1
}

#[inline(always)]
pub fn sample(uv: Vec2) -> [u8; 4] {
    let (x, y) = (uv.x * 2.0 - 1.0, uv.y * 2.0 - 1.0);
    let a = (1.0 - x * x - y * y).max(0.0);
    [(a * a * 255.0 + 0.5) as u8; 4]
}

/// Half a color step up or down in a 4x4 pattern, so wide glows show no stripes.
const DITHER: [[f32; 4]; 4] = [
    [0.03, 0.53, 0.16, 0.66],
    [0.78, 0.28, 0.91, 0.41],
    [0.22, 0.72, 0.09, 0.59],
    [0.97, 0.47, 0.84, 0.34],
];

/// Draws one row of a glow. `color` is premultiplied; `x` and `y` are where the row starts in
/// the window. Plain arithmetic in blocks of eight, which the compiler turns into SIMD.
#[inline(always)]
pub fn span(dst: &mut [[u8; 4]], uv: Vec2, step: Vec2, color: [u8; 4], x: usize, y: usize) {
    let noise = DITHER[y & 3];
    let noise: [f32; 8] = core::array::from_fn(|i| noise[(x + i) & 3]);
    let lane: [f32; 8] = core::array::from_fn(|i| i as f32);
    let c = color.map(|v| v as f32);
    let alpha = c[3] / 255.0;
    let (u0, du) = (uv.x * 2.0 - 1.0, step.x * 2.0);
    let (v0, dv) = (uv.y * 2.0 - 1.0, step.y * 2.0);
    let block = |px: &mut [[u8; 4]; 8], at: f32| {
        let mut out = [0u32; 8];
        for i in 0..8 {
            let p = u32::from_le_bytes(px[i]);
            let n = at + lane[i];
            let (u, v) = (u0 + du * n, v0 + dv * n);
            let a = (1.0 - u * u - v * v).max(0.0);
            let a = a * a;
            let keep = 1.0 - a * alpha;
            let ch = |shift: u32, c: f32| {
                let old = ((p >> shift) & 255) as i32 as f32;
                let new = (old * keep + c * a + noise[i]).min(255.0);
                // SAFETY: between 0 and 255: every input is, and `keep` is between 0 and 1.
                (unsafe { new.to_int_unchecked::<i32>() } as u32) << shift
            };
            out[i] = ch(0, c[0]) | ch(8, c[1]) | ch(16, c[2]) | 0xFF00_0000;
        }
        *px = out.map(u32::to_le_bytes);
    };
    let mut blocks = dst.chunks_exact_mut(8);
    let mut at = 0.0;
    for px in &mut blocks {
        block(px.try_into().unwrap(), at);
        at += 8.0;
    }
    let rest = blocks.into_remainder();
    if !rest.is_empty() {
        let mut px = [[0; 4]; 8];
        px[..rest.len()].copy_from_slice(rest);
        block(&mut px, at);
        rest.copy_from_slice(&px[..rest.len()]);
    }
}
