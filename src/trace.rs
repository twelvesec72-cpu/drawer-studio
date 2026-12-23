//! Outlines of the tools on a straightened photo.
use crate::{net::Net, photo::{Flat, MARGIN, PX}};
use image::{imageops::FilterType, Luma, RgbImage};
use std::{cmp::Reverse, collections::BinaryHeap};
use tract_onnx::prelude::*;

type Map = image::ImageBuffer<Luma<f32>, Vec<f32>>;
pub struct Model { pub net: Net, pub size: usize, pub sharp: bool }
/// The network inside the app. Read once, the first time it is needed.
pub fn small() -> Result<&'static Model, String> {
    static ONE: std::sync::OnceLock<Result<Model, String>> = std::sync::OnceLock::new();
    ONE.get_or_init(|| { cores(); Ok(Model { net: crate::net::load(include_bytes!("../assets/u2netp.onnx"), 320).map_err(|e| e.to_string())?, size: 320, sharp: false }) }).as_ref().map_err(Clone::clone)
}
/// The bigger one, from its file.
pub fn big(file: &std::path::Path) -> Result<Model, String> {
    let data = std::fs::read(file).map_err(|e| format!("The sharper tracing file could not be read: {e}"))?;
    if !crate::sharper::right(&data) { return Err("The sharper tracing file is damaged. Turn it off, or delete it and download it again.".into()); }
    cores();
    Ok(Model { net: crate::net::load(&data, 1024).map_err(|e| e.to_string())?, size: 1024, sharp: true })
}
fn cores() {
    use tract_linalg::multithread::{set_default_executor, Executor};
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| set_default_executor(Executor::multithread(std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8))));
}
#[derive(Clone, Debug)]
pub struct Found {
    /// In mm on the sheet, y up: the outside first, then any holes.
    pub loops: Vec<Vec<[f64; 2]>>,
    /// The network was not sure, so shadow may have been traced too.
    pub unsure: bool,
}

/// How sure the network is that each pixel is a tool, 0 to 1. Also the most sure it was at all.
fn guess(m: &Model, img: &RgbImage) -> Result<(Map, f32), String> {
    let n = m.size;
    let small = image::imageops::resize(img, n as u32, n as u32, FilterType::Triangle);
    let top = small.pixels().flat_map(|p| p.0).max().unwrap_or(255).max(1) as f32;
    let (mean, dev) = if m.sharp { ([0.5; 3], [1.0; 3]) } else { ([0.485, 0.456, 0.406], [0.229, 0.224, 0.225]) };
    let t = tract_ndarray::Array4::from_shape_fn((1, 3, n, n), |(_, c, y, x)| (small.get_pixel(x as u32, y as u32).0[c] as f32 / top - mean[c]) / dev[c]);
    let out = m.net.run(tvec!(Tensor::from(t).into())).map_err(|e| e.to_string())?;
    let v = out[0].as_slice::<f32>().map_err(|e| e.to_string())?;
    let hi = v.iter().fold(0f32, |m, x| m.max(*x));
    let map = Map::from_fn(n as u32, n as u32, |x, y| Luma([(v[y as usize * n + x as usize] / hi.max(0.2)).clamp(0.0, 1.0)]));
    Ok((image::imageops::resize(&map, img.width(), img.height(), FilterType::Triangle), hi))
}

