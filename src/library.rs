//! Your own tools: outlines in mm, kept between drawers, and read from SVG files.
use case_studio::solid::{circle, hull2, poly, square, FillRule, JoinType, V2, X};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use usvg::tiny_skia_path::{PathSegment, Point, Transform};

/// One tool, seen from above, lying front to back round 0, 0.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub name: String,
    /// The outside runs one way round, holes the other.
    pub loops: Vec<Vec<V2>>,
    pub thick: f64,
    /// Room to get hold of it.
    pub fingers: Vec<Finger>,
}
impl Default for Shape { fn default() -> Self { Shape { name: String::new(), loops: vec![], thick: 10.0, fingers: vec![] } } }
/// A hole for a finger, as deep as the tool's pocket.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Finger {
    /// 0 round, 1 oval, 2 pill.
    pub kind: usize,
    pub at: V2,
    pub long: f64, pub wide: f64,
    /// Degrees from straight across the tool.
    pub turn: f64,
}
impl Default for Finger { fn default() -> Self { Finger { kind: 0, at: [0.0; 2], long: 20.0, wide: 20.0, turn: 0.0 } } }
impl Finger {
    pub const LEAST: f64 = 5.0;
    pub const LONG: f64 = 200.0;
    pub const WIDE: f64 = 80.0;
    pub fn tidy(&mut self) {
        let ok = |x: f64, lo: f64, hi: f64, or: f64| if x.is_finite() { x.clamp(lo, hi) } else { or };
        self.kind = self.kind.min(2);
        self.at = self.at.map(|v| ok(v, -LONGEST, LONGEST, 0.0));
        self.long = ok(self.long, Self::LEAST, if self.kind == 0 { Self::WIDE } else { Self::LONG }, 20.0);
        self.wide = ok(self.wide, Self::LEAST, Self::WIDE, 20.0);
        // Half a turn looks the same.
        self.turn = ok(self.turn, -3600.0, 3600.0, 0.0);
        while self.turn > 90.0 { self.turn -= 180.0; }
        while self.turn <= -90.0 { self.turn += 180.0; }
    }
    pub fn plan(&self) -> X {
        let x = match self.kind {
            0 => circle(self.long / 2.0, 64),
            1 => circle(1.0, 64).scale(self.long / 2.0, self.wide / 2.0),
            _ => {
                let r = self.long.min(self.wide) / 2.0;
                let (a, b) = (self.long / 2.0 - r, self.wide / 2.0 - r);
                hull2(&[circle(r, 64).translate(a, b), circle(r, 64).translate(-a, -b)])
            }
        };
        x.rotate(self.turn).translate(self.at[0], self.at[1])
    }
    fn out(&self, long: f64, wide: f64) -> V2 { let (s, c) = self.turn.to_radians().sin_cos(); [self.at[0] + long * c - wide * s, self.at[1] + long * s + wide * c] }
    /// The end of its length, and the middle of a side.
    pub fn end(&self) -> V2 { if self.kind == 0 { [self.at[0] + self.long / 2.0, self.at[1]] } else { self.out(self.long / 2.0, 0.0) } }
    pub fn side(&self) -> V2 { self.out(0.0, self.wide / 2.0) }
    pub fn holds(&self, p: V2) -> bool { !self.plan().intersection(&circle(0.05, 8).translate(p[0], p[1])).is_empty() }
}
pub const LONGEST: f64 = 600.0;
const MOST: usize = 3000;

