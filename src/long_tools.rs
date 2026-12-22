//! Screwdrivers in cradles, handles alternating; pliers on edge or flat.
use crate::drawer::{Drawer, Made};
use crate::rack::{self, lay, Item, Tool};
use crate::shape::Prim;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Long {
    pub pliers: bool, pub flat: bool, pub count: usize,
    /// Of the longest one; across the handle (both handles, for pliers).
    pub length: f64, pub width: f64,
    /// Pliers only.
    pub thick: f64,
}
impl Default for Long { fn default() -> Self { Long { pliers: false, flat: false, count: 6, length: 220.0, width: 32.0, thick: 8.0 } } }
impl Long {
    /// Sizes to start from for each kind.
    pub fn start(pliers: bool) -> Self {
        if pliers { Long { pliers, length: 200.0, width: 55.0, thick: 12.0, count: 4, flat: false } } else { Long::default() }
    }
}
const PLATE: f64 = 3.0;
/// How much of a screwdriver is handle, at most.
const HANDLE: f64 = 0.45;

pub fn make(d: &Drawer, e: [i64; 4], s: &Long) -> Made {
    if s.pliers {
        let set: Vec<Tool> = (0..s.count).map(|_| Tool { name: String::new(), long: s.length, wide: s.width, thick: s.thick }).collect();
        return rack::make(d, e, &set, s.flat);
    }
    let r = s.width / 2.0;
    let shaft = (r * 0.35).clamp(2.0, 5.0).min(r);
    let step = r + shaft + 2.0 + 2.0 * d.loose;
    let edge = r + d.loose + 1.0;
    // Neighbours share the space between their handles, so a whole row is placed as one.
    let rows = |w: f64| -> Vec<usize> {
        let most = (((w - 2.0 * edge) / step + 1e-6).floor() + 1.0).max(1.0) as usize;
        (0..s.count.div_ceil(most)).map(|i| most.min(s.count - i * most)).collect()
    };
    let size = |n: usize| [2.0 * edge + step * (n - 1) as f64, s.length + 2.0];
    let items = |w: f64| rows(w).into_iter().map(|n| Item { size: size(n), name: String::new(), count: n }).collect();
    lay(d, e, PLATE, true, &items, &|b, i, item, [x, y]| {
        let n = item.count;
        let z = PLATE + 1.0 + r;
        for at in [0.2, 0.8] {
            b.adds.push(Prim::Box([x, y + 1.0 + at * s.length - 6.0, 1.0], [size(n)[0], 12.0, z - 1.0]));
        }
        let grip = HANDLE * s.length;
        for k in 0..n {
            let mx = x + edge + step * k as f64;
            let (hy, sy) = if (i + k) % 2 == 0 { (y + 1.0, y + 1.0 + grip) } else { (y + 1.0 + s.length - grip, y + 1.0) };
            b.cuts.push(Prim::Along([mx, hy - 0.5, z], r + d.loose / 2.0, grip + 1.0, 48));
            b.cuts.push(Prim::Along([mx, sy - 0.5, z], shaft + d.loose / 2.0, s.length - grip + 1.0, 24));
            b.tools.push(Prim::Along([mx, hy, z], r, grip, 48));
            b.tools.push(Prim::Along([mx, sy, z], shaft, s.length - grip, 24));
        }
    })
}