/// The light on bare paper, as a smooth surface through the brightest parts: per channel.
struct Light { k: [[f64; 10]; 3], w: f64, h: f64 }
fn terms(x: f64, y: f64) -> [f64; 10] { [1.0, x, y, x * x, x * y, y * y, x * x * x, x * x * y, x * y * y, y * y * y] }
impl Light {
    fn at(&self, x: usize, y: usize) -> [f64; 3] {
        let t = terms(2.0 * x as f64 / self.w - 1.0, 2.0 * y as f64 / self.h - 1.0);
        self.k.map(|k| (0..10).map(|i| k[i] * t[i]).sum::<f64>().max(8.0))
    }
    fn of(img: &RgbImage) -> Self {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let cell = 16;
        let mut pts: Vec<([f64; 10], [f64; 3])> = Vec::new();
        for cy in 0..h / cell { for cx in 0..w / cell {
            let mut c: Vec<[u8; 3]> = (0..cell * cell).step_by(3).map(|i| img.get_pixel((cx * cell + i % cell) as u32, (cy * cell + i / cell) as u32).0).collect();
            c.sort_by_key(|p| p.iter().map(|v| *v as u32).sum::<u32>());
            let p = c[c.len() * 7 / 10];
            pts.push((terms(2.0 * (cx as f64 + 0.5) * cell as f64 / w as f64 - 1.0, 2.0 * (cy as f64 + 0.5) * cell as f64 / h as f64 - 1.0), p.map(|v| v as f64)));
        } }
        let sum = |p: &[f64; 3]| p.iter().sum::<f64>();
        let mut all: Vec<f64> = pts.iter().map(|p| sum(&p.1)).collect();
        all.sort_by(f64::total_cmp);
        // Start from the light half, then keep whatever the surface explains.
        let bright = all[all.len() * 3 / 4] * 0.72;
        let mut keep: Vec<bool> = pts.iter().map(|p| sum(&p.1) > bright).collect();
        let mut l = Light { k: [[0.0; 10]; 3], w: w as f64, h: h as f64 };
        for round in 0..8 {
            for c in 0..3 {
                let mut m = [[0.0f64; 11]; 10];
                for (p, _) in pts.iter().zip(&keep).filter(|k| *k.1) {
                    for i in 0..10 { for j in 0..10 { m[i][j] += p.0[i] * p.0[j]; } m[i][10] += p.0[i] * p.1[c]; }
                }
                for (i, r) in m.iter_mut().enumerate() { r[i] += 0.02 * keep.len() as f64 * if i > 5 { 0.05 } else if i > 0 { 0.002 } else { 0.0 } + 1e-9; }
                for a in 0..10 {
                    let p = (a..10).max_by(|x, y| m[*x][a].abs().total_cmp(&m[*y][a].abs())).unwrap();
                    m.swap(a, p);
                    for r in 0..10 { if r != a { let f = m[r][a] / m[a][a]; for k in a..11 { m[r][k] -= f * m[a][k]; } } }
                }
                for i in 0..10 { l.k[c][i] = m[i][10] / m[i][i]; }
            }
            let slack = if round < 4 { 0.12 } else { 0.07 };
            keep = pts.iter().map(|p| (0..3).all(|c| {
                let e: f64 = (0..10).map(|i| l.k[c][i] * p.0[i]).sum::<f64>().max(8.0);
                (p.1[c] / e - 1.0).abs() < slack
            })).collect();
            if keep.iter().filter(|k| **k).count() < 30 { break; }
        }
        l
    }
}

struct Grid { w: usize, h: usize }
impl Grid {
    fn near(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = (i % self.w, i / self.w);
        [(x > 0, i.wrapping_sub(1)), (x + 1 < self.w, i + 1), (y > 0, i.wrapping_sub(self.w)), (y + 1 < self.h, i + self.w)].into_iter().filter(|n| n.0).map(|n| n.1)
    }
    /// Distance in pixels, near enough, to the closest marked one.
    fn far(&self, mark: impl Fn(usize) -> bool) -> Vec<f32> {
        let (w, h) = (self.w, self.h);
        let mut d: Vec<f32> = (0..w * h).map(|i| if mark(i) { 0.0 } else { 1e9 }).collect();
        for back in [false, true] {
            for n in 0..w * h {
                let i = if back { w * h - 1 - n } else { n };
                let (x, y) = ((i % w) as i64, (i / w) as i64);
                let s = if back { 1 } else { -1 };
                for (dx, dy, c) in [(s, 0, 1.0), (0, s, 1.0), (s, s, 1.4142), (-s, s, 1.4142)] {
                    let (a, b) = (x + dx, y + dy);
                    if a >= 0 && b >= 0 && a < w as i64 && b < h as i64 { d[i] = d[i].min(d[b as usize * w + a as usize] + c); }
                }
            }
        }
        d
    }
    fn blobs(&self, on: &[bool]) -> Vec<Vec<usize>> {
        let mut seen = vec![false; on.len()];
        let mut out = Vec::new();
        for s in 0..on.len() {
            if !on[s] || seen[s] { continue; }
            seen[s] = true;
            let (mut b, mut k) = (vec![s], 0);
            while k < b.len() { for j in self.near(b[k]) { if on[j] && !seen[j] { seen[j] = true; b.push(j); } } k += 1; }
            out.push(b);
        }
        out
    }
}