pub fn area(l: &[V2]) -> f64 { (0..l.len()).map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() / 2.0 }
impl Shape {
    /// None if there is nothing solid in it, or it is no size a tool could be.
    pub fn new(name: &str, x: &X) -> Option<Self> { Self::placed(name, x).map(|s| s.0) }
    /// The same, and where it was.
    pub fn placed(name: &str, x: &X) -> Option<(Self, Place)> {
        let mut s = Shape { name: name.trim().chars().take(60).collect(), ..Default::default() };
        let turn = upright(x);
        let mid = s.set(&x.rotate(turn))?;
        s.fingers.push(s.finger());
        Some((s, Place { turn, mid }))
    }
    fn set(&mut self, x: &X) -> Option<V2> {
        let x = x.simplify(0.02);
        if x.is_empty() || x.area() < 5.0 { return None; }
        let (a, b) = (x.bounds().min(), x.bounds().max());
        if (b[0] - a[0]).max(b[1] - a[1]) > LONGEST { return None; }
        let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let loops: Vec<Vec<V2>> = x.to_polygons().iter().map(|l| l.iter().map(|p| [0, 1].map(|k| ((p[k] - mid[k]) * 1000.0).round() / 1000.0)).collect()).collect();
        if loops.iter().map(Vec::len).sum::<usize>() > MOST { return None; }
        self.loops = loops;
        Some(mid)
    }
    pub fn plan(&self) -> X { X::from_polygons_with_fill_rule(&self.loops, FillRule::NonZero) }
    /// The outline with its holes filled in.
    pub fn filled(&self) -> X { X::from_polygons_with_fill_rule(&self.loops.iter().filter(|l| area(l) > 0.0).cloned().collect::<Vec<_>>(), FillRule::NonZero) }
    pub fn holes(&self) -> bool { self.loops.iter().any(|l| area(l) < 0.0) }
    /// The corners of the box round it.
    pub fn ends(&self) -> (V2, V2) {
        let mut m = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in self.loops.iter().flatten() { for k in 0..2 { m.0[k] = m.0[k].min(p[k]); m.1[k] = m.1[k].max(p[k]); } }
        if self.loops.is_empty() { ([0.0; 2], [0.0; 2]) } else { m }
    }
    /// Across, and front to back.
    pub fn size(&self) -> [f64; 2] { let (a, b) = self.ends(); [b[0] - a[0], b[1] - a[1]] }
    /// Makes it this long, in proportion.
    pub fn stretch(&mut self, long: f64) {
        let k = long / self.size()[1].max(0.1);
        let by = |p: V2| p.map(|v| (v * k * 1000.0).round() / 1000.0);
        for p in self.loops.iter_mut().flatten() { *p = by(*p); }
        for f in &mut self.fingers { f.at = by(f.at); f.long *= k; f.tidy(); }
    }
    /// A new finger hole: across the tool, a finger wider on both sides. The first goes in the middle.
    pub fn finger(&self) -> Finger {
        let (a, b) = self.ends();
        let long = b[1] - a[1];
        let wide = (long / 2.0).clamp(10.0, 20.0).round();
        // Then a quarter from the front, then from the back.
        let y = a[1] + long * [0.5, 0.2, 0.8][self.fingers.len() % 3];
        let band = self.plan().intersection(&square(a[0] - 1.0, y - wide / 2.0, b[0] - a[0] + 2.0, wide));
        let (l, r) = if band.is_empty() { (a[0], b[0]) } else { (band.bounds().min()[0], band.bounds().max()[0]) };
        let mut f = Finger { kind: 2, at: [(l + r) / 2.0, y].map(|v| (v * 100.0).round() / 100.0), long: (r - l + 18.0).round(), wide, turn: 0.0 };
        f.tidy();
        f
    }
    /// Puts a damaged one right; false if that cannot be done.
    pub fn tidy(&mut self) -> bool {
        let ok = |x: f64, lo: f64, hi: f64, or: f64| if x.is_finite() { x.clamp(lo, hi) } else { or };
        self.thick = ok(self.thick, 1.0, 80.0, 10.0);
        self.fingers.truncate(20);
        for f in &mut self.fingers { f.tidy(); }
        self.name = self.name.chars().take(60).collect();
        let pts = || self.loops.iter().flatten();
        if pts().count() > MOST || pts().any(|p| p.iter().any(|v| !v.is_finite() || v.abs() > LONGEST)) { return false; }
        !self.plan().is_empty()
    }
}
/// How a tool was turned, then moved, to lie front to back round 0, 0.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place { turn: f64, mid: V2 }
impl Place {
    /// From where it lay to where it is in its shape, and back.
    pub fn to(&self, p: V2) -> V2 { let (s, c) = self.turn.to_radians().sin_cos(); [p[0] * c - p[1] * s - self.mid[0], p[0] * s + p[1] * c - self.mid[1]] }
    pub fn back(&self, p: V2) -> V2 { let (s, c) = self.turn.to_radians().sin_cos(); let p = [p[0] + self.mid[0], p[1] + self.mid[1]]; [p[0] * c + p[1] * s, p[1] * c - p[0] * s] }
}
/// One shape from pieces lying near each other, with the gaps between them bridged.
pub fn join(parts: &[X]) -> Option<X> {
    let all = parts.iter().fold(X::empty(), |a, b| a.union(b));
    [1.0, 2.0, 4.0, 8.0, 15.0].iter().map(|r| all.union(&all.offset(*r, JoinType::Round, 2.0, 32).offset(-r, JoinType::Round, 2.0, 32))).find(|x| x.decompose().iter().filter(|p| p.area() > 1.0).count() == 1)
}
/// How far to turn it so that it lies front to back in the narrowest box.
fn upright(x: &X) -> f64 {
    let hull = case_studio::solid::hull2(std::slice::from_ref(x)).to_polygons();
    let Some(h) = hull.first() else { return 0.0 };
    let mut best = (f64::MAX, 0.0);
    for i in 0..h.len() {
        let (a, b) = (h[i], h[(i + 1) % h.len()]);
        let t = (b[1] - a[1]).atan2(b[0] - a[0]);
        let (c, s) = (t.cos(), t.sin());
        let span = |f: &dyn Fn(&V2) -> f64| { let (lo, hi) = h.iter().map(f).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v))); hi - lo };
        let (u, v) = (span(&|p| p[0] * c + p[1] * s), span(&|p| p[1] * c - p[0] * s));
        // Turning by -t lays this edge flat; a quarter more stands the long side up.
        if u * v < best.0 - 1e-6 { best = (u * v, if u > v { 90.0 } else { 0.0 } - t.to_degrees()); }
    }
    // Never upside down compared with the picture.
    let mut by = best.1 % 360.0;
    while by > 90.0 + 1e-6 { by -= 180.0; }
    while by <= -90.0 + 1e-6 { by += 180.0; }
    by
}

