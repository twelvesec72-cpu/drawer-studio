//! Pockets in the shape of your own tools.
use crate::drawer::{left_out, Drawer, Made, Make, Piece};
use crate::library::Shape;
use crate::rack::{label_w, rooms, RIM, STRIP};
use crate::shape::{flow, Block, Label, Prim, ROUND};
use case_studio::solid::*;
use serde::{Deserialize, Serialize};

/// A tool in an area. It is one of your tools, and lies somewhere.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Placed {
    #[serde(flatten)]
    pub shape: Shape,
    /// Where its middle is, from the area's front left corner. None until it is moved by hand.
    pub at: Option<V2>,
    /// Degrees, to the left.
    pub turn: f64,
}
impl From<Shape> for Placed { fn from(shape: Shape) -> Self { Placed { shape, at: None, turn: 0.0 } } }
impl std::ops::Deref for Placed { type Target = Shape; fn deref(&self) -> &Shape { &self.shape } }
impl std::ops::DerefMut for Placed { fn deref_mut(&mut self) -> &mut Shape { &mut self.shape } }
impl Placed {
    /// Turned this far, counted from -180 to 180.
    pub fn face(&mut self, turn: f64) {
        let t = if turn.is_finite() { (turn * 10.0).round() / 10.0 } else { 0.0 }.rem_euclid(360.0);
        self.turn = if t > 180.0 { t - 360.0 } else { t };
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Traced {
    pub tools: Vec<Placed>,
    /// The area grows and shrinks to fit its tools.
    pub fit: bool,
    /// How much of a tool's thickness sits in its pocket.
    pub deep: f64,
    /// Leave posts standing in rings and other holes.
    pub posts: bool,
}
impl Default for Traced { fn default() -> Self { Traced { tools: vec![], fit: false, deep: 0.5, posts: false } } }

/// The slope round the top of a pocket.
pub const BEVEL: f64 = 1.0;
/// Solid under a pocket, and between two.
const FLOOR: f64 = 2.0;
const WALL: f64 = 2.0;

/// The pocket's outline: the tool, the looseness all round, and room for fingers.
pub fn pocket(s: &Shape, posts: bool, loose: f64) -> X {
    let mut x = grow(&if posts { s.plan() } else { s.filled() }, loose, ROUND);
    if posts {
        // A thinner post would only snap off.
        let thin: Vec<X> = x.to_polygons().iter().filter(|l| crate::library::area(l) < 0.0)
            .map(|l| X::from_polygons_with_fill_rule(&[l.iter().rev().copied().collect::<Vec<_>>()], FillRule::NonZero)).filter(|h| grow(h, -2.5 - BEVEL, 16).is_empty()).collect();
        for h in thin { x = x.union(&h); }
    }
    for f in &s.fingers { x = x.union(&f.plan()); }
    x
}
/// One tool turned as it lies in its area, still round 0, 0, and where that goes.
pub struct Put {
    /// From the area's front left corner.
    pub at: V2,
    /// The pocket without room for fingers, and with it.
    pub body: X, pub cut: X,
    pub tool: Vec<Vec<V2>>,
    pub label: Option<Label>,
    /// Nobody has placed it yet and there is no room, so it is left out.
    pub left: bool,
    /// The box round the pocket and its slope, and the slope itself.
    b: [f64; 4], wide: X,
}
/// The tools of an area where they go, and what is wrong with that.
pub struct Tray {
    pub size: [f64; 2],
    pub puts: Vec<Put>,
    /// Tools whose pockets run into each other, and ones that reach the area's edge.
    pub clash: Vec<(usize, usize)>, pub out: Vec<usize>,
    /// The blocks it is printed as: where, and how many slices along. None if the bed is too small.
    plates: Vec<([f64; 4], usize)>,
    turned: bool,
}
fn turn(x: X, by: f64) -> X { if by == 0.0 { x } else { x.rotate(by) } }
fn spin(p: V2, by: f64) -> V2 { if by == 0.0 { return p; } let (s, c) = by.to_radians().sin_cos(); [p[0] * c - p[1] * s, p[0] * s + p[1] * c] }
fn bounds(x: &X) -> [f64; 4] { let (a, b) = (x.bounds().min(), x.bounds().max()); [a[0], a[1], b[0], b[1]] }
fn moved(b: &[f64; 4], v: V2) -> [f64; 4] { [b[0] + v[0], b[1] + v[1], b[2] + v[0], b[3] + v[1]] }
fn meet(a: &[f64; 4], b: &[f64; 4]) -> bool { a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3] }
fn strip(s: &Shape) -> f64 { if s.name.trim().is_empty() { 0.0 } else { STRIP } }
/// The ground a tool takes, with its label and a wall.
fn ground(s: &Shape, b: &[f64; 4]) -> [f64; 2] { [(b[2] - b[0] + WALL).max(label_w(&s.name)), strip(s) + b[3] - b[1] + WALL] }
/// Where its 0, 0 is when that ground has its front left corner here.
fn on(s: &Shape, b: &[f64; 4], at: V2) -> V2 { [at[0] + ground(s, b)[0] / 2.0 - (b[0] + b[2]) / 2.0, at[1] + strip(s) + WALL / 2.0 - b[1]] }
fn slope(cut: &X) -> (X, [f64; 4]) { let w = grow(cut, BEVEL, 32); let b = bounds(&w); (w, b) }

impl Traced {
    /// What to call a tool in a message.
    pub fn called(&self, i: usize) -> String { match self.tools[i].name.trim() { "" => format!("Tool {}", i + 1), n => format!("“{n}”") } }
    fn broken(&self) -> bool { self.tools.iter().any(|s| s.plan().is_empty()) }
    /// Fixes every tool where it is now, so that moving one leaves the others alone.
    pub fn freeze(&mut self, d: &Drawer, e: [i64; 4]) {
        if self.broken() || self.tools.iter().all(|s| s.at.is_some()) { return; }
        let was = self.clone();
        for (s, p) in self.tools.iter_mut().zip(arrange(d, e, &was).puts) { if !p.left { s.at = Some(p.at); } }
    }
    /// The squares across and front to back that just hold its tools.
    pub fn squares(&self, d: &Drawer) -> Option<[i64; 2]> {
        if self.tools.is_empty() || self.broken() { return None; }
        let items: Vec<[f64; 2]> = self.tools.iter().map(|s| ground(s, &slope(&turn(pocket(s, self.posts, d.loose), s.turn)).1)).collect();
        let cell = d.cell();
        let need = |k: usize| ((items.iter().map(|i| i[k]).fold(0.0, f64::max) + 2.0 * RIM + d.gap) / cell[k] - 1e-9).ceil().max(1.0) as i64;
        let (w, h) = (need(0), need(1));
        let (cols, rows) = (d.cols().max(w), d.rows().max(h));
        let mut best: Option<((bool, i64, i64), [i64; 2])> = None;
        for c in w..=cols {
            let Some(r) = (h..=rows).find(|r| { let s = d.room([0, 0, c, *r]); flow(&items, s.w - 2.0 * RIM, s.d - 2.0 * RIM).len() == items.len() }) else { continue };
            // In the drawer if it can be, then as few squares as it can be, then as square as it can be.
            let key = (c > d.cols() || r > d.rows(), c * r, (c - r).abs());
            if best.as_ref().is_none_or(|b| key < b.0) { best = Some((key, [c, r])); }
        }
        Some(best.map_or([cols, rows], |b| b.1))
    }
}
/// Where every tool of an area goes. Ones moved by hand stay put; the rest are laid out in rows, or in the gaps left.
pub fn arrange(d: &Drawer, e: [i64; 4], t: &Traced) -> Tray {
    let room = d.room(e);
    let size = [room.w, room.d];
    let split = [false, true].into_iter().filter_map(|turned| rooms(d, e, turned, true).map(|r| (r, turned))).min_by_key(|(r, turned)| (r.iter().map(|x| x.1).sum::<usize>(), *turned));
    let (plates, turned) = split.map_or((vec![], false), |(r, turned)| (r.into_iter().map(|(r, n)| { let o = [r.at[0] - room.at[0], r.at[1] - room.at[1]]; ([o[0], o[1], o[0] + r.w, o[1] + r.d], n) }).collect(), turned));
    let mut puts: Vec<Put> = t.tools.iter().map(|s| {
        let cut = turn(pocket(s, t.posts, d.loose), s.turn);
        let body = turn(pocket(&Shape { fingers: vec![], ..s.shape.clone() }, false, d.loose), s.turn);
        let (wide, b) = slope(&cut);
        Put { at: s.at.unwrap_or_default(), body, cut, tool: s.loops.iter().map(|l| l.iter().map(|p| spin(*p, s.turn)).collect()).collect(), label: None, left: s.at.is_none(), b, wide }
    }).collect();
    let inner = [size[0] - 2.0 * RIM, size[1] - 2.0 * RIM];
    let need: Vec<[f64; 2]> = t.tools.iter().zip(&puts).map(|(s, p)| ground(s, &p.b)).collect();
    if puts.iter().all(|p| p.left) {
        // Anything too big would only hold up the rest.
        let fits: Vec<usize> = (0..puts.len()).filter(|i| need[*i][0] <= inner[0] + 1e-6 && need[*i][1] <= inner[1] + 1e-6).collect();
        for (i, p) in fits.iter().zip(flow(&fits.iter().map(|i| need[*i]).collect::<Vec<_>>(), inner[0], inner[1])) {
            (puts[*i].at, puts[*i].left) = (on(&t.tools[*i], &puts[*i].b, [p[0] + RIM, p[1] + RIM]), false);
        }
    }
    for i in 0..puts.len() {
        if !puts[i].left { continue; }
        let free = [size[0] - RIM - need[i][0], size[1] - RIM - need[i][1]];
        let taken: Vec<[f64; 4]> = puts.iter().zip(&t.tools).filter(|(p, _)| !p.left).map(|(p, s)| { let b = moved(&p.b, p.at); [b[0], b[1] - strip(s), b[2], b[3]] }).collect();
        let steps = |to: f64| (0..).map(|k| k as f64 * 4.0).take_while(move |v| *v < to - RIM).chain((to >= RIM - 1e-6).then_some(to - RIM));
        let spot = steps(free[1]).flat_map(|y| steps(free[0]).map(move |x| [RIM + x, free[1] - y]))
            .find(|a| { let b = [a[0], a[1], a[0] + need[i][0], a[1] + need[i][1]]; !taken.iter().any(|q| meet(q, &b)) });
        match spot {
            Some(a) => (puts[i].at, puts[i].left) = (on(&t.tools[i], &puts[i].b, a), false),
            // Shown in the middle, to be placed by hand.
            None => { let b = puts[i].b; puts[i].at = [0, 1].map(|k| (size[k] - b[k] - b[k + 2]) / 2.0); }
        }
    }
    let bodies: Vec<([f64; 4], X)> = puts.iter().map(|p| { let x = p.body.translate(p.at[0], p.at[1]); (bounds(&x), x) }).collect();
    let (mut clash, mut out) = (vec![], vec![]);
    for (i, (b, x)) in bodies.iter().enumerate().filter(|(i, _)| !puts[*i].left) {
        // A wall thinner than this would not print.
        if b[0] < 0.8 || b[1] < 0.8 || b[2] > size[0] - 0.8 || b[3] > size[1] - 0.8 { out.push(i); }
        for (j, (c, y)) in bodies[..i].iter().enumerate() { if !puts[j].left && meet(b, c) && x.intersection(y).area() > 0.2 { clash.push((j, i)); } }
    }
    // Labels go in front if they can, or else behind or beside, clear of everything and all on one block.
    let wide: Vec<([f64; 4], X)> = puts.iter().filter(|p| !p.left).map(|p| (moved(&p.b, p.at), p.wide.translate(p.at[0], p.at[1]))).collect();
    let mut taken: Vec<[f64; 4]> = vec![];
    for (p, s) in puts.iter_mut().zip(&t.tools).filter(|(p, _)| !p.left) {
        let b = moved(&p.b, p.at);
        let (mid, off) = ([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], (WALL + STRIP) / 2.0);
        let small = label_w(&s.name) - 1.0;
        let full = (b[2] - b[0] + WALL - 1.0).max(small);
        'found: for (w, side) in [(full, 0), (small, 0), (full, 1), (small, 1), (small, 2), (small, 3)] {
            let Some(l) = Label::fit(&s.name, [0.0; 2], w, 6.5, 0.0) else { break };
            let q = bounds(&l.outline());
            let half = [(q[2] - q[0]) / 2.0 + 0.6, (q[3] - q[1]) / 2.0 + 0.6];
            let at = match side { 0 => [mid[0], b[1] - off], 1 => [mid[0], b[3] + off], 2 => [b[0] - half[0], mid[1]], _ => [b[2] + half[0], mid[1]] };
            for (r, _) in &plates {
                let lo = [r[0] + half[0], r[1] + half[1]];
                let hi = [r[2] - half[0], r[3] - half[1]];
                if lo[0] > hi[0] || lo[1] > hi[1] { continue; }
                let c = [0, 1].map(|k| at[k].clamp(lo[k], hi[k]));
                let q = [c[0] - half[0], c[1] - half[1], c[0] + half[0], c[1] + half[1]];
                // Pushed along by an edge is fine, away from its tool is not.
                if q[2] < b[0] - 2.0 || q[0] > b[2] + 2.0 || (c[1] - at[1]).abs() > 2.0 || taken.iter().any(|o| meet(o, &q)) { continue; }
                let slab = square(q[0], q[1], q[2] - q[0], q[3] - q[1]);
                if wide.iter().any(|(o, x)| meet(o, &q) && !x.intersection(&slab).is_empty()) { continue; }
                taken.push(q);
                p.label = Some(Label { at: c, ..l });
                break 'found;
            }
        }
    }
    Tray { size, puts, clash, out, plates, turned }
}
impl Tray {
    /// What is wrong, in words.
    pub fn wrong(&self, t: &Traced) -> Vec<String> {
        let mut all = Vec::new();
        let left: Vec<String> = (0..self.puts.len()).filter(|i| self.puts[*i].left).map(|i| t.called(i)).collect();
        if let Some(l) = left_out(&left) { all.push(l); }
        for (a, b) in self.clash.iter().take(3) { all.push(format!("{} and {} overlap.", t.called(*a), t.called(*b))); }
        if self.clash.len() > 3 { all.push(format!("{} more overlap.", self.clash.len() - 3)); }
        if !self.out.is_empty() {
            let names = self.out.iter().take(3).map(|i| t.called(*i)).collect::<Vec<_>>().join(", ");
            all.push(if self.out.len() > 3 { format!("{names} and {} more run into the area's edge.", self.out.len() - 3) } else { format!("{names} {} into the area's edge.", if self.out.len() == 1 { "runs" } else { "run" }) });
        }
        all
    }
}
pub fn make(d: &Drawer, e: [i64; 4], t: &Traced) -> Made {
    let nothing = |why: &str| Made { pieces: vec![], warn: Some(why.into()) };
    if t.tools.is_empty() { return nothing("Add a tool to this area."); }
    // Only possible part way through editing one by hand.
    if t.broken() { return nothing("One of these outlines has nothing in it."); }
    let tray = arrange(d, e, t);
    if tray.plates.is_empty() { return nothing("One square of the plan is bigger than your printer's bed."); }
    let depth = |s: &Shape| (s.thick * t.deep).max(1.6);
    // Every block is as high as the next, and hides its magnets.
    let floor = d.magnet().map_or(FLOOR, |m| m.need().max(FLOOR));
    let h = floor + tray.puts.iter().zip(&t.tools).filter(|(p, _)| !p.left).map(|(_, s)| depth(s)).fold(1.6, f64::max);
    let corner = d.room(e).at;
    let mut shown = vec![false; tray.puts.len()];
    let mut made = Made::default();
    for (r, slices) in &tray.plates {
        let (w, l) = (r[2] - r[0], r[3] - r[1]);
        // From the area to the block, which may be printed a quarter turned.
        let to = |p: V2| if tray.turned { [p[1] - r[1], r[2] - p[0]] } else { [p[0] - r[0], p[1] - r[1]] };
        let quarter = if tray.turned { -90.0 } else { 0.0 };
        let mut b = if tray.turned { Block::new(l, w, h) } else { Block::new(w, l, h) };
        for (i, (p, s)) in tray.puts.iter().zip(&t.tools).enumerate().filter(|(_, (p, _))| !p.left) {
            if meet(&moved(&p.b, p.at), r) {
                let at = to(p.at);
                b.cuts.push(Prim::Outline { at: [at[0], at[1], h - depth(s)], loops: turn(p.cut.clone(), quarter).to_polygons(), h: depth(s), bevel: BEVEL });
                if !std::mem::replace(&mut shown[i], true) { b.tools.push(Prim::Outline { at: [at[0], at[1], h - depth(s)], loops: p.tool.iter().map(|l| l.iter().map(|q| spin(*q, quarter)).collect()).collect(), h: s.thick, bevel: 0.0 }); }
            }
            if let Some(x) = p.label.as_ref().filter(|x| (r[0]..r[2]).contains(&x.at[0]) && (r[1]..r[3]).contains(&x.at[1])) { b.labels.push(Label { at: to(x.at), turn: quarter, z: h, ..x.clone() }); }
        }
        if let Some(m) = d.magnet() { b.make_room(m); }
        let top = b.tools.iter().map(Prim::top).fold(b.h, f64::max);
        for b in b.slices(*slices) { made.pieces.push(Piece { at: [corner[0] + r[0], corner[1] + r[1]], turned: tray.turned.then_some(b.d), make: Make::Block(b), top }); }
    }
    let wrong = tray.wrong(t);
    if !wrong.is_empty() { made.warn = Some(wrong.join(" ")); }
    made
}
/// A thin frame that a tool should drop through: a quick check of its outline.
pub fn frame(s: &Shape, loose: f64) -> Block {
    let x = pocket(&Shape { fingers: vec![], ..s.clone() }, false, loose);
    let (a, b) = (x.bounds().min(), x.bounds().max());
    let mut f = Block::new(b[0] - a[0] + 10.0, b[1] - a[1] + 10.0, 1.6);
    f.cuts.push(Prim::Outline { at: [5.0 - a[0], 5.0 - a[1], -1.0], loops: x.to_polygons(), h: 5.0, bevel: 0.0 });
    f
}
