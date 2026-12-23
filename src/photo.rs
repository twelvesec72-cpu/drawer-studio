//! A photo of tools on a sheet of paper: finds the sheet, and straightens the picture by it.
use image::{imageops::FilterType, Rgb, RgbImage};

pub type P = [f64; 2];
/// What the tools can lie on, in mm.
pub const SHEETS: [(&str, [f64; 2]); 4] = [
    ("Letter paper, 8 1/2 × 11 in", [215.9, 279.4]),
    ("Index card, 3 × 5 in", [76.2, 127.0]),
    ("Index card, 4 × 6 in", [101.6, 152.4]),
    ("Index card, 5 × 8 in", [127.0, 203.2]),
];
/// Pixels to a millimetre once straightened, and how much is kept round the sheet.
pub const PX: f64 = 4.0;
pub const MARGIN: f64 = 50.0;

pub fn read(data: &[u8]) -> Result<RgbImage, String> {
    use image::ImageDecoder;
    if data.len() > 12 && &data[4..8] == b"ftyp" && [&b"heic"[..], b"heix", b"mif1", b"hevc", b"msf1"].contains(&&data[8..12]) {
        return Err("This is an iPhone HEIC photo. Save it as a JPG first.".into());
    }
    let bad = "That file is not a photo I can read. Use a JPG, PNG or WebP.";
    let mut dec = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().map_err(|_| bad)?.into_decoder().map_err(|_| bad)?;
    let (w, h) = dec.dimensions();
    if w as u64 * h as u64 > 120_000_000 { return Err("That photo is too big. 100 megapixels is the most.".into()); }
    if w.min(h) < 300 { return Err("That photo is too small to trace.".into()); }
    let turn = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).map_err(|_| bad)?;
    img.apply_orientation(turn);
    Ok(img.to_rgb8())
}

fn sub(a: P, b: P) -> P { [a[0] - b[0], a[1] - b[1]] }
fn cross(a: P, b: P) -> f64 { a[0] * b[1] - a[1] * b[0] }
fn far(a: P, b: P) -> f64 { (a[0] - b[0]).hypot(a[1] - b[1]) }
fn area(p: &[P]) -> f64 { (0..p.len()).map(|i| cross(p[i], p[(i + 1) % p.len()])).sum::<f64>().abs() / 2.0 }
/// Where the line through a and b meets the one through c and d.
fn meet(a: P, b: P, c: P, d: P) -> Option<P> {
    let (r, s) = (sub(b, a), sub(d, c));
    let k = cross(r, s);
    if k.abs() < 1e-9 * (r[0].hypot(r[1]) * s[0].hypot(s[1])).max(1e-12) { return None; }
    let t = cross(sub(c, a), s) / k;
    Some([a[0] + t * r[0], a[1] + t * r[1]])
}
fn hull(mut p: Vec<P>) -> Vec<P> {
    p.sort_by(|a, b| a.partial_cmp(b).unwrap());
    p.dedup();
    let mut out: Vec<P> = Vec::new();
    for pass in 0..2 {
        let start = out.len();
        for i in 0..p.len() {
            let q = if pass == 0 { p[i] } else { p[p.len() - 1 - i] };
            while out.len() >= start + 2 && cross(sub(out[out.len() - 1], out[out.len() - 2]), sub(q, out[out.len() - 2])) <= 0.0 { out.pop(); }
            out.push(q);
        }
        out.pop();
    }
    out
}
/// The four-sided shape that a hull fits in most closely: sides are dropped one by one,
/// each time the one whose neighbours can be run on to meet with the least added.
fn quad(mut h: Vec<P>) -> Option<[P; 4]> {
    while h.len() > 4 {
        let n = h.len();
        let (_, i, q) = (0..n).filter_map(|i| {
            let (a, b, c, d) = (h[(i + n - 1) % n], h[i], h[(i + 1) % n], h[(i + 2) % n]);
            let q = meet(a, b, c, d)?;
            // It has to lie outside, past both.
            let ok = cross(sub(c, b), sub(q, b)) < 0.0;
            ok.then(|| (area(&[b, q, c]), i, q))
        }).min_by(|a, b| a.0.total_cmp(&b.0))?;
        h[i] = q;
        h.remove((i + 1) % n);
    }
    h.try_into().ok()
}
/// Top left first, then clockwise as seen.
fn order(q: [P; 4]) -> [P; 4] {
    let c = [q.iter().map(|p| p[0]).sum::<f64>() / 4.0, q.iter().map(|p| p[1]).sum::<f64>() / 4.0];
    let mut v = q.to_vec();
    v.sort_by(|a, b| (a[1] - c[1]).atan2(a[0] - c[0]).total_cmp(&(b[1] - c[1]).atan2(b[0] - c[0])));
    let k = (0..4).min_by(|a, b| (v[*a][0] + v[*a][1]).total_cmp(&(v[*b][0] + v[*b][1]))).unwrap();
    v.rotate_left(k);
    [v[0], v[1], v[2], v[3]]
}