// ------------------------------------------------------------------- SVG ---
/// The tools in an SVG, at the size it says it is.
pub fn from_svg(data: &[u8], name: &str) -> Result<Vec<Shape>, String> {
    if data.len() > 10 * 1024 * 1024 { return Err("That SVG is too big.".into()); }
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &usvg::Resolvers::default()).map_err(|_| "That SVG could not be read.")?;
    let mut all = X::empty();
    collect(tree.root(), &mut all);
    let mut parts: Vec<X> = all.decompose().into_iter().filter(|x| x.area() > 20.0).collect();
    parts.sort_by(|a, b| b.area().total_cmp(&a.area()));
    if parts.is_empty() { return Err("There is no filled shape in that SVG.".into()); }
    let many = parts.len() > 1;
    let out: Vec<Shape> = parts.iter().take(40).enumerate().filter_map(|(i, x)| Shape::new(&if many { format!("{name} {}", i + 1) } else { name.to_string() }, x)).collect();
    if out.is_empty() { return Err(format!("The shape in that SVG is not the size of a tool. It has to be real size, and at most {LONGEST} mm long.")); }
    Ok(out)
}
/// Paints shapes in order: white ones on top cut holes.
fn collect(g: &usvg::Group, all: &mut X) {
    for n in g.children() {
        match n {
            usvg::Node::Group(g) => collect(g, all),
            usvg::Node::Path(p) if p.is_visible() => {
                let (rule, white) = match p.fill() {
                    Some(f) => (if f.rule() == usvg::FillRule::EvenOdd { FillRule::EvenOdd } else { FillRule::NonZero },
                        matches!(f.paint(), usvg::Paint::Color(c) if c.red.min(c.green).min(c.blue) > 230)),
                    // Only a line: what it goes round.
                    None => (FillRule::EvenOdd, false),
                };
                let x = X::from_polygons_with_fill_rule(&flatten(p.data(), p.abs_transform()), rule);
                *all = if white { all.difference(&x) } else { all.union(&x) };
            }
            _ => {}
        }
    }
}
fn flatten(path: &usvg::tiny_skia_path::Path, t: Transform) -> Vec<Vec<V2>> {
    // SVG counts 96 to the inch, and downwards.
    let at = |mut p: Point| { t.map_point(&mut p); [p.x as f64 * 25.4 / 96.0, -p.y as f64 * 25.4 / 96.0] };
    let mut out: Vec<Vec<V2>> = Vec::new();
    let curve = |out: &mut Vec<Vec<V2>>, c: [V2; 4]| {
        let mix = |a: V2, b: V2, k: f64| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
        let long: f64 = c.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        let n = (long.sqrt() * 3.0).ceil().clamp(4.0, 48.0) as usize;
        for i in 1..=n {
            let k = i as f64 / n as f64;
            let (a, b, d) = (mix(c[0], c[1], k), mix(c[1], c[2], k), mix(c[2], c[3], k));
            if let Some(l) = out.last_mut() { l.push(mix(mix(a, b, k), mix(b, d, k), k)); }
        }
    };
    for s in path.segments() {
        let last = out.last().and_then(|l| l.last()).copied().unwrap_or_default();
        match s {
            PathSegment::MoveTo(p) => out.push(vec![at(p)]),
            PathSegment::LineTo(p) => if let Some(l) = out.last_mut() { l.push(at(p)); },
            PathSegment::QuadTo(c, p) => {
                let (c, p) = (at(c), at(p));
                let to = |e: V2| [e[0] + (c[0] - e[0]) * 2.0 / 3.0, e[1] + (c[1] - e[1]) * 2.0 / 3.0];
                curve(&mut out, [last, to(last), to(p), p]);
            }
            PathSegment::CubicTo(a, b, p) => curve(&mut out, [last, at(a), at(b), at(p)]),
            PathSegment::Close => {}
        }
    }
    out.retain(|l| l.len() >= 3);
    out
}

