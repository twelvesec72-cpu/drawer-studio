//! Photos drawn from known shapes, as a camera held at a slant would see them.
use drawer_studio::photo::{apply, projection};
use image::{Rgb, RgbImage};

pub type P = [f64; 2];
pub struct Thing { pub at: Vec<P>, pub colour: [f64; 3] }
pub fn turned(p: &[P], by: f64, to: P) -> Vec<P> { let (s, c) = by.to_radians().sin_cos(); p.iter().map(|q| [q[0] * c - q[1] * s + to[0], q[0] * s + q[1] * c + to[1]]).collect() }
pub fn inside(l: &[P], p: P) -> bool {
    (0..l.len()).filter(|i| { let (a, b) = (l[*i], l[(i + 1) % l.len()]); (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] }).count() % 2 == 1
}
/// `corners` is where the sheet's corners are in the photo, top left first; things are in mm from its bottom left.
pub fn photo(size: [u32; 2], sheet: P, corners: [P; 4], things: &[Thing]) -> RgbImage {
    let back = projection(corners, [[0.0, sheet[1]], [sheet[0], sheet[1]], [sheet[0], 0.0], [0.0, 0.0]]).unwrap();
    let mut seed = 7u32;
    let mut noise = || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed >> 24) as f64 / 255.0 - 0.5 };
    RgbImage::from_fn(size[0], size[1], |x, y| {
        let mut sum = [0.0; 3];
        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let p = apply(&back, [x as f64 + dx - 0.5, y as f64 + dy - 0.5]);
            let on = (0..2).all(|k| p[k] > 0.0 && p[k] < sheet[k]);
            // Lit from one side, on a wooden bench.
            let light = 1.0 - 0.18 * x as f64 / size[0] as f64;
            let c = if let Some(t) = things.iter().find(|t| inside(&t.at, p)) { t.colour } else if on { [232.0, 230.0, 224.0] } else { [118.0, 84.0, 56.0] };
            for k in 0..3 { sum[k] += c[k] * light / 4.0; }
        }
        let n = noise() * 5.0;
        Rgb(sum.map(|v| (v + n).round().clamp(0.0, 255.0) as u8))
    })
}
/// A spanner-like outline, 120 long and 26 across, round 0, 0.
pub fn spanner() -> Vec<P> { vec![[-5.0, -60.0], [5.0, -60.0], [6.0, 30.0], [13.0, 40.0], [13.0, 60.0], [5.0, 60.0], [5.0, 46.0], [-5.0, 46.0], [-5.0, 60.0], [-13.0, 60.0], [-13.0, 40.0], [-6.0, 30.0]] }
