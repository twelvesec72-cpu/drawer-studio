//! The drawer, the areas drawn on it, and the pieces they are printed as.
use crate::{bin, bits, long_tools, sockets, traced, wrenches};
use crate::shape::{Block, Magnet};
use case_studio::tray::{touching, Shape, Square};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Drawer {
    pub w: f64, pub d: f64, pub h: f64,
    pub bed: [f64; 2],
    /// About how wide one square of the plan is.
    pub square: f64,
    /// Between pieces, and round the outside.
    pub gap: f64, pub edge: f64,
    pub bin_h: f64, pub wall: f64,
    /// Inside corners and floor edges of bins.
    pub round: f64,
    /// Added to every hole and slot, and taken off every post.
    pub loose: f64,
    /// Magnets sealed into the base of every piece: across, thick, and the most for each piece.
    pub magnets: bool, pub mag_w: f64, pub mag_t: f64, pub mag_n: usize,
    /// Show lengths in inches. Everything is kept in mm.
    pub inches: bool,
    pub areas: Vec<Area>,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Area { pub cells: Vec<Square>, pub what: What }
impl Area {
    /// Sized by the tools in it, wherever that takes it.
    pub fn fits(&self) -> bool { matches!(&self.what, What::Traced(t) if t.fit && !t.tools.is_empty()) }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum What {
    Bin(bin::Bin),
    Sockets(sockets::Sockets),
    Wrenches(wrenches::Wrenches),
    Long(long_tools::Long),
    Bits(bits::Bits),
    Traced(traced::Traced),
}
impl What {
    pub const NAMES: [&'static str; 6] = ["Bin", "Sockets", "Wrenches", "Long tools", "Bits and keys", "Traced tools"];
    pub fn kind(&self) -> usize {
        match self { What::Bin(_) => 0, What::Sockets(_) => 1, What::Wrenches(_) => 2, What::Long(_) => 3, What::Bits(_) => 4, What::Traced(_) => 5 }
    }
    pub fn new(kind: usize) -> Self {
        match kind { 1 => What::Sockets(Default::default()), 2 => What::Wrenches(Default::default()), 3 => What::Long(Default::default()), 4 => What::Bits(Default::default()), 5 => What::Traced(Default::default()), _ => What::Bin(Default::default()) }
    }
    pub fn name(&self) -> &'static str { Self::NAMES[self.kind()] }
}
impl Default for Drawer {
    fn default() -> Self {
        Drawer { w: 560.0, d: 370.0, h: 70.0, bed: [256.0, 256.0], square: 40.0, gap: 0.5, edge: 1.0, bin_h: 40.0, wall: 1.2, round: 8.0, loose: 0.3, magnets: false, mag_w: 6.0, mag_t: 2.0, mag_n: 4, inches: false, areas: Vec::new() }
    }
}

/// What a piece is made from. Two equal ones are the same print.
#[derive(Clone, PartialEq, Debug)]
pub enum Make { Bin(bin::Spec), Block(Block) }
#[derive(Clone, PartialEq, Debug)]
pub struct Piece {
    pub make: Make,
    /// Where its corner goes in the drawer, and whether it is turned a quarter.
    pub at: [f64; 2],
    /// Turned pieces: how long they are, front to back, before turning.
    pub turned: Option<f64>,
    /// Top of the piece, or of the tools in it.
    pub top: f64,
}
#[derive(Clone, Default, Debug)]
pub struct Made {
    pub pieces: Vec<Piece>,
    /// Something is wrong or left out.
    pub warn: Option<String>,
}
/// A rectangle of the plan in mm, as printed: gaps already taken off.
#[derive(Clone, Copy, Debug)]
pub struct Room { pub at: [f64; 2], pub w: f64, pub d: f64 }

pub fn ends(c: &[Square]) -> [i64; 4] {
    let r = |f: fn(&Square) -> i64| (c.iter().map(f).min().unwrap_or(0), c.iter().map(f).max().unwrap_or(-1));
    let ((a, b), (e, f)) = (r(|q| q.0), r(|q| q.1));
    [a, e, b - a + 1, f - e + 1]
}
/// The squares of a rectangle, front row first.
pub fn block(e: [i64; 4]) -> impl Iterator<Item = Square> { (e[1]..e[1] + e[3]).flat_map(move |r| (e[0]..e[0] + e[2]).map(move |c| (c, r))) }
pub fn is_rect(c: &[Square]) -> bool { let e = ends(c); e[2] * e[3] == c.len() as i64 }
/// Squares that hang together with the first.
pub fn connected(c: &[Square]) -> Shape {
    let mut out: Shape = c.first().copied().into_iter().collect();
    let mut i = 0;
    while i < out.len() {
        for q in c { if touching(out[i], *q) && !out.contains(q) { out.push(*q); } }
        i += 1;
    }
    out.sort_by_key(|q| (q.1, q.0));
    out
}
/// `n` squares shared out as evenly as they go into `k` runs: start and length.
pub fn share(n: i64, k: i64) -> Vec<(i64, i64)> {
    (0..k).map(|i| (n * i / k, n * (i + 1) / k - n * i / k)).collect()
}

pub const INCH: f64 = 25.4;
/// A number without needless zeros: 22.063, 40, 0.3.
pub fn short(x: f64, digits: usize) -> String {
    let t = format!("{x:.digits$}");
    if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t }
}
/// A typed length in the units on screen. Takes fractions, and a unit of its own: 22 1/16, 1-1/2", 560 mm.
pub fn typed(text: &str, inches: bool) -> Option<f64> {
    let t = text.trim().to_lowercase().replace(',', ".");
    let mut unit = if inches { INCH } else { 1.0 };
    let mut t = t.as_str();
    for (end, mm) in [("mm", 1.0), ("cm", 10.0), ("inches", INCH), ("inch", INCH), ("in", INCH), ("\"", INCH), ("″", INCH)] {
        if let Some(rest) = t.strip_suffix(end) { (t, unit) = (rest.trim(), mm); break; }
    }
    let frac = |f: &str| -> Option<f64> {
        let (a, b) = f.split_once('/')?;
        let (a, b): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        (b > 0.0 && a >= 0.0).then(|| a / b)
    };
    let x = if t.contains('/') {
        match t.split_once([' ', '-']) {
            Some((whole, f)) if !whole.contains('/') => whole.parse::<f64>().ok()? + frac(f)?,
            _ => frac(t)?,
        }
    } else { t.parse().ok()? };
    x.is_finite().then(|| x * unit / if inches { INCH } else { 1.0 })
}

impl Drawer {
    pub fn unit(&self) -> &'static str { if self.inches { "in" } else { "mm" } }
    /// A length in the units on screen, without the unit.
    pub fn show(&self, mm: f64) -> String { if self.inches { short(mm / INCH, 2) } else { short(mm, 1) } }
    /// The same for a small one, like a gap: 0.012 in.
    pub fn fine(&self, mm: f64) -> String { if self.inches { format!("{} in", short(mm / INCH, 3)) } else { format!("{} mm", short(mm, 2)) } }
    pub fn long(&self, mm: f64) -> String { format!("{} {}", self.show(mm), self.unit()) }
    pub fn magnet(&self) -> Option<Magnet> { self.magnets.then(|| Magnet::new(self.mag_w, self.mag_t, self.loose, self.mag_n)) }
    pub fn cols(&self) -> i64 { ((self.room_w() / self.square).round() as i64).max(1) }
    pub fn rows(&self) -> i64 { ((self.room_d() / self.square).round() as i64).max(1) }
    // The plan reaches half a gap past the edge clearance, so the outer pieces end right on it.
    fn room_w(&self) -> f64 { self.w - 2.0 * self.edge + self.gap }
    fn room_d(&self) -> f64 { self.d - 2.0 * self.edge + self.gap }
    pub fn cell(&self) -> [f64; 2] { [self.room_w() / self.cols() as f64, self.room_d() / self.rows() as f64] }
    pub fn fits_bed(&self, w: f64, d: f64) -> bool {
        // A little is kept clear all round for the brim.
        let [a, b] = self.bed.map(|x| x - 4.0);
        (w <= a && d <= b) || (d <= a && w <= b)
    }
    /// A corner of the plan in the drawer.
    pub fn corner(&self, c: i64, r: i64) -> [f64; 2] {
        let s = self.cell();
        [self.edge + c as f64 * s[0], self.edge + r as f64 * s[1]]
    }
    pub fn room(&self, e: [i64; 4]) -> Room {
        let s = self.cell();
        Room { at: self.corner(e[0], e[1]), w: e[2] as f64 * s[0] - self.gap, d: e[3] as f64 * s[1] - self.gap }
    }
    /// A rectangle cut into as few pieces as the bed allows: [columns, rows] of them.
    pub fn split(&self, e: [i64; 4]) -> Option<[i64; 2]> {
        let mut best: Option<[i64; 2]> = None;
        for kx in 1..=e[2] {
            for ky in 1..=e[3] {
                let r = self.room([0, 0, (e[2] + kx - 1) / kx, (e[3] + ky - 1) / ky]);
                if self.fits_bed(r.w, r.d) && best.is_none_or(|b| kx * ky < b[0] * b[1]) { best = Some([kx, ky]); }
            }
        }
        best
    }
    /// The rectangles of that split, back row first, left to right.
    pub fn rooms(&self, e: [i64; 4]) -> Option<Vec<Room>> {
        let [kx, ky] = self.split(e)?;
        let xs = share(e[2], kx);
        Some(share(e[3], ky).into_iter().rev().flat_map(|(r, nr)| xs.iter().map(move |(c, nc)| [e[0] + c, e[1] + r, *nc, nr])).map(|q| self.room(q)).collect())
    }
    /// The part of an area inside the drawer: a smaller drawer hides squares, but does not lose them.
    pub fn live(&self, a: &Area) -> Shape {
        let (c, r) = (self.cols(), self.rows());
        connected(&a.cells.iter().copied().filter(|q| (0..c).contains(&q.0) && (0..r).contains(&q.1)).collect::<Vec<_>>())
    }
    /// The squares an area is made for. One that fits its tools stays whole, even past the drawer's edge.
    pub fn whole(&self, a: &Area) -> Shape { if a.fits() { a.cells.clone() } else { self.live(a) } }
    /// Sizes the areas that fit their tools. The front left square stays where it is.
    pub fn refit(&mut self) {
        for i in 0..self.areas.len() {
            let What::Traced(t) = &self.areas[i].what else { continue };
            if !t.fit { continue; }
            let Some([w, d]) = t.squares(self) else { continue };
            let e = ends(&self.areas[i].cells);
            if [w, d] != [e[2], e[3]] || !is_rect(&self.areas[i].cells) { self.areas[i].cells = block([e[0], e[1], w, d]).collect(); }
        }
    }
    /// An area that runs into another one, or past the edge of the drawer.
    fn astray(&self, a: &Area) -> Option<String> {
        let out = a.fits() && self.live(a).len() < a.cells.len();
        // It meets itself, too.
        let over = self.areas.iter().filter(|b| b.cells.iter().any(|q| a.cells.contains(q))).count() > 1;
        let what = match (out, over) { (true, true) => "past the drawer's edge and into another area", (true, false) => "past the drawer's edge", (false, true) => "into another area", _ => return None };
        Some(if a.fits() { format!("This area runs {what}. Drag it on the plan to move it, or turn the tool.") } else { format!("This area runs {what}.") })
    }
    /// The pieces an area is printed as.
    pub fn make(&self, a: &Area) -> Made {
        let cells = self.whole(a);
        if cells.is_empty() { return Made { pieces: vec![], warn: Some("This area is outside the drawer now.".into()) }; }
        if a.what.kind() != 0 && !is_rect(&cells) { return Made { pieces: vec![], warn: Some("Tool holders need a rectangle. Bins can be any shape.".into()) }; }
        let e = ends(&cells);
        let mut m = match &a.what {
            What::Bin(b) => bin::make(self, &cells, b),
            What::Sockets(s) => sockets::make(self, e, s),
            What::Wrenches(w) => wrenches::make(self, e, w),
            What::Long(l) => long_tools::make(self, e, l),
            What::Bits(b) => bits::make(self, e, b),
            What::Traced(t) => traced::make(self, e, t),
        };
        if self.magnets && m.warn.is_none() && m.pieces.iter().any(|p| p.make.magnets().is_empty()) {
            m.warn = Some("A piece here is too small for this magnet, so it has none.".into());
        }
        if let Some(w) = self.astray(a) { m.warn = Some(match m.warn { Some(x) => format!("{w} {x}"), None => w }); }
        let top = m.pieces.iter().map(|p| p.top).fold(0.0, f64::max);
        if top > self.h + 0.01 {
            let tip = match &a.what {
                What::Sockets(s) if !s.lying => " Turn on “Lay them down”.",
                What::Wrenches(w) if !w.flat => " Turn on “Lay them flat”.",
                What::Long(l) if l.pliers && !l.flat => " Turn on “Lay them flat”.",
                What::Bits(b) if b.kind == 1 && !b.lying => " Turn on “Lay them down”.",
                What::Traced(_) => " Leave out the thickest.",
                _ => " Leave out the biggest.",
            };
            m.warn = Some(format!("Too tall: this needs {} and the drawer is {} high.{tip}", self.long(if self.inches { top } else { top.ceil() }), self.long(self.h)));
        }
        m
    }
    /// The areas that take this square, and anything else, with nothing doubled up.
    pub fn owner(&self, q: Square) -> Option<usize> { self.areas.iter().position(|a| a.cells.contains(&q)) }
    /// Puts out-of-range numbers and overlapping areas right, after loading a file.
    pub fn tidy(&mut self) {
        let base = Drawer::default();
        let ok = |x: &mut f64, lo: f64, hi: f64, or: f64| *x = if x.is_finite() { x.clamp(lo, hi) } else { or };
        ok(&mut self.w, 80.0, 1500.0, base.w); ok(&mut self.d, 80.0, 1000.0, base.d); ok(&mut self.h, 20.0, 400.0, base.h);
        for i in 0..2 { ok(&mut self.bed[i], 120.0, 1000.0, 256.0); }
        ok(&mut self.square, 20.0, 80.0, base.square); ok(&mut self.gap, 0.0, 3.0, base.gap); ok(&mut self.edge, 0.0, 10.0, base.edge);
        ok(&mut self.bin_h, 15.0, 200.0, base.bin_h); ok(&mut self.wall, 0.8, 4.0, base.wall); ok(&mut self.round, 2.0, 20.0, base.round); ok(&mut self.loose, 0.0, 1.0, base.loose);
        ok(&mut self.mag_w, 3.0, 20.0, base.mag_w); ok(&mut self.mag_t, 1.0, 5.0, base.mag_t);
        self.mag_n = if self.mag_n == 2 { 2 } else { 4 };
        let mut seen: Vec<Square> = Vec::new();
        for a in &mut self.areas {
            // Areas of traced tools may lie over others, with a warning.
            let over = a.what.kind() == 5;
            a.cells.retain(|q| (0..200).contains(&q.0) && (0..200).contains(&q.1) && (over || !seen.contains(q) && { seen.push(*q); true }));
            if over { a.cells.sort(); a.cells.dedup(); }
            a.cells = connected(&a.cells);
            match &mut a.what {
                What::Bin(b) => { b.across = b.across.clamp(1, 12); b.deep = b.deep.clamp(1, 12); b.label = b.label.chars().take(200).collect(); }
                What::Sockets(s) => { s.drive = s.drive.min(2); ok(&mut s.room, 0.0, 20.0, 3.0); }
                What::Wrenches(_) => {}
                What::Long(l) => { l.count = l.count.clamp(1, 40); ok(&mut l.length, 60.0, 500.0, 220.0); ok(&mut l.width, 8.0, 120.0, 32.0); ok(&mut l.thick, 2.0, 40.0, 8.0); }
                What::Bits(b) => { b.kind = b.kind.min(2); b.count = b.count.clamp(1, 400); }
                What::Traced(t) => { ok(&mut t.deep, 0.2, 1.0, 0.5); t.tools.truncate(60); t.tools.retain_mut(|s| s.shape.tidy());
                    for s in &mut t.tools { s.face(s.turn); s.at = s.at.filter(|p| p.iter().all(|v| v.is_finite())).map(|p| p.map(|v| v.clamp(-2000.0, 2000.0))); } }
            }
        }
        self.areas.retain(|a| !a.cells.is_empty());
    }
    /// A drawer to start from, showing one of everything.
    pub fn example() -> Self {
        let area = |e: [i64; 4], what: What| Area { cells: (0..e[3]).flat_map(|r| (0..e[2]).map(move |c| (e[0] + c, e[1] + r))).collect(), what };
        let names = |l: &'static [crate::sizes::Size], keep: &[&str]| l.iter().map(|s| s.name.to_string()).filter(|n| keep.contains(&n.as_str())).collect();
        let mut d = Drawer::default();
        d.areas = vec![
            area([0, 3, 5, 6], What::Wrenches(wrenches::Wrenches { sizes: names(crate::sizes::wrenches(false), &["8", "10", "12", "13", "14", "15", "17"]), ..Default::default() })),
            area([5, 6, 5, 3], What::Sockets(Default::default())),
            area([10, 3, 4, 6], What::Long(Default::default())),
            area([5, 4, 5, 2], What::Bits(Default::default())),
            area([5, 3, 5, 1], What::Bin(bin::Bin { across: 4, label: "M3, M4, M5, M6".into(), ..Default::default() })),
            area([0, 1, 4, 2], What::Bin(bin::Bin { label: "Screws".into(), across: 1, ..Default::default() })),
            area([4, 1, 3, 2], What::Bin(bin::Bin { label: "Tape".into(), ..Default::default() })),
            area([0, 0, 7, 1], What::Bin(bin::Bin { label: "Pencils".into(), scoop: false, ..Default::default() })),
            area([7, 0, 7, 3], What::Bin(Default::default())),
        ];
        // An L, to show that bins need not be square.
        d.areas[8].cells.retain(|q| !(q.0 >= 11 && q.1 >= 1));
        d.areas.push(area([11, 1, 3, 2], What::Bin(bin::Bin { across: 3, deep: 2, scoop: true, label: "Nuts, Bolts, Washers, Fuses, Wire, Clips".into() })));
        d
    }
}
/// "No room for" line, naming what was left out.
pub fn left_out(names: &[String]) -> Option<String> {
    let shown = names.iter().take(6).cloned().collect::<Vec<_>>().join(", ");
    match names.len() {
        0 => None,
        n if n > 6 => Some(format!("No room for {shown} and {} more. Make the area bigger.", n - 6)),
        _ => Some(format!("No room for {shown}. Make the area bigger.")),
    }
}
