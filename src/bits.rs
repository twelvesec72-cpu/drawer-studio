//! 1/4 inch bits, drills and hex keys in holes; drills can lie in troughs.
use crate::drawer::{Drawer, Made};
use crate::rack::{grip, label, label_w, lay, names, Item, STRIP};
use crate::shape::Prim;
use crate::sizes::{self, BIT};
use case_studio::solid::cosd;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Bits {
    /// 0 bits, 1 drills, 2 hex keys.
    pub kind: usize,
    pub inch: bool, pub lying: bool,
    pub count: usize,
    /// Drills or keys.
    pub sizes: Vec<String>,
}
impl Default for Bits { fn default() -> Self { Bits { kind: 0, inch: false, lying: false, count: 30, sizes: vec![] } } }
impl Bits {
    pub fn all(kind: usize, inch: bool) -> Vec<String> {
        match kind { 1 => sizes::drills(inch).iter().map(|z| z.0.name.to_string()).collect(), 2 => names(sizes::keys(inch)), _ => vec![] }
    }
}
/// A six-sided hole or bar this far across its flats: the radius to its corners.
fn hex(flats: f64) -> f64 { flats / 2.0 / cosd(30.0) }
/// A round hole of 48 flats that a round bar of this size still goes through.
fn round(d: f64) -> f64 { d / 2.0 / cosd(3.75) }

pub fn make(d: &Drawer, e: [i64; 4], s: &Bits) -> Made {
    let has = |n: &str| s.sizes.iter().any(|x| x == n);
    match s.kind {
        0 => {
            let items = |_: f64| (0..s.count).map(|_| Item { size: [11.5, 11.5], name: String::new(), count: 1 }).collect();
            lay(d, e, 14.0, false, &items, &|b, _, _, [x, y]| {
                let at = [x + 5.75, y + 5.75, 3.0];
                b.cuts.push(Prim::Up(at, hex(BIT[0] + d.loose), 20.0, 6));
                b.tools.push(Prim::Up(at, hex(BIT[0]), BIT[1], 6));
            })
        }
        1 => {
            let set: Vec<(&str, f64, f64)> = sizes::drills(s.inch).iter().filter(|z| has(z.0.name)).map(|z| (z.0.name, z.0.mm, z.1)).collect();
            let width = |i: usize| (set[i].1 + d.loose + 3.0).max(label_w(set[i].0));
            let items = |_: f64| (0..set.len()).map(|i| Item { size: [width(i), STRIP + 1.0 + if s.lying { set[i].2 + 1.0 } else { set[i].1 + 2.0 }], name: set[i].0.into(), count: 1 }).collect();
            let fattest = set.iter().map(|z| z.1 / 2.0).fold(0.0, f64::max);
            let h = if s.lying { (3.0 + fattest + d.loose).max(5.0) } else { 20.0 };
            lay(d, e, h, s.lying, &items, &|b, i, _, [x, y]| {
                let (name, dia, long) = set[i];
                let w = width(i);
                let mid = x + w / 2.0;
                label(b, name, [x, y], w);
                if s.lying {
                    b.cuts.push(Prim::Along([mid, y + STRIP, h], round(dia + d.loose), long + 1.0, 48));
                    grip(b, x, w, y + STRIP + long / 2.0);
                    b.tools.push(Prim::Along([mid, y + STRIP + 0.5, h], dia / 2.0, long, 48));
                } else {
                    let at = [mid, y + STRIP + 1.0 + dia / 2.0, 3.0];
                    b.cuts.push(Prim::Up(at, round(dia + d.loose), 30.0, 48));
                    b.tools.push(Prim::Up(at, dia / 2.0, long, 48));
                }
            })
        }
        _ => {
            // The short arm goes in the hole and the long arm lies back over a rest.
            let set: Vec<(&str, f64, [f64; 2])> = sizes::keys(s.inch).iter().filter(|z| has(z.name)).map(|z| (z.name, z.mm, sizes::key_arms(z.mm))).collect();
            let width = |i: usize| (2.0 * hex(set[i].1 + d.loose) + 4.0).max(label_w(set[i].0));
            let items = |_: f64| (0..set.len()).map(|i| Item { size: [width(i), STRIP + 2.0 + set[i].2[0]], name: set[i].0.into(), count: 1 }).collect();
            // The hole is at most 14 deep; short keys get a raised floor so that their arm still shows.
            let h = 14.0;
            lay(d, e, h, true, &items, &|b, i, _, [x, y]| {
                let (name, mm, [long, short]) = set[i];
                let w = width(i);
                let (mid, front) = (x + w / 2.0, y + STRIP + 1.0);
                label(b, name, [x, y], w);
                let floor = 3f64.max(h + 3.0 + mm - short);
                let over = floor + short - mm;
                b.cuts.push(Prim::Up([mid, front + mm / 2.0, floor], hex(mm + d.loose), 30.0, 6));
                b.adds.push(Prim::Box([mid - w / 2.0 + 0.5, front + 0.6 * long, h - 1.0], [w - 1.0, 8.0, over - h + 1.0]));
                b.tools.push(Prim::Up([mid, front + mm / 2.0, floor], hex(mm), short - mm / 2.0, 6));
                b.tools.push(Prim::Along([mid, front, over + mm / 2.0], hex(mm), long, 6));
            })
        }
    }
}
