//! Open bins: any shape of squares, or a rectangle with dividers.
use crate::drawer::{connected, ends, is_rect, share, Drawer, Made, Make, Piece};
use crate::shape::{Label, Magnet, ROUND};
use case_studio::{solid::*, tray::Shape};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Bin {
    /// Compartments side by side, and front to back.
    pub across: i64, pub deep: i64,
    pub scoop: bool,
    /// One label, or one for each compartment with commas between.
    pub label: String,
}
impl Default for Bin { fn default() -> Self { Bin { across: 1, deep: 1, scoop: true, label: String::new() } } }

const FLOOR: f64 = 1.2;
/// The label ledge: how far it stands out, and how thick its lip is.
const LEDGE: f64 = 11.0;
const LIP: f64 = 1.6;

#[derive(Clone, PartialEq, Debug)]
pub struct Spec {
    cells: Shape, cell: [f64; 2], gap: f64, pub h: f64, wall: f64, round: f64,
    across: i64, deep: i64, scoop: bool,
    /// Ledges [x, length, back, how far out], then the lettering on them.
    ledges: Vec<[f64; 4]>, pub labels: Vec<Label>,
    magnet: Option<Magnet>, pub magnets: Vec<[f64; 2]>,
}

/// Splits squares until every part fits the bed.
fn parts(d: &Drawer, cells: &[(i64, i64)], out: &mut Vec<Shape>) {
    let e = ends(cells);
    let r = d.room(e);
    if d.fits_bed(r.w, r.d) || cells.len() == 1 { return out.push(connected(cells)); }
    let wide = r.w >= r.d;
    let mid = if wide { e[0] + e[2] / 2 } else { e[1] + e[3] / 2 };
    let (a, b): (Shape, Shape) = cells.iter().partition(|q| if wide { q.0 < mid } else { q.1 < mid });
    for mut side in [a, b] {
        while !side.is_empty() {
            let c = connected(&side);
            side.retain(|q| !c.contains(q));
            parts(d, &c, out);
        }
    }
}
pub fn make(d: &Drawer, cells: &Shape, b: &Bin) -> Made {
    let names: Vec<String> = if b.across * b.deep > 1 { b.label.split(',').map(|t| t.trim().to_string()).collect() } else { vec![b.label.trim().to_string()] };
    let name = |c: i64, r: i64| names.get((r * b.across + c) as usize).cloned().unwrap_or_default();
    let e = ends(cells);
    let mut small = false;
    let mut made = Made::default();
    let mut add = |cells: Shape, across: i64, deep: i64, names: Vec<String>| {
        let q = ends(&cells);
        let s = Spec::new(d, &cells, b.scoop, across, deep, &names, &mut small);
        made.pieces.push(Piece { top: s.h, make: Make::Bin(s), at: d.corner(q[0], q[1]), turned: None });
    };
    if is_rect(cells) {
        let Some([kx, ky]) = d.split(e) else { return Made { pieces: vec![], warn: Some("One square of the plan is bigger than your printer's bed.".into()) } };
        // Compartments are shared out between the pieces; each piece has at least one.
        let of = |n: i64, k: i64, i: i64| if n >= k { share(n, k)[i as usize] } else { (i.min(n - 1), 1) };
        for (ri, (r, nr)) in share(e[3], ky).into_iter().enumerate() {
            for (ci, (c, nc)) in share(e[2], kx).into_iter().enumerate() {
                let (c0, across) = of(b.across, kx, ci as i64);
                let (r0, deep) = of(b.deep, ky, ky - 1 - ri as i64); // labels read from the back
                let cells = (0..nr).flat_map(|y| (0..nc).map(move |x| (e[0] + c + x, e[1] + r + y))).collect();
                add(cells, across, deep, (r0..r0 + deep).flat_map(|r| (c0..c0 + across).map(move |c| (c, r))).map(|(c, r)| name(c, r)).collect());
            }
        }
    } else {
        let mut all = Vec::new();
        parts(d, cells, &mut all);
        for p in all { add(p, 1, 1, vec![b.label.trim().to_string()]); }
        if b.across * b.deep > 1 { made.warn = Some("Dividers need a rectangular bin.".into()); }
    }
    if small { made.warn = Some("A label is too long to print. Shorten it or make the bin wider.".into()); }
    made
}

