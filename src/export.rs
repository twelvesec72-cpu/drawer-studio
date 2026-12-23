//! Downloads: STLs with a print list, each different piece once.
use crate::bin::{self, Bin};
use crate::drawer::*;
use crate::rack::label;
use crate::shape::{Block, Prim};
use crate::sizes::{BIT, DRIVES, POST, SQUARE};
use crate::{bits::Bits, settings};
use case_studio::{solid::M, stl};
use std::io::Write;

/// One file to print, and how many times.
pub struct Print { pub make: Make, pub name: String, pub count: usize, pub areas: Vec<usize> }

/// The drawer's size, for a file name.
pub fn drawer_name(d: &Drawer) -> String { format!("drawer_{}x{}{}", d.show(d.w), d.show(d.d), if d.inches { "in" } else { "" }) }
/// Words safe in a file name on any system.
fn slug(t: &str) -> String {
    let mut out = String::new();
    for c in t.chars() {
        if c.is_ascii_alphanumeric() { out.push(c.to_ascii_lowercase()); } else if !out.is_empty() && !out.ends_with('-') { out.push('-'); }
    }
    out.chars().take(28).collect::<String>().trim_matches('-').to_string()
}
fn about(w: &What) -> String {
    match w {
        What::Bin(b) => ["bin", &slug(&b.label)].join("-"),
        What::Sockets(s) => format!("sockets-{}{}", slug(DRIVES[s.drive]), if s.inch { "-inch" } else { "-mm" }),
        What::Wrenches(w) => format!("wrenches{}", if w.inch { "-inch" } else { "-mm" }),
        What::Long(l) => if l.pliers { "pliers" } else { "screwdrivers" }.into(),
        What::Bits(b) => ["bits", "drills", "hex-keys"][b.kind].into(),
        What::Traced(t) => match t.tools.as_slice() { [one] => ["traced", &slug(&one.name)].join("-"), _ => "traced-tools".into() },
    }.trim_end_matches('-').to_string()
}
/// Every different piece of these areas.
pub fn prints(d: &Drawer, which: impl Fn(usize) -> bool) -> Vec<Print> {
    let mut out: Vec<Print> = Vec::new();
    for (i, a) in d.areas.iter().enumerate().filter(|x| which(x.0)) {
        for p in d.make(a).pieces {
            if let Some(o) = out.iter_mut().find(|o| o.make == p.make) {
                o.count += 1;
                if !o.areas.contains(&i) { o.areas.push(i); }
            } else { out.push(Print { make: p.make, name: about(&a.what), count: 1, areas: vec![i] }); }
        }
    }
    for (i, p) in out.iter_mut().enumerate() { p.name = format!("{:02}-{}{}", i + 1, p.name, if p.count > 1 { format!("_x{}", p.count) } else { String::new() }); }
    out
}
/// Its corner at zero, ready for the slicer.
pub fn printed(m: &Make) -> Result<M, String> {
    let s = m.solid();
    s.status().map_err(|e| format!("A piece could not be made: {e}"))?;
    let Some(b) = s.bounding_box() else { return Err("These settings make an empty piece.".into()) };
    Ok(s.translate(-b.min()[0], -b.min()[1], -b.min()[2]))
}
pub fn stl_of(m: &Make) -> Result<Vec<u8>, String> { Ok(stl::tris(&printed(m)?).stl_from("Drawer Studio")) }