/// Lines round everything above half, by marching squares; clockwise or not says hole or not.
fn contours(v: &[f32], w: usize, h: usize) -> Vec<Vec<[f64; 2]>> {
    let at = |x: usize, y: usize| if x == 0 || y == 0 || x > w || y > h { 0.0 } else { v[(y - 1) * w + x - 1] };
    // Each cell edge is named by its cell and side; a line leaves by one and enters the next.
    let mut next: std::collections::HashMap<(usize, usize, bool), (usize, usize, bool)> = Default::default();
    let mut place: std::collections::HashMap<(usize, usize, bool), [f64; 2]> = Default::default();
    for y in 0..=h { for x in 0..=w {
        let c = [at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)];
        let on = c.map(|v| v > 0.5);
        if on.iter().all(|o| *o) || on.iter().all(|o| !*o) { continue; }
        let mix = |a: f32, b: f32| ((0.5 - a) / (b - a)) as f64;
        // Top, right, bottom, left: `true` for an edge that runs down.
        let key = [(x, y, false), (x + 1, y, true), (x, y + 1, false), (x, y, true)];
        let pt = |k: usize| match k { 0 => [x as f64 + mix(c[0], c[1]), y as f64], 1 => [x as f64 + 1.0, y as f64 + mix(c[1], c[2])], 2 => [x as f64 + mix(c[3], c[2]), y as f64 + 1.0], _ => [x as f64, y as f64 + mix(c[0], c[3])] };
        // Walk with the filled side on the right.
        let mut go = |a: usize, b: usize| { next.insert(key[a], key[b]); place.insert(key[a], pt(a)); place.insert(key[b], pt(b)); };
        match on.iter().enumerate().map(|(i, o)| (*o as u8) << i).sum::<u8>() {
            1 => go(0, 3), 2 => go(1, 0), 3 => go(1, 3), 4 => go(2, 1), 5 => { go(0, 3); go(2, 1) } 6 => go(2, 0), 7 => go(2, 3),
            8 => go(3, 2), 9 => go(0, 2), 10 => { go(1, 0); go(3, 2) } 11 => go(1, 2), 12 => go(3, 1), 13 => go(0, 1), _ => go(3, 0),
        }
    } }
    let mut out = Vec::new();
    let mut starts: Vec<_> = next.keys().copied().collect();
    starts.sort();
    for s in starts {
        let mut l = Vec::new();
        let mut k = s;
        while let Some(n) = next.remove(&k) { let p = place[&k]; l.push([p[0] - 0.5, p[1] - 0.5]); k = n; }
        if l.len() > 8 { out.push(l); }
    }
    out
}
fn signed(p: &[[f64; 2]]) -> f64 { (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a[0] * b[1] - a[1] * b[0] }).sum::<f64>() / 2.0 }
/// Drops points that lie within `tol` of the line without them.
pub fn simplify(p: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if p.len() < 5 { return p.to_vec(); }
    let far = |a: usize| (0..p.len()).max_by(|i, j| (p[*i][0] - p[a][0]).hypot(p[*i][1] - p[a][1]).total_cmp(&(p[*j][0] - p[a][0]).hypot(p[*j][1] - p[a][1]))).unwrap();
    let a = far(0);
    let b = far(a);
    let (a, b) = (a.min(b), a.max(b));
    let ring: Vec<[f64; 2]> = p[a..].iter().chain(&p[..=a]).copied().collect();
    let mut keep = vec![false; ring.len()];
    let m = b - a;
    for i in [0, m, ring.len() - 1] { keep[i] = true; }
    let mut todo = vec![(0, m), (m, ring.len() - 1)];
    while let Some((i, j)) = todo.pop() {
        if j < i + 2 { continue; }
        let (s, e) = (ring[i], ring[j]);
        let d = [e[0] - s[0], e[1] - s[1]];
        let l = d[0].hypot(d[1]).max(1e-9);
        let (k, off) = (i + 1..j).map(|k| (k, ((ring[k][0] - s[0]) * d[1] - (ring[k][1] - s[1]) * d[0]).abs() / l)).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        if off > tol { keep[k] = true; todo.push((i, k)); todo.push((k, j)); }
    }
    ring[..ring.len() - 1].iter().zip(&keep).filter(|k| *k.1).map(|k| *k.0).collect()
}

