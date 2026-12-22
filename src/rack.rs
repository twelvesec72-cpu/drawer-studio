//! What all the tool holders share: laying items out on blocks that fill an
//! area, whichever way round takes more, and racks for flat tools.
use crate::drawer::{left_out, share, Drawer, Made, Make, Piece, Room};
use crate::shape::{flow, Block, Label, Prim, Slice, TAB};
use case_studio::text;

/// Something to place: the ground it takes, its size label, and how many tools it is.
pub struct Item { pub size: [f64; 2], pub name: String, pub count: usize }
/// Depth of the strip in front of an item for its label.
pub const STRIP: f64 = 9.0;
/// Kept clear along the edges of a block.
const RIM: f64 = 2.0;

/// The least width a label needs to be printable.
pub fn label_w(name: &str) -> f64 { text::shape(name, "Sans Bold", 10.0, 16.0).1[2] * 0.3 + 1.5 }
pub fn label(b: &mut Block, name: &str, at: [f64; 2], w: f64) {
    b.labels.extend(Label::fit(name, [at[0] + w / 2.0, at[1] + STRIP / 2.0], w - 1.0, 6.5, b.h));
}

/// Rooms seen along the tools: where, across, along, and how many slices along.
fn rooms(d: &Drawer, e: [i64; 4], turned: bool, joined: bool) -> Option<Vec<(Room, usize)>> {
    if !joined { return Some(d.rooms(e)?.into_iter().map(|r| (r, 1)).collect()); }
    let (across, along) = if turned { (e[3], e[2]) } else { (e[2], e[3]) };
    let size = |n: i64| { let r = d.room(if turned { [0, 0, along, n] } else { [0, 0, n, along] }); if turned { (r.d, r.w) } else { (r.w, r.d) } };
    let mut best: Option<(i64, usize)> = None;
    for k in 1..=across {
        let (w, l) = size((across + k - 1) / k);
        for n in 1..=12usize {
            let piece = l / n as f64 + if n > 1 { TAB } else { 0.0 };
            if d.fits_bed(w, piece) {
                if best.is_none_or(|b| k * (n as i64) < b.0 * b.1 as i64) { best = Some((k, n)); }
                break;
            }
        }
    }
    let (k, n) = best?;
    Some(share(across, k).into_iter().map(|(a, c)| (d.room(if turned { [e[0], e[1] + a, e[2], c] } else { [e[0] + a, e[1], c, e[3]] }), n)).collect())
}

/// Fills an area with blocks of height `h` holding the items. `items` is asked
/// for the width there is; `put` adds one item at its front left corner.
/// `joined` blocks too long for the bed are sliced and dovetailed.
pub fn lay(d: &Drawer, e: [i64; 4], h: f64, joined: bool, items: &dyn Fn(f64) -> Vec<Item>, put: &dyn Fn(&mut Block, usize, &Item, [f64; 2])) -> Made {
    let mut best: Option<(usize, usize, Made)> = None;
    for turned in [false, true] {
        let Some(rooms) = rooms(d, e, turned, joined) else { continue };
        let dims: Vec<[f64; 2]> = rooms.iter().map(|(r, _)| if turned { [r.d, r.w] } else { [r.w, r.d] }).collect();
        let inner = |s: &[f64; 2]| [s[0] - 2.0 * RIM, s[1] - 2.0 * RIM];
        let all = items(dims.iter().map(|s| inner(s)[0]).fold(f64::MAX, f64::min));
        // Anything too big for every block would only hold up the rest.
        let (mut wait, mut out): (Vec<usize>, Vec<usize>) = (0..all.len()).partition(|i| dims.iter().map(inner).any(|s| all[*i].size[0] <= s[0] && all[*i].size[1] <= s[1]));
        let mut made = Made::default();
        for ((room, slices), s) in rooms.iter().zip(&dims) {
            let mut b = Block::new(s[0], s[1], h);
            let [w, l] = inner(s);
            let sizes: Vec<[f64; 2]> = wait.iter().map(|i| all[*i].size).collect();
            let spots = flow(&sizes, w, l);
            for (i, p) in wait.iter().zip(&spots) { put(&mut b, *i, &all[*i], [p[0] + RIM, p[1] + RIM]); }
            wait.drain(..spots.len());
            if let Some(m) = d.magnet() { b.make_room(m); }
            let top = b.tools.iter().chain(&b.adds).map(Prim::top).fold(b.h, f64::max);
            for k in 0..*slices {
                let mut b = b.clone();
                let at = |k: usize| s[1] * k as f64 / *slices as f64;
                if *slices > 1 { b.slice = Some(Slice { from: at(k), to: at(k + 1), first: k == 0, last: k + 1 == *slices }); }
                b.place_magnets();
                made.pieces.push(Piece { make: Make::Block(b), at: room.at, turned: turned.then_some(s[1]), top });
            }
        }
        out.extend(wait);
        out.sort();
        let lost: usize = out.iter().map(|i| all[*i].count).sum();
        let total: usize = all.iter().map(|i| i.count).sum();
        made.warn = if total == 0 { Some("Choose at least one size.".into()) }
            else if lost > 0 && all.iter().all(|i| i.name.is_empty()) { Some(format!("Room for {} of {total}. Make the area bigger.", total - lost)) }
            else { left_out(&out.iter().map(|i| all[*i].name.clone()).collect::<Vec<_>>()) };
        if best.as_ref().is_none_or(|b| (lost, made.pieces.len()) < (b.0, b.1)) { best = Some((lost, made.pieces.len(), made)); }
    }
    best.map(|b| b.2).unwrap_or(Made { pieces: vec![], warn: Some("One square of the plan is bigger than your printer's bed.".into()) })
}

