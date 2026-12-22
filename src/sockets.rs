//! Sockets on square posts, or lying in troughs.
use crate::drawer::{Drawer, Made};
use crate::rack::{label, label_w, lay, names, Item, STRIP};
use crate::shape::Prim;
use crate::sizes::{self, POST, SQUARE};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sockets {
    /// 0, 1, 2: 1/4, 3/8, 1/2 inch.
    pub drive: usize,
    pub inch: bool, pub deep: bool, pub lying: bool,
    pub sizes: Vec<String>,
    /// Between sockets.
    pub room: f64,
}
impl Default for Sockets {
    fn default() -> Self { Sockets { drive: 1, inch: false, deep: false, lying: false, sizes: names(sizes::sockets(1, false)), room: 3.0 } }
}
const BASE: f64 = 4.0;

pub fn make(d: &Drawer, e: [i64; 4], s: &Sockets) -> Made {
    let k = s.drive;
    let set: Vec<(&str, f64, f64)> = sizes::sockets(k, s.inch).iter().filter(|z| s.sizes.iter().any(|n| n == z.name))
        .map(|z| (z.name, sizes::socket_width(k, z.mm), sizes::socket_length(k, z.mm, s.deep))).collect();
    let width = |i: usize| (set[i].1 + s.room.max(d.loose + 1.0)).max(label_w(set[i].0));
    let items = |_: f64| (0..set.len()).map(|i| Item { size: [width(i), STRIP + 1.0 + if s.lying { set[i].2 + 1.0 } else { set[i].1 }], name: set[i].0.into(), count: 1 }).collect();
    let fattest = set.iter().map(|z| z.1 / 2.0).fold(4.0, f64::max);
    let h = if s.lying { 2.0 + fattest + d.loose } else { BASE };
    lay(d, e, h, false, &items, &|b, i, _, [x, y]| {
        let (name, wide, long) = set[i];
        let (w, r) = (width(i), wide / 2.0);
        let mid = x + w / 2.0;
        label(b, name, [x, y], w);
        if s.lying {
            b.cuts.push(Prim::Along([mid, y + STRIP, h], r + d.loose / 2.0, long + 1.0, 48));
            b.tools.push(Prim::Along([mid, y + STRIP + 0.5, h], r, long, 48));
        } else {
            let at = [mid, y + STRIP + 0.5 + r];
            // Sunk into the base a little, so that the two are one solid.
            b.adds.push(Prim::Post([at[0], at[1], BASE - 1.0], SQUARE[k] - d.loose, POST[k] + 1.0));
            b.tools.push(Prim::Socket([at[0], at[1], BASE], r, long, [SQUARE[k] + 0.05, POST[k] + 0.5]));
        }
    })
}
