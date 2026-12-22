//! Combination wrenches, on edge or flat.
use crate::drawer::{Drawer, Made};
use crate::rack::{self, names, Tool};
use crate::sizes;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Wrenches { pub inch: bool, pub flat: bool, pub sizes: Vec<String> }
impl Default for Wrenches { fn default() -> Self { Wrenches { inch: false, flat: false, sizes: names(sizes::wrenches(false)) } } }

pub fn make(d: &Drawer, e: [i64; 4], s: &Wrenches) -> Made {
    let set: Vec<Tool> = sizes::wrenches(s.inch).iter().filter(|z| s.sizes.iter().any(|n| n == z.name))
        .map(|z| Tool { name: z.name.into(), long: sizes::wrench_length(z.mm), wide: sizes::wrench_head(z.mm), thick: sizes::wrench_thick(z.mm) }).collect();
    rack::make(d, e, &set, s.flat)
}