/// Does `f` to everything, on as many threads as the PC has, in order.
pub fn all_of<T: Sync, R: Send>(list: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: Vec<std::sync::Mutex<Option<R>>> = list.iter().map(|_| None.into()).collect();
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(list.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(x) = list.get(i) else { break };
                let r = f(x);
                *out[i].lock().unwrap() = Some(r);
            });
        }
    });
    out.into_iter().map(|m| m.into_inner().unwrap().expect("every one is done")).collect()
}
fn zip(files: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>, String> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in files {
        z.start_file(name, opt).map_err(|e| e.to_string())?;
        z.write_all(&data).map_err(|e| e.to_string())?;
    }
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}
/// What to call a download, and what is in it. A single print is a plain STL.
pub fn download(d: &Drawer, area: Option<usize>) -> Result<(String, Vec<u8>), String> {
    let list = prints(d, |i| area.is_none_or(|a| a == i));
    if list.is_empty() { return Err("There is nothing to save yet. Draw an area first.".into()); }
    if let (Some(_), [one]) = (area, list.as_slice()) { return Ok((format!("{}.stl", &one.name[3..]), stl_of(&one.make)?)); }
    let mut text = vec![format!("Drawer {} x {} x {}", d.show(d.w), d.show(d.d), d.long(d.h)), String::new(),
        "Print every file the way up it is saved. No supports are needed.".into(),
        "The STL files are in millimetres, which is what slicers expect.".into(), String::new(),
        format!("{:<44} {:>5}   {}", "File", "Print", format!("Size, {}", d.unit()))];
    let mut files = Vec::new();
    let made = all_of(&list, |p| printed(&p.make).map(|m| (m.bounding_box().map(|b| b.max()).unwrap_or_default(), stl::tris(&m).stl_from("Drawer Studio"))));
    for (p, r) in list.iter().zip(made) {
        let (s, data) = r?;
        text.push(format!("{:<44} {:>4}x   {} x {} x {}", format!("{}.stl", p.name), p.count, d.show(s[0]), d.show(s[1]), d.show(s[2])));
        files.push((format!("{}.stl", p.name), data));
    }
    let magnets: usize = list.iter().map(|p| p.count * p.make.magnets().len()).sum();
    if magnets > 0 {
        text.extend([String::new(), format!("MAGNETS: {magnets} needed, {} across and {} thick.", d.fine(d.mag_w), d.fine(d.mag_t))]);
        for p in &list { text.push(format!("  {:<42} {} in each", p.name, p.make.magnets().len())); }
        text.extend(pause(d));
    }
    if list.iter().any(|p| matches!(&p.make, Make::Block(b) if b.slice.is_some())) {
        text.extend(["", "Pieces with dovetail tabs belong to one long holder: lower the second", "piece onto the first so that the tabs drop into place."].map(String::from));
    }
    if area.is_none() {
        text.extend([String::new(), "drawer.json is this layout. Drawer Studio's Open button reads it.".into()]);
        files.push(("drawer.json".into(), settings::text(d).into_bytes()));
    }
    files.insert(0, ("PRINT LIST.txt".into(), (text.join("\r\n") + "\r\n").into_bytes()));
    let name = match area { Some(i) => format!("{}.zip", about(&d.areas[i].what)), None => format!("{}.zip", drawer_name(d)) };
    Ok((name, zip(files)?))
}

