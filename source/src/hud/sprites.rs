//! HUD sprites are drawn 1:1. Each one is filtered from a large master to the
//! exact pixel size it covers, so no HUD size stretches a finished bitmap.
use super::{Color, GLYPH_NAMES, racing::ART_NAMES};
use pengvin_mod::overlay::Overlay;
use std::{collections::HashMap, sync::Mutex};

const PACK: &[u8] = include_bytes!("../../assets/hud.pak");
// Racing sprites keep their own id range, starting at 100.
fn id(slot: usize) -> u64 {
    let n = GLYPH_NAMES.len();
    (if slot < n { slot } else { slot - n + 100 }) as u64
}
fn key(slot: usize, w: u32, h: u32) -> u64 {
    0x5653_0000_0000_0000 | id(slot) << 32 | u64::from(w) << 16 | u64::from(h)
}

#[derive(Default)]
struct Cache {
    // HUD size and resolution the cached sprites belong to.
    target: [u32; 3],
    images: HashMap<u64, Vec<u8>>,
}
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// Drop the old sizes after the HUD size or the resolution changed.
pub(super) fn sync(s: &Overlay, scale: f32) {
    let target = [scale, s.width, s.height].map(f32::to_bits);
    let mut guard = crate::lock(&CACHE);
    let cache = guard.get_or_insert_default();
    if cache.target != target {
        for key in cache.images.keys() {
            s.image_release_memory(*key);
        }
        cache.images.clear();
        cache.target = target;
    }
}

/// `rect` is in output pixels. It is snapped to whole pixels.
pub(super) fn draw(s: &Overlay, slot: usize, rect: [f32; 4], color: Color) {
    let [x, y, w, h] = rect.map(f32::round);
    let (w, h) = (w.clamp(1., 4096.), h.clamp(1., 4096.));
    debug_assert!(slot < GLYPH_NAMES.len() + ART_NAMES.len());
    let key = key(slot, w as u32, h as u32);
    let paint = || s.image_draw_memory(key, x, y, w, h, color, false);
    if paint() {
        return;
    }
    // First use, or the host evicted it. Keep the encoded copy for that case.
    let mut guard = crate::lock(&CACHE);
    let png = guard
        .get_or_insert_default()
        .images
        .entry(key)
        .or_insert_with(|| render(slot, w as usize, h as usize));
    if s.image_load_memory(key, png).is_some() {
        paint();
    }
}

fn render(slot: usize, w: usize, h: usize) -> Vec<u8> {
    let (sw, sh, pixels) = master(slot);
    png(&resample(&pixels, [sw, sh], [w, h]), w, h)
}

pub(super) fn master(slot: usize) -> (usize, usize, Vec<u8>) {
    let e = &PACK[slot * 12..slot * 12 + 12];
    let short = |i| usize::from(u16::from_le_bytes([e[i], e[i + 1]]));
    let long = |i| u32::from_le_bytes([e[i], e[i + 1], e[i + 2], e[i + 3]]) as usize;
    let (w, h, start, len) = (short(0), short(2), long(4), long(8));
    let mut data = &PACK[start..start + len];
    let mut out = Vec::with_capacity(w * h * 4);
    while let Some((&n, rest)) = data.split_first() {
        if n < 128 {
            let (literal, rest) = rest.split_at((usize::from(n) + 1) * 4);
            out.extend_from_slice(literal);
            data = rest;
        } else {
            let (pixel, rest) = rest.split_at(4);
            for _ in 0..usize::from(n) - 127 {
                out.extend_from_slice(pixel);
            }
            data = rest;
        }
    }
    (w, h, out)
}

fn lanczos(x: f32) -> f32 {
    let sinc = |x: f32| {
        if x.abs() < 1e-5 {
            1.
        } else {
            let p = std::f32::consts::PI * x;
            p.sin() / p
        }
    };
    if x.abs() < 3. {
        sinc(x) * sinc(x / 3.)
    } else {
        0.
    }
}

// For every output position: first source index and normalized weights.
fn weights(src: usize, dst: usize) -> Vec<(usize, Vec<f32>)> {
    let ratio = src as f32 / dst as f32;
    let filter = ratio.max(1.);
    (0..dst)
        .map(|i| {
            let center = (i as f32 + 0.5) * ratio - 0.5;
            let lo = (center - 3. * filter).ceil().max(0.) as usize;
            let hi = ((center + 3. * filter).floor().max(0.) as usize).min(src - 1);
            let mut w: Vec<f32> = (lo..=hi)
                .map(|j| lanczos((j as f32 - center) / filter))
                .collect();
            let sum: f32 = w.iter().sum();
            w.iter_mut().for_each(|v| *v /= sum);
            (lo, w)
        })
        .collect()
}

