//! Turning a piece's description into a solid. A tool holder is a flat block
//! with simple shapes added, cut away and lettered.
use crate::drawer::{Make, Piece};
use case_studio::{solid::*, text};

pub const ROUND: usize = 48;
/// Lettering is cut this deep.
pub const CARVE: f64 = 0.6;

/// Solid under a magnet, and over it.
pub const SKIN: f64 = 0.6;
pub const ROOF: f64 = 0.8;
/// Around a magnet's pocket.
const RING: f64 = 1.6;
/// A sealed pocket for a disc magnet, dropped in while the print is paused.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Magnet {
    /// The pocket's radius, and the height it is open up to: a whole number of 0.2 mm layers.
    pub hole: f64, pub top: f64,
    /// The most to put in one piece.
    pub each: usize,
}
impl Magnet {
    pub fn new(wide: f64, thick: f64, loose: f64, each: usize) -> Self {
        // At least 0.15 mm over the magnet, so that the nozzle clears it.
        let layers = ((SKIN + thick + 0.15) / 0.2 - 1e-6).ceil();
        Magnet { hole: (wide + loose) / 2.0 / cosd(180.0 / ROUND as f64), top: layers * 0.2, each }
    }
    /// How thick a base has to be to hide one.
    pub fn need(&self) -> f64 { self.top + ROOF }
    /// Half the width of the solid round one.
    pub fn half(&self) -> f64 { self.hole + RING }
    /// Places in the corners of a rectangle, fewer where it is too small.
    pub fn spots(&self, [x0, y0, x1, y1]: [f64; 4]) -> Vec<[f64; 2]> {
        let axis = |a: f64, b: f64| -> Vec<f64> {
            let (lo, hi) = (a + self.half(), b - self.half());
            if hi < lo - 1e-9 { vec![] } else if hi - lo < 2.0 * self.half() { vec![(lo + hi) / 2.0] } else { vec![lo, hi] }
        };
        let (xs, ys) = (axis(x0, x1), axis(y0, y1));
        let all: Vec<[f64; 2]> = xs.iter().flat_map(|x| ys.iter().map(move |y| [*x, *y])).collect();
        // Two go in opposite corners.
        if self.each == 2 && all.len() == 4 { vec![all[0], all[3]] } else { all }
    }
    pub fn pocket(&self, at: [f64; 2]) -> M { cylinder(self.hole, self.top - SKIN, ROUND).translate(at[0], at[1], SKIN) }
}