// --------------------------------------------------------------- the files ---
struct Kept { shape: Shape, file: Option<PathBuf>, unsaved: bool }
/// Every tool traced so far, one file each. Without a folder it is only kept until the app closes.
#[derive(Default)]
pub struct Library { folder: Option<PathBuf>, all: Vec<Kept> }
impl Library {
    pub fn open(folder: Option<&Path>) -> Self {
        let folder = folder.map(|f| f.join("tools"));
        let mut all: Vec<Kept> = folder.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .filter_map(|p| { let mut s: Shape = serde_json::from_slice(&std::fs::read(&p).ok()?).ok()?; s.tidy().then_some(Kept { shape: s, file: Some(p), unsaved: false }) }).collect();
        all.sort_by_key(|k| k.shape.name.to_lowercase());
        Library { folder, all }
    }
    pub fn len(&self) -> usize { self.all.len() }
    pub fn is_empty(&self) -> bool { self.all.is_empty() }
    pub fn iter(&self) -> impl Iterator<Item = &Shape> { self.all.iter().map(|k| &k.shape) }
    pub fn add(&mut self, s: Shape) {
        if !self.iter().any(|x| *x == s) { self.all.push(Kept { shape: s, file: None, unsaved: true }); }
    }
    /// A tool was changed where it is used: the one it came from follows.
    pub fn follow(&mut self, was: &Shape, now: &Shape) {
        if let Some(k) = self.all.iter_mut().find(|k| k.shape == *was) { (k.shape, k.unsaved) = (now.clone(), true); }
    }
    pub fn remove(&mut self, i: usize) -> std::io::Result<()> {
        if let Some(f) = &self.all[i].file { if f.exists() { std::fs::remove_file(f)?; } }
        self.all.remove(i);
        Ok(())
    }
    pub fn unsaved(&self) -> bool { self.folder.is_some() && self.all.iter().any(|k| k.unsaved) }
    pub fn save(&mut self) -> std::io::Result<()> {
        let Some(folder) = &self.folder else { return Ok(()) };
        std::fs::create_dir_all(folder)?;
        for k in self.all.iter_mut().filter(|k| k.unsaved) {
            let file = k.file.get_or_insert_with(|| (1..).map(|n| folder.join(format!("tool-{n:03}.json"))).find(|p| !p.exists()).expect("there is always another number"));
            // Written beside it first, so a crash cannot leave half a file.
            let tmp = file.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_vec(&k.shape).expect("a tool is plain data"))?;
            std::fs::rename(tmp, file)?;
            k.unsaved = false;
        }
        Ok(())
    }
}
/// A shape from one loop of points.
pub fn simple(name: &str, p: &[V2]) -> Option<Shape> { Shape::new(name, &poly(p)) }