/// A flat tool: its length, its widest part, its thickest part.
pub struct Tool { pub name: String, pub long: f64, pub wide: f64, pub thick: f64 }
/// Between slots.
const WALL: f64 = 6.0;
/// How high posts stand beside a tool: over half way, but not so high that they snap.
pub fn post_h(wide: f64) -> f64 { (0.55 * wide).min(22.0) }
const PLATE: f64 = 3.0;

/// Tools on edge between pairs of posts, or lying flat in shallow channels.
pub fn make(d: &Drawer, e: [i64; 4], tools: &[Tool], flat: bool) -> Made {
    let strip = if tools.iter().all(|t| t.name.is_empty()) { 0.0 } else { STRIP };
    let body = |t: &Tool| if flat { t.wide + d.loose + 0.5 + 2.0 } else { t.thick + d.loose + WALL };
    let width = |t: &Tool| body(t).max(label_w(&t.name));
    let items = |_: f64| tools.iter().map(|t| Item { size: [width(t), strip + t.long + 2.0], name: t.name.clone(), count: 1 }).collect();
    let deepest = tools.iter().map(|t| t.thick).fold(0.0, f64::max);
    let h = if flat { 5.0 + 0.7 * deepest } else { PLATE };
    lay(d, e, h, true, &items, &|b, i, _, [x, y]| {
        let t = &tools[i];
        let w = width(t);
        let (mid, y0) = (x + w / 2.0, y + strip);
        label(b, &t.name, [x, y], w);
        if flat {
            let (slot, z) = (t.wide + d.loose + 0.5, h - 0.7 * t.thick);
            b.cuts.push(Prim::Box([mid - slot / 2.0, y0, z], [slot, t.long + 2.0, t.thick + 1.0]));
            grip(b, x, w, y0 + t.long / 2.0);
            b.tools.push(Prim::Box([mid - t.wide / 2.0, y0 + 1.0, z], [t.wide, t.long, t.thick]));
        } else {
            let slot = t.thick + d.loose;
            for at in [4f64.min(t.long * 0.1), 0.7 * t.long] {
                for (x0, x1) in [(mid - slot / 2.0 - WALL / 2.0 - 0.1, mid - slot / 2.0), (mid + slot / 2.0, mid + slot / 2.0 + WALL / 2.0 + 0.1)] {
                    b.adds.push(Prim::Box([x0, y0 + at, 1.0], [x1 - x0, 14.0, PLATE - 1.0 + post_h(t.wide)]));
                }
            }
            b.tools.push(Prim::Box([mid - t.thick / 2.0, y0 + 1.0, PLATE], [t.thick, t.long, t.wide]));
        }
    })
}
/// Finger room across an item, so it can be picked up out of its channel.
pub fn grip(b: &mut Block, x: f64, w: f64, y: f64) {
    let (x0, x1) = ((x - 4.0).max(RIM), (x + w + 4.0).min(b.w - RIM));
    b.cuts.push(Prim::Box([x0, y - 8.0, 2.0], [x1 - x0, 16.0, b.h]));
}
/// Every size's name, for a fresh choice.
pub fn names(l: &[crate::sizes::Size]) -> Vec<String> { l.iter().map(|s| s.name.to_string()).collect() }