/// Colour at a point between pixels.
fn at(img: &RgbImage, p: P) -> [f64; 3] {
    let (w, h) = img.dimensions();
    let (x, y) = (p[0].clamp(0.0, w as f64 - 1.001), p[1].clamp(0.0, h as f64 - 1.001));
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let g = |dx: u32, dy: u32| img.get_pixel(x0 as u32 + dx, y0 as u32 + dy).0;
    let (a, b, c, d) = (g(0, 0), g(1, 0), g(0, 1), g(1, 1));
    std::array::from_fn(|k| (a[k] as f64 * (1.0 - fx) + b[k] as f64 * fx) * (1.0 - fy) + (c[k] as f64 * (1.0 - fx) + d[k] as f64 * fx) * fy)
}

/// Moves each side onto the strongest edge within `reach` of it. Also says how much of the
/// weakest side had one.
fn snap(img: &RgbImage, q: [P; 4], reach: f64) -> ([P; 4], f64) {
    let mut lines = Vec::new();
    let mut weakest = 1.0f64;
    let c = [q.iter().map(|p| p[0]).sum::<f64>() / 4.0, q.iter().map(|p| p[1]).sum::<f64>() / 4.0];
    let (w, h) = img.dimensions();
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let len = far(a, b).max(1.0);
        let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        let mut out = [dir[1], -dir[0]];
        if (a[0] - c[0]) * out[0] + (a[1] - c[1]) * out[1] < 0.0 { out = [-out[0], -out[1]]; }
        let mut found: Vec<P> = Vec::new(); // along the side, and off it
        let n = 80;
        for k in 0..n {
            let s = (0.03 + 0.94 * (k as f64 + 0.5) / n as f64) * len;
            let on = |t: f64| [a[0] + dir[0] * s + out[0] * t, a[1] + dir[1] * s + out[1] * t];
            let step = (reach / 16.0).max(0.5);
            let g = (3.0 * step).max(2.0);
            let mut best = (0.0, 0.0);
            let m = (reach / step) as i32;
            for j in -m..=m {
                let t = j as f64 * step;
                let p = on(t);
                if p[0] < g || p[1] < g || p[0] > w as f64 - g || p[1] > h as f64 - g { continue; }
                // Inside is the paper: brighter than what is outside, or at least greyer.
                let (i1, o1) = (at(img, on(t - g)), at(img, on(t + g)));
                let light = |c: [f64; 3]| c.iter().fold(255.0f64, |m, x| m.min(*x));
                let d = (light(i1) - light(o1)).max(0.0) * (1.0 - 0.3 * (t / reach).abs());
                if d > best.0 { best = (d, t); }
            }
            if best.0 > 14.0 { found.push([s, best.1]); }
        }
        weakest = weakest.min(found.len() as f64 / n as f64);
        if found.len() < 12 { lines.push((a, b)); weakest = 0.0; continue; }
        // The line most of them agree on, then the best one through those.
        let tol = (reach / 10.0).max(1.0);
        let mut best = (0, 0.0, 0.0);
        for i in 0..found.len() {
            for j in (i + found.len() / 6 + 1)..found.len() {
                let (p, r) = (found[i], found[j]);
                let k = (r[1] - p[1]) / (r[0] - p[0]).max(1e-6);
                let m = p[1] - k * p[0];
                let n = found.iter().filter(|q| (q[1] - k * q[0] - m).abs() < tol).count();
                if n > best.0 { best = (n, k, m); }
            }
        }
        let (mut k, mut m) = (best.1, best.2);
        for _ in 0..4 {
            let near: Vec<&P> = found.iter().filter(|q| (q[1] - k * q[0] - m).abs() < tol).collect();
            let n = near.len() as f64;
            if n < 6.0 { break; }
            let (mx, my) = (near.iter().map(|q| q[0]).sum::<f64>() / n, near.iter().map(|q| q[1]).sum::<f64>() / n);
            let v = near.iter().map(|q| (q[0] - mx).powi(2)).sum::<f64>().max(1e-9);
            k = near.iter().map(|q| (q[0] - mx) * (q[1] - my)).sum::<f64>() / v;
            m = my - k * mx;
        }
        weakest = weakest.min(found.iter().filter(|q| (q[1] - k * q[0] - m).abs() < tol).count() as f64 / 80.0);
        let p = |s: f64| { let t = k * s + m; [a[0] + dir[0] * s + out[0] * t, a[1] + dir[1] * s + out[1] * t] };
        lines.push((p(0.0), p(len)));
    }
    let r: Option<Vec<P>> = (0..4).map(|i| { let (a, b) = (lines[(i + 3) % 4], lines[i]); meet(a.0, a.1, b.0, b.1) }).collect();
    match r { Some(r) => ([r[0], r[1], r[2], r[3]], weakest), None => (q, 0.0) }
}