impl Spec {
    fn new(d: &Drawer, cells: &Shape, scoop: bool, across: i64, deep: i64, names: &[String], small: &mut bool) -> Self {
        let e = ends(cells);
        let mut s = Spec { cells: cells.iter().map(|q| (q.0 - e[0], q.1 - e[1])).collect(), cell: d.cell(), gap: d.gap, h: d.bin_h.min(d.h), wall: d.wall, round: d.round,
            across, deep, scoop, ledges: vec![], labels: vec![], magnet: d.magnet(), magnets: vec![] };
        s.cells.sort();
        s.place_magnets();
        // The compartments labels go in: whole ones, or the widest stretch of an odd shape's back row.
        let spots: Vec<[f64; 4]> = if is_rect(cells) { s.rooms() } else {
            let back = e[3] - 1;
            let has = |c: i64| s.cells.contains(&(c, back));
            let mut run = (0, 0);
            for c in 0..e[2] { let n = (c..e[2]).take_while(|x| has(*x)).count() as i64; if n > run.1 { run = (c, n); } }
            let w = s.wall;
            vec![[run.0 as f64 * s.cell[0] + w, back as f64 * s.cell[1] + w, (run.0 + run.1) as f64 * s.cell[0] - s.gap - w, (back + 1) as f64 * s.cell[1] - s.gap - w]]
        };
        for (r, name) in spots.iter().zip(names) {
            if crate::shape::clean(name).is_empty() { continue; }
            let out = LEDGE.min((r[3] - r[1]) * 0.45).min(s.h - 4.0);
            let at = [(r[0] + r[2]) / 2.0, r[3] - out / 2.0];
            match Label::fit(name, at, r[2] - r[0] - 3.0, out - 3.5, s.h) {
                Some(l) => { s.ledges.push([r[0], r[2] - r[0], r[3], out]); s.labels.push(l); }
                None => *small = true,
            }
        }
        s
    }
    /// Top of the floor: high enough to hide any magnets under all of it.
    pub fn floor(&self) -> f64 { self.magnet.map_or(FLOOR, |m| m.need().max(FLOOR)) }
    fn place_magnets(&mut self) {
        let Some(m) = self.magnet else { return };
        if is_rect(&self.cells) { let [w, d] = self.size(); self.magnets = m.spots([0.0, 0.0, w, d]); return; }
        // An odd shape: its outermost corner each way.
        for (x, y) in [(-1, -1), (1, 1), (-1, 1), (1, -1)].into_iter().take(m.each) {
            let q = *self.cells.iter().max_by_key(|q| (q.0 * x + q.1 * y, q.0 * x)).unwrap();
            let side = |q: i64, dir: i64, k: usize| {
                let (lo, hi) = (q as f64 * self.cell[k] + m.half(), (q + 1) as f64 * self.cell[k] - self.gap - m.half());
                if hi < lo { None } else { Some(if dir < 0 { lo } else { hi }) }
            };
            let (Some(px), Some(py)) = (side(q.0, x, 0), side(q.1, y, 1)) else { continue };
            if self.magnets.iter().all(|a| (a[0] - px).hypot(a[1] - py) > 2.0 * m.half()) { self.magnets.push([px, py]); }
        }
    }
    fn size(&self) -> [f64; 2] { let e = ends(&self.cells); [0, 1].map(|k| e[2 + k] as f64 * self.cell[k] - self.gap) }
    /// Inside corners of each compartment of a rectangle, back row first: x0, y0, x1, y1.
    pub fn rooms(&self) -> Vec<[f64; 4]> {
        let ([w, d], t) = (self.size(), self.wall);
        let step = [(w - t) / self.across as f64, (d - t) / self.deep as f64];
        (0..self.deep).rev().flat_map(|r| (0..self.across).map(move |c| (c as f64, r as f64)))
            .map(|(c, r)| [c * step[0] + t, r * step[1] + t, (c + 1.0) * step[0], (r + 1.0) * step[1]]).collect()
    }
    pub fn solid(&self) -> M {
        let (t, h) = (self.wall, self.h);
        let [cw, cd] = self.cell;
        let half = self.gap / 2.0;
        let squares: Vec<X> = self.cells.iter().map(|q| poly(&[[q.0 as f64 * cw, q.1 as f64 * cd], [(q.0 + 1) as f64 * cw, q.1 as f64 * cd], [(q.0 + 1) as f64 * cw, (q.1 + 1) as f64 * cd], [q.0 as f64 * cw, (q.1 + 1) as f64 * cd]])).collect();
        let sharp = miter(&X::batch_union(&squares), -half).translate(-half, -half);
        let plan = grow(&miter(&sharp, -3.0), 3.0, ROUND);
        let floor = self.floor();
        // Each compartment is what a ball can sweep, so its corners and floor edges are all rounded.
        let hollows: Vec<X> = if is_rect(&self.cells) { self.rooms().iter().map(|r| square(r[0], r[1], r[2] - r[0], r[3] - r[1])).collect() } else { vec![miter(&sharp, -t)] };
        let narrow = if is_rect(&self.cells) { self.rooms().iter().map(|r| (r[2] - r[0]).min(r[3] - r[1])).fold(f64::MAX, f64::min) } else { cw.min(cd) - self.gap - 2.0 * t };
        let r = self.round.min(narrow * 0.4).min(h - floor - 2.0).max(0.5);
        let shell = cut(extrude(&plan, h), hollows.iter().map(|x| scooped(x, r, floor, h + 1.0)).collect());
        let mut inside: Vec<M> = Vec::new();
        let w = self.size()[0];
        if self.scoop {
            // Along every front wall: x, length, y of its inside face, depth there is.
            let mut fronts: Vec<[f64; 4]> = Vec::new();
            if is_rect(&self.cells) {
                for r in self.rooms().iter().step_by(self.across as usize) { fronts.push([0.0, w, r[1], r[3] - r[1]]); }
            } else {
                for q in self.cells.iter().filter(|q| !self.cells.contains(&(q.0, q.1 - 1))) {
                    let end = |more: i64| if self.cells.contains(&(q.0 + more, q.1)) { 0.0 } else { self.gap };
                    let x = q.0 as f64 * cw - if q.0 > 0 && end(-1) == 0.0 { 0.0 } else { 0.0 };
                    fronts.push([x, cw - end(1), q.1 as f64 * cd + t, cd - self.gap - 2.0 * t]);
                }
            }
            for [x, len, y, deep] in fronts {
                let r = (h - floor - 3.0).min(deep * 0.55).min(16.0);
                let mut p = vec![[y - 0.4, floor - 0.4], [y + r, floor - 0.4]];
                p.extend((0..=12).map(|i| { let a = 270.0 - 7.5 * i as f64; [y + r + r * cosd(a), floor + r + r * sind(a)] }));
                p.push([y - 0.4, floor + r]);
                inside.push(xprism(&poly(&p), x, len));
            }
        }
        for [x, len, back, out] in &self.ledges {
            let p = poly(&[[back + 0.4, h], [back - out, h], [back - out, h - LIP], [back + 0.4, h - LIP - out - 0.4]]);
            inside.push(xprism(&p, x - 0.4, len + 0.8));
        }
        let mut body = shell;
        if !inside.is_empty() { body = union(&[body, union(&inside).intersection(&extrude(&plan, h))]); }
        let mut tools: Vec<M> = self.labels.iter().map(Label::solid).collect();
        if let Some(m) = &self.magnet { tools.extend(self.magnets.iter().map(|a| m.pocket(*a))); }
        cut(body, tools)
    }
}
/// The space a ball of radius `r` sweeps inside an outline, from the floor up.
fn scooped(x: &X, r: f64, floor: f64, top: f64) -> M {
    let mut ball = vec![[0.0, 0.0, -r]];
    for i in 0..8 { let a = 90.0 * i as f64 / 8.0; ball.extend(circle_pts(r * cosd(a), ROUND).into_iter().map(|p| [p[0], p[1], -r * sind(a)])); }
    let parts: Vec<M> = convex_pieces(&miter(x, -r)).iter().map(|piece| {
        let mut pts = Vec::new();
        for q in piece {
            pts.extend(ball.iter().map(|b| [q[0] + b[0], q[1] + b[1], floor + r + b[2]]));
            pts.extend(circle_pts(r, ROUND).into_iter().map(|b| [q[0] + b[0], q[1] + b[1], top]));
        }
        M::hull_pts(&pts)
    }).collect();
    union(&parts)
}