/// Simple shapes, placed by the middle of their base (z up) unless noted.
#[derive(Clone, PartialEq, Debug)]
pub enum Prim {
    /// Low corner, size.
    Box([f64; 3], [f64; 3]),
    /// Standing: middle of the base, radius to the corners, height, sides.
    Up([f64; 3], f64, f64, usize),
    /// Lying front to back: middle of the front end, radius, length, sides.
    Along([f64; 3], f64, f64, usize),
    /// A square post with a tapered tip: base, side, height.
    Post([f64; 3], f64, f64),
    /// A socket standing on its drive end: base, radius, height, square hole and its depth.
    Socket([f64; 3], f64, f64, [f64; 2]),
    /// Any outline, standing: where its 0, 0 goes, its loops, its height, and a slope round the top that opens it out.
    /// One with a slope is a pocket, and is cut a little past its top.
    Outline { at: [f64; 3], loops: Vec<Vec<V2>>, h: f64, bevel: f64 },
}
impl Prim {
    /// Its lowest point.
    pub fn bottom(&self) -> f64 {
        match *self { Prim::Box(a, _) | Prim::Up(a, ..) | Prim::Post(a, ..) | Prim::Socket(a, ..) | Prim::Outline { at: a, .. } => a[2], Prim::Along(a, r, ..) => a[2] - r }
    }
    fn lift(&mut self, by: f64) {
        match self { Prim::Box(a, _) | Prim::Up(a, ..) | Prim::Post(a, ..) | Prim::Socket(a, ..) | Prim::Along(a, ..) | Prim::Outline { at: a, .. } => a[2] += by }
    }
    /// Its highest point.
    pub fn top(&self) -> f64 {
        match *self {
            Prim::Box(a, s) => a[2] + s[2],
            Prim::Up(a, _, h, _) | Prim::Post(a, _, h) | Prim::Socket(a, _, h, _) | Prim::Outline { at: a, h, .. } => a[2] + h,
            Prim::Along(a, r, _, n) => a[2] + if n == 6 { r * cosd(30.0) } else { r },
        }
    }
    pub fn solid(&self) -> M {
        match *self {
            Prim::Outline { at, ref loops, h, bevel } => {
                let x = X::from_polygons_with_fill_rule(loops, FillRule::NonZero);
                if bevel <= 0.0 { return extrude(&x, h).translate(at[0], at[1], at[2]); }
                // In steps of a layer, which is how it prints anyway.
                let n = (bevel / 0.2).round().max(1.0) as usize;
                let mut all = vec![extrude(&x, h + 1.0)];
                for k in 1..=n {
                    let up = bevel * k as f64 / n as f64;
                    all.push(extrude(&grow(&x, up, 32), 1.0 + bevel - up + bevel / n as f64).translate(0.0, 0.0, h - bevel + up - bevel / n as f64));
                }
                union(&all).translate(at[0], at[1], at[2])
            }
            Prim::Box(a, s) => if s.iter().any(|x| *x <= 0.0) { M::empty() } else { M::cube(s[0], s[1], s[2], false).translate(a[0], a[1], a[2]) },
            Prim::Up(a, r, h, n) => cylinder(r, h, n).translate(a[0], a[1], a[2]),
            Prim::Along(a, r, l, n) => cylinder(r, l, n).rotate(-90.0, 0.0, 0.0).translate(a[0], a[1], a[2]),
            Prim::Post(a, s, h) => {
                let tip = (s * 0.14).min(h / 3.0);
                let sq = |k: f64| { let mut p = square_c(s, s); p = grow(&miter(&p, -0.6), 0.6, 16); if k < s { p.scale(k / s, k / s) } else { p } };
                extrude(&sq(s), h - tip).union(&taper(&sq(s), tip, (s - 2.0 * tip) / s).translate(0.0, 0.0, h - tip)).translate(a[0], a[1], a[2])
            }
            Prim::Socket(a, r, h, [s, deep]) => cylinder(r, h, ROUND).difference(&M::cube(s, s, deep + 0.01, false).translate(-s / 2.0, -s / 2.0, -0.01)).translate(a[0], a[1], a[2]),
        }
    }
}
/// A line of lettering: middle, letter height, words, height of the face it is cut into.
#[derive(Clone, PartialEq, Debug)]
pub struct Label { pub at: [f64; 2], pub size: f64, pub text: String, pub z: f64, pub turn: f64 }
impl Label {
    /// Sized to fit `w` by `size`; None if that would make it too small to print.
    pub fn fit(text: &str, at: [f64; 2], w: f64, size: f64, z: f64) -> Option<Self> {
        let text = clean(text);
        if text.is_empty() { return None; }
        let b = text::shape(&text, "Sans Bold", 10.0, ROUND as f64).1;
        // The box of the letters, tails and all, against the room there is.
        let size = (w / b[2].max(0.01) * 10.0).min(size / b[3].max(7.2) * 10.0);
        (size >= 2.8).then_some(Label { at, size, text, z, turn: 0.0 })
    }
    pub fn outline(&self) -> X {
        let (loops, b) = text::shape(&self.text, "Sans Bold", self.size, ROUND as f64);
        X::from_polygons_with_fill_rule(&loops, FillRule::NonZero).translate(-b[0] - b[2] / 2.0, -b[1] - b[3] / 2.0).rotate(self.turn).translate(self.at[0], self.at[1])
    }
    pub fn solid(&self) -> M { extrude(&self.outline(), CARVE + 1.0).translate(0.0, 0.0, self.z - CARVE) }
}
/// Only letters the built-in font has.
pub fn clean(t: &str) -> String {
    t.trim().chars().filter(|c| !c.is_control() && (*c == ' ' || text::shape(&c.to_string(), "Sans Bold", 10.0, 8.0).1[2] > 0.0)).collect()
}