/// The sheet's corners in the photo, top left first and clockwise. None if it is not clear.
pub fn find_paper(img: &RgbImage) -> Option<[P; 4]> {
    let (w, h) = img.dimensions();
    let k = 640.0 / w.max(h) as f64;
    let (sw, sh) = ((w as f64 * k).round() as u32, (h as f64 * k).round() as u32);
    let small = image::imageops::resize(img, sw, sh, FilterType::Triangle);
    let (sw, sh) = (sw as usize, sh as usize);
    // The darkest channel is high only for what is both light and grey, like paper.
    let low: Vec<u8> = small.pixels().map(|p| *p.0.iter().min().unwrap()).collect();
    let mut best: Option<(f64, [P; 4])> = None;
    for t in (60..=235).step_by(7) {
        let mut seen = vec![false; sw * sh];
        let mut parts: Vec<(usize, Vec<P>)> = Vec::new();
        for s in 0..sw * sh {
            if seen[s] || low[s] < t { continue; }
            let (mut stack, mut n) = (vec![s], 0usize);
            seen[s] = true;
            // The ends of each row are all the hull needs.
            let mut ends = vec![(usize::MAX, 0usize); sh];
            while let Some(i) = stack.pop() {
                n += 1;
                let (x, y) = (i % sw, i / sw);
                ends[y] = (ends[y].0.min(x), ends[y].1.max(x));
                for (ok, j) in [(x > 0, i.wrapping_sub(1)), (x + 1 < sw, i + 1), (y > 0, i.wrapping_sub(sw)), (y + 1 < sh, i + sw)] {
                    if ok && !seen[j] && low[j] >= t { seen[j] = true; stack.push(j); }
                }
            }
            if n < sw * sh / 200 { continue; }
            let pts: Vec<P> = ends.iter().enumerate().filter(|e| e.1 .0 != usize::MAX).flat_map(|(y, e)| [[e.0 as f64, y as f64], [e.1 as f64, y as f64]]).collect();
            parts.push((n, pts));
        }
        // A tool lying right across cuts the sheet in two, so pieces are tried together as well.
        parts.sort_by_key(|p| std::cmp::Reverse(p.0));
        let mut sets: Vec<Vec<P>> = parts.iter().filter(|p| p.0 >= sw * sh / 40).map(|p| p.1.clone()).collect();
        for n in 2..=parts.len().min(5) { sets.push(parts[..n].iter().flat_map(|p| p.1.clone()).collect()); }
        for pts in sets {
            let hull = hull(pts);
            let full = area(&hull);
            let Some(q) = quad(hull) else { continue };
            // The hull of a sheet nearly fills its own four-sided shape.
            if full < 0.88 * area(&q) { continue; }
            let q = order(q);
            let side: Vec<f64> = (0..4).map(|i| far(q[i], q[(i + 1) % 4])).collect();
            let shape = (side[0] + side[2]).min(side[1] + side[3]) / (side[0] + side[2]).max(side[1] + side[3]);
            if shape < 0.45 { continue; }
            let (q, _) = snap(&small, q, 14.0);
            let (q, good) = snap(&small, q, 5.0);
            if area(&q) < 0.03 * (sw * sh) as f64 { continue; }
            let score = good * (0.6 + 0.4 * (area(&q) / (sw * sh) as f64).min(1.0).sqrt());
            if good > 0.5 && best.as_ref().is_none_or(|b| score > b.0) { best = Some((score, q)); }
        }
    }
    let q = best?.1.map(|p| [(p[0] + 0.5) / k - 0.5, (p[1] + 0.5) / k - 0.5]);
    let (q, _) = snap(img, q, 2.5 / k);
    Some(order(snap(img, q, (0.8 / k).max(3.0)).0))
}