/// The shadow a tool throws: smooth, paper-coloured, reaching bare paper, and clearly paler than the
/// tool itself. Also how dark something has to be to be tool for certain.
fn shadow(s: &Grid, on: &dyn Fn(usize) -> bool, look: &dyn Fn(usize) -> [f32; 2], feel: &dyn Fn(usize) -> [f32; 2], p: &[f32]) -> (Vec<bool>, f32) {
    let n = s.w * s.h;
    let none = (vec![false; n], 0.66);
    // Where darkness splits best in two.
    let mut bins = [0f64; 50];
    let mut all = 0.0;
    for i in (0..n).filter(|i| on(*i)) { all += 1.0; let l = look(i); if l[1] < 0.2 && l[0] > 0.0 { bins[((l[0] * 50.0) as usize).min(49)] += 1.0; } }
    let (sum, total) = (bins.iter().enumerate().map(|(k, b)| k as f64 * b).sum::<f64>(), bins.iter().sum::<f64>());
    let (mut a, mut m, mut best) = (0.0, 0.0, (0.0, 0, 0.0, 0.0));
    for k in 0..49 {
        a += bins[k];
        m += k as f64 * bins[k];
        if a < 1.0 || total - a < 1.0 { continue; }
        let (lo, hi) = (m / a, (sum - m) / (total - a));
        let v = a * (total - a) * (hi - lo) * (hi - lo);
        if v > best.0 { best = (v, k + 1, lo / 50.0, hi / 50.0); }
    }
    let (cut, lo, hi) = (best.1 as f32 / 50.0, best.2, best.3);
    // Where it does not split, only the network's word counts.
    let cut = if hi - lo < 0.17 || lo > 0.5 { 0.0 } else { cut };
    let pale: Vec<bool> = (0..n).map(|i| { let l = look(i); on(i) && l[0] > 0.05 && l[0] < 0.68 && l[1] < 0.18 && feel(i)[0] < 0.016 && feel(i)[1] > -0.03 }).collect();
    let paper = s.far(|i| !on(i));
    let mut out = vec![false; n];
    let mut lost = 0;
    for b in s.blobs(&pale) {
        if (b.len() as f64) < 2.0 * PX * PX { continue; }
        let edge: Vec<&usize> = b.iter().filter(|i| s.near(**i).any(|j| !pale[j])).collect();
        let open = edge.iter().filter(|i| paper[***i] < 14.0).count();
        if (open as f64) < 0.2 * edge.len() as f64 { continue; }
        // Paler than the tool, or something the network does not take for one.
        let mean = |f: &dyn Fn(usize) -> f32| b.iter().map(|i| f(*i)).sum::<f32>() / b.len() as f32;
        if mean(&|i| look(i)[0]) >= cut && mean(&|i| p[i]) > 0.4 { continue; }
        lost += b.len();
        for i in b { out[i] = true; }
    }
    // Something that would be nearly all shadow is a pale tool instead.
    if lost as f64 > 0.7 * all { return none; }
    (out, if cut > 0.0 { (cut + 0.08).clamp(0.4, 0.66) } else { 0.66 })
}