// Separable Lanczos in premultiplied alpha, so edges keep their color.
fn resample(rgba: &[u8], [sw, sh]: [usize; 2], [dw, dh]: [usize; 2]) -> Vec<u8> {
    let source: Vec<[f32; 4]> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let a = f32::from(p[3]) / 255.;
            [
                f32::from(p[0]) * a,
                f32::from(p[1]) * a,
                f32::from(p[2]) * a,
                f32::from(p[3]),
            ]
        })
        .collect();
    let mix = |(_, w): &(usize, Vec<f32>), at: &dyn Fn(usize) -> [f32; 4]| {
        let mut sum = [0.; 4];
        for (k, weight) in w.iter().enumerate() {
            for (s, v) in sum.iter_mut().zip(at(k)) {
                *s += v * weight;
            }
        }
        sum
    };
    let mut half = vec![[0.; 4]; dw * sh];
    let columns = weights(sw, dw);
    for y in 0..sh {
        let row = &source[y * sw..(y + 1) * sw];
        // Most rows of a dial are empty at either end.
        if row.iter().all(|p| p[3] == 0.) {
            continue;
        }
        for (x, c) in columns.iter().enumerate() {
            half[y * dw + x] = mix(c, &|k| row[c.0 + k]);
        }
    }
    let mut out = vec![0u8; dw * dh * 4];
    for (y, r) in weights(sh, dh).iter().enumerate() {
        for x in 0..dw {
            let p = mix(r, &|k| half[(r.0 + k) * dw + x]);
            let a = p[3].clamp(0., 255.);
            if a >= 0.5 {
                let o = &mut out[(y * dw + x) * 4..][..4];
                for i in 0..3 {
                    o[i] = (p[i] * 255. / a).round().clamp(0., 255.) as u8;
                }
                o[3] = a.round() as u8;
            }
        }
    }
    out
}

// An uncompressed PNG: the host only takes encoded images.
fn png(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut raw = Vec::with_capacity(h * (w * 4 + 1));
    for row in rgba.chunks(w * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks = raw.chunks(0xffff);
    let last = blocks.len() - 1;
    for (i, block) in blocks.enumerate() {
        let n = block.len() as u16;
        z.push(u8::from(i == last));
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for part in raw.chunks(5552) {
        for &v in part {
            a += u32::from(v);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    z.extend_from_slice(&(b << 16 | a).to_be_bytes());

    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        *t = (0..8).fold(i as u32, |c, _| {
            (c >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(c & 1))
        });
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = [(w as u32).to_be_bytes(), (h as u32).to_be_bytes()].concat();
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    for (kind, data) in [(b"IHDR", header), (b"IDAT", z), (b"IEND", Vec::new())] {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(&data);
        let crc = out[from..]
            .iter()
            .fold(!0u32, |c, &v| table[usize::from(c as u8 ^ v)] ^ (c >> 8));
        out.extend_from_slice(&(!crc).to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_master_decodes_to_its_size() {
        let count = u32::from_le_bytes([PACK[4], PACK[5], PACK[6], PACK[7]]) as usize / 12;
        assert_eq!(count, GLYPH_NAMES.len() + ART_NAMES.len());
        for slot in 0..count {
            let (w, h, pixels) = master(slot);
            assert_eq!(pixels.len(), w * h * 4, "{slot}");
        }
    }
    #[test]
    fn resampling_keeps_color_and_coverage() {
        let flat = [200, 100, 50, 255].repeat(64 * 64);
        for size in [1, 7, 33, 64, 90] {
            let out = resample(&flat, [64, 64], [size, size]);
            assert!(
                out.as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == [200, 100, 50, 255])
            );
        }
        assert!(resample(&[0; 64], [4, 4], [9, 3]).iter().all(|v| *v == 0));
    }
    #[test]
    #[ignore = "writes sample files for inspection"]
    fn samples() {
        let dir = std::env::var("GTH_SAMPLES").unwrap();
        for scale in [0.6f32, 1., 1.8] {
            let start = std::time::Instant::now();
            for slot in 0..96 {
                let (w, h, _) = master(slot);
                // Masters are 4x (Racing) or 8x the design cell (Classic).
                let f = if slot < GLYPH_NAMES.len() { 0.25 } else { 0.2 };
                let size = |v: usize| ((v as f32 * f * scale).round() as usize).max(1);
                let png = render(slot, size(w), size(h));
                std::fs::write(format!("{dir}/{slot}-{scale}.png"), png).unwrap();
            }
            println!("all sprites at {scale}: {:?}", start.elapsed());
        }
    }
}