/// A slice of a holder too long for the bed, joined to its neighbours by dovetails.
#[derive(Clone, PartialEq, Debug)]
pub struct Slice { pub from: f64, pub to: f64, pub first: bool, pub last: bool }
#[derive(Clone, PartialEq, Debug)]
pub struct Block {
    pub w: f64, pub d: f64, pub h: f64,
    pub adds: Vec<Prim>, pub cuts: Vec<Prim>, pub labels: Vec<Label>,
    pub tools: Vec<Prim>,
    pub slice: Option<Slice>,
    pub magnet: Option<Magnet>,
    pub magnets: Vec<[f64; 2]>,
}
pub const TAB: f64 = 7.0;
/// Room left between a tab and its socket, all round.
const TAB_GAP: f64 = 0.15;
fn tabs(w: f64, y: f64, more: f64) -> X {
    let one = |x: f64| miter(&poly(&[[x - 4.0, y - 1.0], [x + 4.0, y - 1.0], [x + 4.0, y], [x + 6.5, y + TAB], [x - 6.5, y + TAB], [x - 4.0, y]]), more);
    if w < 40.0 { return one(w / 2.0); }
    one(w * 0.22).union(&one(w * 0.78))
}
impl Block {
    pub fn new(w: f64, d: f64, h: f64) -> Self { Block { w, d, h, adds: vec![], cuts: vec![], labels: vec![], tools: vec![], slice: None, magnet: None, magnets: vec![] } }
    /// Thickens the base from below until it hides a magnet under anything cut into it.
    pub fn make_room(&mut self, m: Magnet) {
        self.magnet = Some(m);
        let solid = self.cuts.iter().map(Prim::bottom).fold(if self.labels.is_empty() { self.h } else { self.h - CARVE }, f64::min);
        let by = m.need() - solid;
        if by <= 1e-9 { return; }
        self.h += by;
        for p in self.adds.iter_mut().chain(&mut self.cuts).chain(&mut self.tools) { p.lift(by); }
        for l in &mut self.labels { l.z += by; }
    }
    /// Cut into this many lengths, with its magnets put in each.
    pub fn slices(&self, n: usize) -> Vec<Block> {
        let at = |k: usize| self.d * k as f64 / n as f64;
        (0..n).map(|k| {
            let mut b = self.clone();
            if n > 1 { b.slice = Some(Slice { from: at(k), to: at(k + 1), first: k == 0, last: k + 1 == n }); }
            b.place_magnets();
            b
        }).collect()
    }
    /// Puts magnets in the corners of this piece, clear of its dovetails.
    pub fn place_magnets(&mut self) {
        let Some(m) = self.magnet else { return };
        let (y0, y1) = self.slice.as_ref().map_or((0.0, self.d), |s| (if s.first { 0.0 } else { s.from + TAB + 0.5 }, if s.last { self.d } else { s.to }));
        self.magnets = m.spots([0.0, y0, self.w, y1]);
    }
    pub fn solid(&self) -> M {
        let r = 3f64.min(self.w / 4.0).min(self.d / 4.0);
        let plan = grow(&square(r, r, self.w - 2.0 * r, self.d - 2.0 * r), r, ROUND);
        let mut all = vec![extrude(&plan, self.h)];
        all.extend(self.adds.iter().map(Prim::solid));
        let mut tools: Vec<M> = self.cuts.iter().map(Prim::solid).collect();
        tools.extend(self.labels.iter().map(Label::solid));
        let mut body = cut(union(&all), tools);
        if let Some(m) = &self.magnet { body = cut(body, self.magnets.iter().map(|at| m.pocket(*at)).collect()); }
        // Nothing added may reach past the edge, or pieces would not sit side by side.
        if !self.adds.is_empty() { body = body.intersection(&extrude(&plan, 1000.0)); }
        let Some(s) = &self.slice else { return body };
        let far = 1e4;
        let mut keep = square(-1.0, if s.first { -1.0 } else { s.from + 0.1 }, self.w + 2.0, 0.0f64.max(if s.last { self.d + 1.0 } else { s.to } - if s.first { -1.0 } else { s.from + 0.1 }));
        if !s.last { keep = keep.union(&tabs(self.w, s.to, 0.0)); }
        if !s.first { keep = keep.difference(&tabs(self.w, s.from, TAB_GAP)); }
        body.intersection(&extrude(&keep, far).translate(0.0, 0.0, -1.0))
    }
}
impl Make {
    /// Where its magnets go.
    pub fn magnets(&self) -> &[[f64; 2]] { match self { Make::Bin(b) => &b.magnets, Make::Block(b) => &b.magnets } }
    pub fn solid(&self) -> M { match self { Make::Bin(b) => b.solid(), Make::Block(b) => b.solid() } }
}
impl Piece {
    /// Anything built in the piece's own frame, moved to its place in the drawer.
    pub fn place(&self, m: &M) -> M {
        let m = if let Some(long) = self.turned { m.rotate(0.0, 0.0, 90.0).translate(long, 0.0, 0.0) } else { m.clone() };
        m.translate(self.at[0], self.at[1], 0.0)
    }
    pub fn tools(&self) -> Vec<M> {
        match &self.make {
            // Joined slices share their tools; the first one brings them.
            Make::Block(b) if b.slice.as_ref().is_none_or(|s| s.first) => b.tools.iter().map(Prim::solid).collect(),
            _ => vec![],
        }
    }
}

/// Places boxes in rows, back row first, spreading each row across the width.
/// Returns the front left corner of each one placed; the rest did not fit.
pub fn flow(items: &[[f64; 2]], w: f64, d: f64) -> Vec<[f64; 2]> {
    let mut rows: Vec<(usize, usize, f64)> = Vec::new(); // first, count, depth
    let (mut i, mut used) = (0, 0.0);
    while i < items.len() {
        let (mut n, mut x, mut deep) = (0, 0.0, 0f64);
        while i + n < items.len() && x + items[i + n][0] <= w + 1e-6 {
            x += items[i + n][0];
            deep = deep.max(items[i + n][1]);
            n += 1;
        }
        // A shallower row may still fit where this one does not.
        while n > 0 && used + deep > d + 1e-6 {
            n -= 1;
            deep = items[i..i + n].iter().map(|b| b[1]).fold(0.0, f64::max);
        }
        if n == 0 { break; }
        rows.push((i, n, deep));
        used += deep;
        i += n;
    }
    let between = ((d - used) / (rows.len() + 1) as f64).min(8.0);
    let mut y = d - (d - used - between * (rows.len().max(1) - 1) as f64) / 2.0;
    let mut out = Vec::new();
    for (first, n, deep) in rows {
        let row = &items[first..first + n];
        let sum: f64 = row.iter().map(|b| b[0]).sum();
        let gap = ((w - sum) / (n + 1) as f64).min(8.0);
        let mut x = (w - sum - gap * (n - 1) as f64) / 2.0;
        for b in row { out.push([x, y - deep]); x += b[0] + gap; }
        y -= deep + between;
    }
    out
}