/// Everything on the sheet that is not paper, one outline for each tool, biggest first.
pub fn trace(f: &Flat, m: &Model) -> Result<Vec<Found>, String> {
    // A hair inside the sheet's edge, where there is only paper and tools.
    let inset = 0.0;
    let from = ((MARGIN + inset) * PX) as u32;
    let (sw, sh) = (((f.paper[0] - 2.0 * inset) * PX) as u32, ((f.paper[1] - 2.0 * inset) * PX) as u32);
    let img = image::imageops::crop_imm(&f.img, from, from, sw, sh).to_image();
    let g = Grid { w: sw as usize, h: sh as usize };
    let light = Light::of(&img);
    // On a card the tools are small too.
    let least = if f.paper[0].min(f.paper[1]) < 150.0 { 20.0 } else { 60.0 };
    let soft = image::imageops::blur(&img, 0.8);
    // How much lighter or darker, and how much differently coloured, than the paper there.
    let look: Vec<[f32; 2]> = (0..g.w * g.h).map(|i| {
        let l = light.at(i % g.w, i / g.w);
        let p = soft.get_pixel((i % g.w) as u32, (i / g.w) as u32).0;
        let r: [f64; 3] = std::array::from_fn(|c| p[c] as f64 / l[c]);
        let mean = (r[0] + r[1] + r[2]) / 3.0;
        [(1.0 - mean) as f32, (r.iter().fold(0f64, |m, v| m.max((v - mean).abs())) / mean.max(0.15)) as f32]
    }).collect();
    // How rough the surface is there, and how warm: shadow is smooth, and never bluer than the paper.
    let feel: Vec<[f32; 2]> = {
        let rel: Vec<[f32; 2]> = (0..g.w * g.h).map(|i| {
            let l = light.at(i % g.w, i / g.w);
            let p = img.get_pixel((i % g.w) as u32, (i / g.w) as u32).0;
            let r: [f32; 3] = std::array::from_fn(|c| p[c] as f32 / l[c] as f32);
            let mean = (r[0] + r[1] + r[2]) / 3.0;
            [mean, (r[0] - r[2]) / mean.max(0.1)]
        }).collect();
        // Sums over squares, so that every place costs the same.
        let mut sums = vec![[0f64; 3]; (g.w + 1) * (g.h + 1)];
        for y in 0..g.h { let mut row = [0f64; 3]; for x in 0..g.w {
            let [m, t] = rel[y * g.w + x];
            for (r, v) in row.iter_mut().zip([m as f64, (m * m) as f64, t as f64]) { *r += v; }
            for k in 0..3 { sums[(y + 1) * (g.w + 1) + x + 1][k] = sums[y * (g.w + 1) + x + 1][k] + row[k]; }
        } }
        (0..g.w * g.h).map(|i| {
            let (x, y) = (i % g.w, i / g.w);
            let (x0, y0, x1, y1) = (x.saturating_sub(3), y.saturating_sub(3), (x + 4).min(g.w), (y + 4).min(g.h));
            let n = ((x1 - x0) * (y1 - y0)) as f64;
            let at = |k: usize| (sums[y1 * (g.w + 1) + x1][k] - sums[y0 * (g.w + 1) + x1][k] - sums[y1 * (g.w + 1) + x0][k] + sums[y0 * (g.w + 1) + x0][k]) / n;
            [(at(1) - at(0) * at(0)).max(0.0).sqrt() as f32, at(2) as f32]
        }).collect()
    };
    let odd: Vec<bool> = look.iter().map(|l| l[0] > 0.17 || l[0] < -0.25 || l[1] > 0.10).collect();
    // A sheet that curls does not quite reach its straight edges: a sliver there is not a tool.
    let mut odd = odd;
    let deep = (5.0 * PX) as usize;
    let rim = (1.0 * PX) as usize;
    let mut strip = |n: usize, long: usize, at: &dyn Fn(usize, usize) -> usize| {
        let runs: Vec<usize> = (0..long).map(|a| (0..n).take(deep + 1).skip_while(|d| *d < rim && !odd[at(a, *d)]).take_while(|d| odd[at(a, *d)]).last().map_or(0, |d| d + 1)).collect();
        for (a, r) in runs.iter().enumerate() { if *r <= deep { for d in 0..*r { odd[at(a, d)] = false; } } }
    };
    strip(g.h, g.w, &|a, d| d * g.w + a);
    strip(g.h, g.w, &|a, d| (g.h - 1 - d) * g.w + a);
    strip(g.w, g.h, &|a, d| a * g.w + d);
    strip(g.w, g.h, &|a, d| a * g.w + g.w - 1 - d);
    let bare = |i: usize| { let (x, y) = (i % g.w, i / g.w); let e = x.min(y).min(g.w - 1 - x).min(g.h - 1 - y); e < deep };
    let odd = odd;
    // Opened by half a millimetre: creases and specks go, thin shafts stay.
    let gone = g.far(|i| !odd[i]);
    let core = g.far(|i| gone[i] > 0.4 * PX as f32);
    let odd: Vec<bool> = (0..odd.len()).map(|i| core[i] < 0.9 * PX as f32 && odd[i]).collect();
    // The whole sheet at once: good at telling shadow, but it can miss a tool among several.
    let (whole, _) = guess(m, &img)?;
    let odd: Vec<bool> = (0..odd.len()).map(|i| odd[i] || whole.as_raw()[i] > 0.7 && !bare(i)).collect();
    // Parts within 2 mm of each other are one tool: glare can split it.
    let near = g.far(|i| odd[i]);
    let wide: Vec<bool> = near.iter().map(|d| *d < 1.0 * PX as f32).collect();
    let mut found: Vec<(f64, Found)> = Vec::new();
    let mut blobs = g.blobs(&wide);
    // A pale grey patch that the network sees nothing in is a shadow or a crease.
    blobs.retain(|b| {
        let on: Vec<usize> = b.iter().copied().filter(|i| odd[*i]).collect();
        let mean = |k: usize| on.iter().map(|i| look[*i][k] as f64).sum::<f64>() / on.len().max(1) as f64;
        let seen = on.iter().filter(|i| whole.as_raw()[**i] > 0.5).count();
        let soft = on.iter().filter(|i| feel[**i][0] < 0.02 && feel[**i][1] > -0.04).count();
        // In the corner of a photo the light falls off, and the paper curls.
        let side = on.iter().any(|i| bare(*i));
        !(seen * 20 < on.len() && mean(0) < 0.45 && mean(1) < 0.22 && (side || soft * 2 > on.len()))
    });
    let mut kept = vec![false; g.w * g.h];
    for i in blobs.iter().flatten() { kept[*i] = true; }
    for b in blobs {
        let real = b.iter().filter(|i| odd[**i]).count() as f64 / (PX * PX);
        if real < least { continue; }
        let (mut lo, mut hi) = ([usize::MAX; 2], [0usize; 2]);
        for i in &b { let p = [i % g.w, i / g.w]; for k in 0..2 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
        // The network sees it with room round it, and nearly square.
        let size = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1];
        let pad = (size[0].max(size[1]) as f64 * 0.12) as i64 + 24;
        let want = (size[0].max(size[1]) as f64 * 0.5) as i64;
        let cut = |k: usize, most: usize| { let more = ((want - size[k] as i64) / 2).max(0) + pad; ((lo[k] as i64 - more).max(0) as usize, ((hi[k] as i64 + more) as usize).min(most - 1)) };
        let ((x0, x1), (y0, y1)) = (cut(0, g.w), cut(1, g.h));
        let s = Grid { w: x1 - x0 + 1, h: y1 - y0 + 1 };
        let mut part = image::imageops::crop_imm(&img, x0 as u32, y0 as u32, s.w as u32, s.h as u32).to_image();
        let mut mine = vec![false; s.w * s.h];
        for i in &b { let (x, y) = (i % g.w, i / g.w); mine[(y - y0) * s.w + x - x0] = true; }
        let big = |i: usize| (i / s.w + y0) * g.w + i % s.w + x0;
        // Its neighbours are painted over with paper.
        for i in 0..mine.len() {
            if !mine[i] && kept[big(i)] {
                let l = light.at(i % s.w + x0, i / s.w + y0);
                part.put_pixel((i % s.w) as u32, (i / s.w) as u32, image::Rgb(l.map(|v| v.min(255.0) as u8)));
            }
        }
        let (sure, top) = guess(m, &part)?;
        let close = |i: usize| sure.as_raw()[i];
        let count = |f: &dyn Fn(usize) -> f32| (0..mine.len()).filter(|i| mine[*i] && odd[big(*i)] && f(*i) > 0.5).count() as f64 / (PX * PX);
        let (seen_far, seen_close) = (count(&|i| whole.as_raw()[big(i)]), count(&close));
        // Where both looks saw the tool, they have to agree.
        let both = seen_far > 0.35 * seen_close && seen_far > 0.12 * real;
        let p = |i: usize| -> f32 {
            let v = if both { (whole.as_raw()[big(i)] * close(i)).sqrt() } else { close(i) };
            // Pale and grey is as likely shadow as steel.
            let l = look[big(i)];
            if l[0] > 0.08 && l[0] < 0.38 && l[1] < 0.10 { v * v * v } else { v }
        };
        let mut p: Vec<f32> = (0..mine.len()).map(p).collect();
        let (shade, dark) = shadow(&s, &|i| mine[i] && odd[big(i)], &|i| look[big(i)], &|i| feel[big(i)], &p);
        for i in 0..p.len() { if shade[i] { p[i] = p[i].min(0.1); } }
        let p = |i: usize| p[i];
        let hit = count(&p);
        let unsure = top < 0.5 || hit < 0.25 * real;
        // A pale grey patch that the network sees nothing in is a shadow or a crease.
        let tone = |k: usize| b.iter().filter(|i| odd[**i]).map(|i| look[*i][k] as f64).sum::<f64>() / (real * PX * PX);
        let calm = b.iter().filter(|i| odd[**i] && feel[**i][0] < 0.02 && feel[**i][1] > -0.04).count() as f64 / (real * PX * PX);
        if hit < 0.05 * real && tone(0) < 0.45 && tone(1) < 0.22 && calm > 0.5 { continue; }
        // Rough and not in shadow, with some width to it: metal, print or plastic.
        let bare = s.far(|i| !mine[i] || !odd[big(i)] || shade[i] || feel[big(i)][0] < 0.022 && look[big(i)][0] < dark);
        // Seeds: what is certainly tool and what is certainly not. The rest goes to whichever
        // can reach it without crossing an edge in the picture.
        let inner = s.far(|i| p(i) < 0.5);
        let outer = s.far(|i| p(i) > 0.5);
        let seed = |i: usize| -> Option<bool> {
            let l = look[big(i)];
            if shade[i] { return Some(false); }
            if bare[i] > 5.0 { return Some(true); }
            if !mine[i] { return if p(i) < 0.5 || unsure || near[big(i)] > 12.0 * PX as f32 { Some(false) } else if p(i) > 0.8 && inner[i] > 1.5 * PX as f32 { Some(true) } else { None }; }
            if unsure { return if odd[big(i)] { Some(true) } else { None }; }
            // Very dark or strongly coloured is no shadow.
            if odd[big(i)] && (l[0] > dark || l[1] > 0.40) { return Some(true); }
            if p(i) > 0.8 && inner[i] > 1.5 * PX as f32 { return Some(true); }
            if p(i) < 0.2 && outer[i] > 2.0 * PX as f32 { return Some(false); }
            if !odd[big(i)] && l[0].abs() < 0.06 && l[1] < 0.05 && p(i) < 0.5 { return Some(false); }
            None
        };
        let mut side: Vec<Option<bool>> = vec![None; mine.len()];
        let mut cost = vec![u32::MAX; mine.len()];
        let mut heap = BinaryHeap::new();
        for i in 0..mine.len() { if let Some(v) = seed(i) { side[i] = Some(v); cost[i] = 0; heap.push(Reverse((0u32, i))); } }
        while let Some(Reverse((c, i))) = heap.pop() {
            if c > cost[i] { continue; }
            let a = soft.get_pixel((big(i) % g.w) as u32, (big(i) / g.w) as u32).0;
            for j in s.near(i) {
                let b = soft.get_pixel((big(j) % g.w) as u32, (big(j) / g.w) as u32).0;
                let step = (0..3).map(|k| (a[k] as i32 - b[k] as i32).unsigned_abs()).max().unwrap();
                // Going against the network costs a little everywhere.
                let doubt = if side[i] == Some(true) { 1.0 - p(j) } else { p(j) };
                let n = c + 2 + step * step + (doubt * 12.0) as u32;
                if n < cost[j] { cost[j] = n; side[j] = side[i]; heap.push(Reverse((n, j))); }
            }
        }
        let on: Vec<bool> = side.iter().map(|v| *v == Some(true)).collect();
        // Reflections of the paper cut slits into chrome: anything under 3 mm across is closed.
        let r = 1.5 * PX as f32;
        let out = s.far(|i| on[i]);
        let back = s.far(|i| out[i] >= r);
        let on: Vec<bool> = (0..on.len()).map(|i| on[i] || back[i] > r).collect();
        // Then hairs under 1.2 mm go: they are the rims of shadows.
        let thin = 0.6 * PX as f32;
        let within = s.far(|i| !on[i]);
        let body = s.far(|i| within[i] > thin);
        let on: Vec<bool> = (0..on.len()).map(|i| on[i] && body[i] <= thin + 0.5).collect();
        // Smoothed a little, so that the outline is not a staircase.
        let map = Map::from_fn(s.w as u32, s.h as u32, |x, y| Luma([on[y as usize * s.w + x as usize] as u8 as f32]));
        let map = image::imageops::blur(&map, 1.2);
        let loops = contours(map.as_raw(), s.w, s.h);
        let mm = |l: &Vec<[f64; 2]>| -> Vec<[f64; 2]> {
            let l: Vec<[f64; 2]> = l.iter().map(|q| [(q[0] + x0 as f64) / PX + inset, f.paper[1] - inset - (q[1] + y0 as f64) / PX]).collect();
            simplify(&l, 0.12)
        };
        let outs: Vec<&Vec<[f64; 2]>> = loops.iter().filter(|l| signed(l) > 0.0).collect();
        let outs = if outs.is_empty() { vec![] } else { outs };
        for o in outs {
            let size = signed(o).abs() / (PX * PX);
            if size < least { continue; }
            let inside = |q: [f64; 2]| { let mut c = false; for i in 0..o.len() { let (a, b) = (o[i], o[(i + 1) % o.len()]); if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] { c = !c; } } c };
            let mut all = vec![mm(o)];
            all.extend(loops.iter().filter(|l| signed(l) < 0.0 && -signed(l) / (PX * PX) > 12.0 && inside(l[0])).map(mm));
            found.push((size, Found { loops: all, unsure }));
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(found.into_iter().map(|f| f.1).collect())
}