/// How to put the magnets in.
fn pause(d: &Drawer) -> Vec<String> {
    let Some(m) = d.magnet() else { return vec![] };
    vec![String::new(), format!("In the slicer, add a pause at {:.1} mm, before the layer that closes the pockets.", m.top),
        "That height is for 0.2 mm layers. With others, pause after the last layer that".into(),
        "still shows the round pockets open. When it pauses, drop a magnet in each one,".into(),
        "check that it sits below the top layer, then carry on.".into(),
        "A dot of glue under each magnet stops the nozzle from pulling it out.".into(),
        "Magnets hold only in a steel drawer.".into()]
}
/// Small pieces that show whether the fits are right on this printer.
pub fn tests(d: &Drawer) -> Vec<(&'static str, Make)> {
    let mut posts = Block::new(74.0, 28.0, 4.0);
    for k in 0..3 {
        let x = 4.0 + 22.0 * k as f64;
        label(&mut posts, DRIVES[k], [x, 1.0], 22.0);
        posts.adds.push(Prim::Post([x + 11.0, 18.0, 3.0], SQUARE[k] - d.loose, POST[k] + 1.0));
    }
    let mut bits = Block::new(44.0, 16.0, 14.0);
    for k in 0..3 { bits.cuts.push(Prim::Up([10.0 + 12.0 * k as f64, 8.0, 3.0], (BIT[0] + d.loose) / 2.0 / case_studio::solid::cosd(30.0), 20.0, 6)); }
    let area = |c: i64, r: i64, what: What| Area { cells: (0..r).flat_map(|y| (0..c).map(move |x| (x, y))).collect(), what };
    // A 10 and a 13 mm wrench's slots, on a plate much shorter than the wrenches.
    let mut slots = Block::new(46.0, 34.0, 3.0);
    for (k, mm) in [(0, 10.0), (1, 13.0)] {
        let (mid, slot) = (12.0 + 21.0 * k as f64, crate::sizes::wrench_thick(mm) + d.loose);
        label(&mut slots, &mm.to_string(), [mid - 9.0, 1.0], 18.0);
        for x in [mid - slot / 2.0 - 3.1, mid + slot / 2.0] { slots.adds.push(Prim::Box([x, 14.0, 1.0], [3.1, 14.0, 2.0 + crate::rack::post_h(crate::sizes::wrench_head(mm))])); }
    }
    let mut out = vec![("socket posts", Make::Block(posts)), ("bit holes", Make::Block(bits)), ("wrench slots", Make::Block(slots))];
    if let Some(m) = d.magnet() {
        let side = 2.0 * m.half() + 4.0;
        let mut b = Block::new(side, side, m.need());
        b.magnet = Some(m);
        b.place_magnets();
        out.push(("magnet pocket", Make::Block(b)));
    }
    let mut joint = Block::new(44.0, 60.0, 3.0);
    for first in [true, false] {
        joint.slice = Some(crate::shape::Slice { from: if first { 0.0 } else { 30.0 }, to: if first { 30.0 } else { 60.0 }, first, last: !first });
        out.push((if first { "dovetail a" } else { "dovetail b" }, Make::Block(joint.clone())));
    }
    let small = Drawer { w: 60.0 + 2.0 * d.edge - d.gap, d: 45.0 + 2.0 * d.edge - d.gap, square: 80.0, h: 28.0, bin_h: 28.0, ..d.clone() };
    let made = bin::make(&Drawer { magnets: false, ..small.clone() }, &small.live(&area(1, 1, What::Bits(Bits::default()))), &Bin { label: "Bolts".into(), ..Default::default() });
    out.extend(made.pieces.into_iter().map(|p| ("labelled bin", p.make)));
    // The first of your own tools that fits the bed.
    let own = d.areas.iter().filter_map(|a| if let What::Traced(t) = &a.what { Some(&t.tools) } else { None }).flatten();
    out.extend(own.map(|s| crate::traced::frame(s, d.loose)).find(|b| d.fits_bed(b.w, b.d)).map(|b| ("tool outline", Make::Block(b))));
    out
}
pub fn test_prints(d: &Drawer) -> Result<(String, Vec<u8>), String> {
    let text = format!("Print these before a full drawer. They use your looseness of {}.\r\n\r\n\
socket posts   A socket should push on and lift off with one hand.\r\n\
bit holes      A 1/4 inch bit should drop in and stand up straight.\r\n\
wrench slots   A 10 and a 13 mm wrench should slide in on edge without rattling.\r\n\
dovetail a, b  Lower b onto a: the tabs should drop in and hold.\r\n\
labelled bin   The label should be easy to read and the ledge clean underneath.\r\n\r\n\
Too tight: raise Looseness under Fit. Too loose: lower it.\r\n", d.fine(d.loose));
    let text = if d.magnets { format!("{text}\r\nmagnet pocket  The magnet should drop in at the pause and be sealed in after it.\r\n{}\r\n", pause(d).join("\r\n")) } else { text };
    let all = tests(d);
    let text = if all.iter().any(|t| t.0 == "tool outline") { format!("{text}\r\ntool outline   Your traced tool should drop through this thin frame. If it does not,\r\n               measure the tool and type its length in, or raise Looseness.\r\n") } else { text };
    let mut files = vec![("READ ME.txt".to_string(), text.into_bytes())];
    for (name, m) in all { files.push((format!("test - {name}.stl"), stl_of(&m)?)); }
    Ok(("drawer_test_prints.zip".into(), zip(files)?))
}