/// The projection that takes four points to four others.
pub fn projection(from: [P; 4], to: [P; 4]) -> Option<[f64; 9]> {
    let mut m = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let ([x, y], [u, v]) = (from[i], to[i]);
        m[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        m[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    for c in 0..8 {
        let p = (c..8).max_by(|a, b| m[*a][c].abs().total_cmp(&m[*b][c].abs())).unwrap();
        if m[p][c].abs() < 1e-12 { return None; }
        m.swap(c, p);
        for r in 0..8 {
            if r == c { continue; }
            let f = m[r][c] / m[c][c];
            for k in c..9 { m[r][k] -= f * m[c][k]; }
        }
    }
    let mut h = [1.0; 9];
    for i in 0..8 { h[i] = m[i][8] / m[i][i]; }
    Some(h)
}
pub fn apply(h: &[f64; 9], p: P) -> P {
    let z = h[6] * p[0] + h[7] * p[1] + h[8];
    [(h[0] * p[0] + h[1] * p[1] + h[2]) / z, (h[3] * p[0] + h[4] * p[1] + h[5]) / z]
}
/// The photo seen from straight above.
pub struct Flat {
    pub img: RgbImage,
    /// The sheet as it lies, in mm.
    pub paper: [f64; 2],
}
pub fn straighten(img: &RgbImage, c: [P; 4], sheet: [f64; 2]) -> Option<Flat> {
    let (across, down) = (far(c[0], c[1]) + far(c[3], c[2]), far(c[1], c[2]) + far(c[0], c[3]));
    let paper = if across > down { [sheet[1], sheet[0]] } else { sheet };
    let [w, d] = paper;
    let h = projection([[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]], c)?;
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    let (ow, oh) = (((w + 2.0 * MARGIN) * PX) as u32, ((d + 2.0 * MARGIN) * PX) as u32);
    let mut out = RgbImage::new(ow, oh);
    for (x, y, p) in out.enumerate_pixels_mut() {
        let mut sum = [0.0; 3];
        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let q = apply(&h, [(x as f64 + dx) / PX - MARGIN, (y as f64 + dy) / PX - MARGIN]);
            // Nothing was photographed there.
            let c = if q[0] < -0.5 || q[1] < -0.5 || q[0] > iw - 0.5 || q[1] > ih - 0.5 { [128.0; 3] } else { at(img, q) };
            for k in 0..3 { sum[k] += c[k] / 4.0; }
        }
        *p = Rgb(sum.map(|v| v.round() as u8));
    }
    Some(Flat { img: out, paper })
}
/// The same from corners placed by hand, in any order. None if they are not the corners of a sheet.
pub fn flat(img: &RgbImage, c: [P; 4], sheet: [f64; 2]) -> Option<Flat> {
    let c = order(c);
    // Every corner has to turn the same way, and by more than a hair.
    let turn = |i: usize| { let (a, b, d) = (c[i], c[(i + 1) % 4], c[(i + 2) % 4]); cross(sub(b, a), sub(d, b)) / (far(a, b) * far(b, d)).max(1e-9) };
    if (0..4).any(|i| turn(i) < 0.1 || far(c[i], c[(i + 1) % 4]) < 60.0) { return None; }
    straighten(img, c, sheet)
}
