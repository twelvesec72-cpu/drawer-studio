//! Drives the real window with no screen. Pictures go to target/shots.
use drawer_studio::{app::App, bin::Bin, drawer::*, settings};
use eframe::egui::{self, accesskit::Role, pos2, vec2, Key, Pos2};
use egui_kittest::{kittest::Queryable, Harness};
use std::path::PathBuf;
use std::time::{Duration, Instant};

type H = Harness<'static, App>;
fn start(folder: Option<PathBuf>, size: [f32; 2]) -> H {
    let mut h = Harness::builder().with_size(size).with_max_steps(60).wgpu().build_eframe(move |cc| App::new(cc, folder));
    settle(&mut h);
    h
}
/// Until nothing is being worked out.
fn settle(h: &mut H) {
    let t = Instant::now();
    h.run_steps(3);
    while h.state().busy > 0 && t.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    h.run_steps(6);
    assert_eq!(h.state().busy, 0, "still rendering");
}
fn until(h: &mut H, what: &str, ok: impl Fn(&App) -> bool) {
    let t = Instant::now();
    while !ok(h.state()) {
        assert!(t.elapsed() < Duration::from_secs(20), "waited too long for {what}: {:?}", h.state().error);
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    settle(h);
}
fn shot(h: &mut H, name: &str) -> image::RgbaImage {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/shots");
    std::fs::create_dir_all(&dir).unwrap();
    let i = h.render().unwrap();
    i.save(dir.join(format!("{name}.png"))).unwrap();
    i
}
fn click(h: &mut H, role: Role, name: &str) {
    h.get_by_role_and_label(role, name).scroll_to_me();
    h.run_steps(12);
    h.get_by_role_and_label(role, name).click();
    settle(h);
}
fn seen(h: &H, name: &str) -> bool { h.query_all_by_label(name).next().is_some() }
fn no_error(h: &H) { assert_eq!(h.state().error, None); }
/// The middle of a square of the plan, on screen.
fn at(h: &H, c: i64, r: i64) -> Pos2 {
    let p = h.get_by_label_contains("Plan of the drawer").rect();
    let d = &h.state().d;
    pos2(p.left() + p.width() * (c as f32 + 0.5) / d.cols() as f32, p.bottom() - p.height() * (r as f32 + 0.5) / d.rows() as f32)
}
fn drag(h: &mut H, a: (i64, i64), b: (i64, i64)) {
    let (p, q) = (at(h, a.0, a.1), at(h, b.0, b.1));
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(2);
    h.hover_at(p + (q - p) * 0.5);
    h.run_steps(1);
    h.hover_at(q);
    h.run_steps(1);
    h.drop_at(q);
    settle(h);
}
fn tap(h: &mut H, q: (i64, i64), button: egui::PointerButton) {
    let pos = at(h, q.0, q.1);
    h.hover_at(pos);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    settle(h);
}
/// Long enough for a step to undo to be put away.
fn pause(h: &mut H) { std::thread::sleep(Duration::from_millis(450)); h.run_steps(3); settle(h); }
fn empty(size: [f32; 2]) -> H {
    let mut h = start(None, size);
    h.state_mut().d.areas.clear();
    settle(&mut h);
    pause(&mut h);
    h
}
fn kind(h: &mut H, name: &str) {
    click(h, Role::ComboBox, "What goes here");
    h.get_all_by_label(name).last().unwrap().click();
    settle(h);
}

#[test]
fn opens_with_the_example() {
    let mut h = start(None, [1440.0, 920.0]);
    no_error(&h);
    let i = shot(&mut h, "start");
    assert!(!seen(&h, "Usable height"), "sections start closed");
    let mid = i.get_pixel(930, 480);
    assert!(mid[0] < 215, "nothing on the stage: {mid:?}");
    assert!(h.state().shown.as_ref().unwrap().areas.iter().all(|a| a.0.is_none()));
    click(&mut h, Role::Button, "From above");
    shot(&mut h, "above");
    for s in ["Drawer & printer", "Fit & bins"] { click(&mut h, Role::DisclosureTriangle, s); }
    assert!(seen(&h, "Usable height") && seen(&h, "Looseness"));
    shot(&mut h, "sections");
}

#[test]
fn drawing_areas() {
    let mut h = empty([1440.0, 1300.0]);
    drag(&mut h, (0, 0), (3, 2));
    assert_eq!(h.state().d.areas.len(), 1);
    assert_eq!(h.state().d.areas[0].cells.len(), 12);
    assert!(seen(&h, "What goes here"), "a new area is chosen");
    // Growing it: a square beside it, then a drag out of it. That makes an L.
    pause(&mut h);
    tap(&mut h, (4, 0), egui::PointerButton::Primary);
    assert_eq!(h.state().d.areas[0].cells.len(), 13);
    drag(&mut h, (4, 0), (6, 0));
    assert_eq!((h.state().d.areas.len(), h.state().d.areas[0].cells.len()), (1, 15));
    assert!(seen(&h, "Dividers need a rectangle."));
    shot(&mut h, "l-shape");
    // A drag across a taken square leaves it alone.
    tap(&mut h, (0, 0), egui::PointerButton::Primary);
    assert_eq!(h.state().sel, None, "clicking it again lets go");
    drag(&mut h, (8, 0), (5, 3));
    let d = h.state().d.clone();
    assert_eq!(d.areas.len(), 2);
    assert!(d.areas[1].cells.iter().all(|q| !d.areas[0].cells.contains(q)));
    // Taking a square out, and undoing it.
    pause(&mut h);
    let was = h.state().d.clone();
    tap(&mut h, (8, 3), egui::PointerButton::Secondary);
    assert_eq!(h.state().d.areas[1].cells.len(), was.areas[1].cells.len() - 1);
    pause(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
    settle(&mut h);
    assert_eq!(h.state().d, was);
    click(&mut h, Role::Button, "Delete area");
    assert_eq!(h.state().d.areas.len(), 1);
    click(&mut h, Role::Button, "Clear");
    assert!(h.state().d.areas.is_empty());
    pause(&mut h);
    click(&mut h, Role::Button, "Undo");
    assert_eq!(h.state().d.areas.len(), 1);
    no_error(&h);
}

#[test]
fn every_kind_of_area() {
    let mut h = empty([1440.0, 1500.0]);
    drag(&mut h, (1, 1), (9, 7));
    for (name, expect) in [("Sockets", "Deep sockets"), ("Wrenches", "Lay them flat"), ("Long tools", "Longest one"), ("Bits and keys", "How many"), ("Bin", "Scoop")] {
        kind(&mut h, name);
        assert_eq!(h.state().d.areas[0].what.name(), name);
        assert!(seen(&h, expect), "{name} has no {expect}");
        no_error(&h);
        shot(&mut h, &format!("kind-{}", name.split(' ').next().unwrap().to_lowercase()));
    }
    // Sizes switch over with the drive, and can be picked one by one.
    kind(&mut h, "Sockets");
    click(&mut h, Role::Button, "1/4");
    click(&mut h, Role::Button, "None");
    assert!(h.query_by_label_contains("Choose at least one size").is_some());
    click(&mut h, Role::Button, "10");
    click(&mut h, Role::Button, "8");
    let What::Sockets(s) = h.state().d.areas[0].what.clone() else { panic!() };
    assert_eq!((s.drive, s.sizes), (0, vec!["8".to_string(), "10".into()]));
    click(&mut h, Role::Button, "Inch sizes");
    let What::Sockets(s) = h.state().d.areas[0].what.clone() else { panic!() };
    assert!(s.sizes.contains(&"3/8".to_string()));
    kind(&mut h, "Long tools");
    click(&mut h, Role::Button, "Pliers");
    assert!(seen(&h, "Thickness"));
    shot(&mut h, "kind-pliers");
    kind(&mut h, "Bits and keys");
    click(&mut h, Role::Button, "Hex keys");
    shot(&mut h, "kind-keys");
    click(&mut h, Role::Button, "Drills");
    assert!(h.query_by_label_contains("Too tall").is_some(), "drills stand taller than this drawer");
    shot(&mut h, "kind-too-tall");
    click(&mut h, Role::CheckBox, "Lay them down");
    assert!(h.query_by_label_contains("Too tall").is_none());
    shot(&mut h, "kind-drills");
    no_error(&h);
}

#[test]
fn problems_and_splits() {
    let mut h = empty([1100.0, 700.0]);
    drag(&mut h, (0, 0), (13, 8));
    assert!(h.state().shown.as_ref().unwrap().areas[0].1 >= 4, "a whole drawer is more than one piece");
    assert!(h.query_by_label_contains(" mm · ").is_some());
    shot(&mut h, "small-window");
    // Long tools in an L cannot be made; a small area cannot hold them all.
    h.state_mut().d.areas = vec![Area { cells: vec![(0, 0), (1, 0), (0, 1)], what: What::new(3) }, Area { cells: vec![(5, 0), (6, 0)], what: What::new(1) }];
    settle(&mut h);
    assert!(h.state().news(0).unwrap().0.as_ref().unwrap().contains("need a rectangle"));
    assert!(h.state().news(1).unwrap().0.as_ref().unwrap().contains("No room for"));
    assert!(h.query_by_label_contains("2 areas marked").is_some());
    shot(&mut h, "problems");
    // A smaller drawer hides an area but does not lose it.
    let was = h.state().d.clone();
    h.state_mut().d.w = 200.0;
    settle(&mut h);
    assert!(h.state().news(1).unwrap().0.as_ref().unwrap().contains("outside the drawer"));
    h.state_mut().d.w = was.w;
    settle(&mut h);
    assert_eq!(h.state().d, was);
    no_error(&h);
}

#[test]
fn downloads_and_memory() {
    let dir = std::env::temp_dir().join(format!("ds-window-{}", std::process::id()));
    let (keep, out) = (dir.join("settings"), dir.join("out"));
    std::fs::create_dir_all(&out).unwrap();
    let mut h = start(Some(keep.clone()), [1440.0, 1100.0]);
    h.state_mut().save_to = Some(out.clone());
    // Two equal bins, to be saved once.
    h.state_mut().d.areas.truncate(5);
    for c in [0, 3] { h.state_mut().d.areas.push(Area { cells: vec![(c, 0), (c + 1, 0)], what: What::Bin(Bin { label: "Same".into(), ..Default::default() }) }); }
    h.state_mut().sel = Some(5);
    settle(&mut h);
    let save = |h: &mut H, name: &str| {
        h.state_mut().status.clear();
        click(h, Role::Button, name);
        until(h, name, |a| a.status.starts_with("Saved"));
        h.state().status["Saved ".len()..].to_string()
    };
    assert_eq!(save(&mut h, "This area"), "bin-same.stl");
    let zipped = save(&mut h, "All pieces (.zip)");
    assert_eq!(zipped, "drawer_560x370.zip");
    click(&mut h, Role::DisclosureTriangle, "Fit & bins");
    assert_eq!(save(&mut h, "Save test prints (.zip)"), "drawer_test_prints.zip");
    let layout = save(&mut h, "Save as…");
    let files = |n: &str| -> Vec<(String, Vec<u8>)> {
        let mut z = zip::ZipArchive::new(std::fs::File::open(out.join(n)).unwrap()).unwrap();
        (0..z.len()).map(|i| { let mut f = z.by_index(i).unwrap(); let mut b = Vec::new(); std::io::Read::read_to_end(&mut f, &mut b).unwrap(); (f.name().unwrap().to_string(), b) }).collect()
    };
    let all = files(&zipped);
    let list = String::from_utf8(all[0].1.clone()).unwrap();
    println!("{list}");
    assert!(all.iter().any(|f| f.0.contains("bin-same_x2")), "equal bins are one file");
    assert_eq!(all.iter().filter(|f| f.0.ends_with(".stl")).count(), h.state().shown.as_ref().unwrap().different);
    for f in all.iter().filter(|f| f.0.ends_with(".stl")) { assert!(list.contains(&f.0)); stl(&f.0, &f.1); }
    let tests = files("drawer_test_prints.zip");
    assert_eq!(tests.len(), 7);
    for f in &tests[1..] { stl(&f.0, &f.1); }
    // The saved layout opens again, and so does the one in the zip.
    let was = h.state().d.clone();
    h.state_mut().d.areas.clear();
    settle(&mut h);
    h.state_mut().open_path(out.join(&layout));
    until(&mut h, "the layout", |a| !a.d.areas.is_empty());
    assert_eq!(h.state().d, was);
    assert_eq!(serde_json::from_slice::<Drawer>(&all.last().unwrap().1).unwrap(), was);
    // Something else does not.
    h.state_mut().open_path(out.join("bin-same.stl"));
    until(&mut h, "the message", |a| a.error.is_some());
    assert!(h.query_by_label_contains("not a Drawer Studio layout").is_some());
    assert_eq!(h.state().d, was);
    // Closed and opened again, it is all still there.
    eframe::App::on_exit(h.state_mut());
    drop(h);
    let h = start(Some(keep.clone()), [1440.0, 920.0]);
    assert_eq!(h.state().d, was);
    drop(h);
    // A damaged file is set aside.
    std::fs::write(keep.join("drawer.json"), b"{ half a").unwrap();
    assert_eq!(settings::load(&keep), Drawer::example());
    assert!(keep.join("drawer-unreadable.json").exists());
    std::fs::remove_dir_all(dir).unwrap();
}
/// A whole STL of a closed shape, sitting at zero.
fn stl(name: &str, b: &[u8]) {
    let n = u32::from_le_bytes(b[80..84].try_into().unwrap()) as usize;
    assert_eq!(b.len(), 84 + 50 * n, "{name}");
    assert!(b.starts_with(b"Drawer Studio"));
    let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let mut edges = std::collections::HashMap::new();
    let mut min = [f32::MAX; 3];
    for t in 0..n {
        let v: Vec<[u32; 3]> = (0..3).map(|k| [0, 1, 2].map(|a| { let x = f(84 + 50 * t + 12 + 12 * k + 4 * a); min[a] = min[a].min(x); (x + 0.0).to_bits() })).collect();
        for k in 0..3 { *edges.entry((v[k], v[(k + 1) % 3])).or_insert(0i32) += 1; *edges.entry((v[(k + 1) % 3], v[k])).or_insert(0) -= 1; }
    }
    assert!(edges.values().all(|n| *n == 0), "{name} is not closed");
    assert!(min.iter().all(|x| x.abs() < 1e-3), "{name} starts at {min:?}");
}

#[test]
fn numbers_at_their_ends() {
    let mut h = start(None, [1440.0, 920.0]);
    let set: [fn(&mut Drawer); 7] = [|d| { d.w = 1500.0; d.d = 1000.0; }, |d| { d.w = 80.0; d.d = 80.0; }, |d| d.h = 20.0, |d| d.square = 20.0, |d| d.square = 80.0,
        |d| { d.bed = [120.0, 120.0]; d.wall = 4.0; }, |d| { d.gap = 3.0; d.edge = 10.0; d.loose = 1.0; }];
    for (i, f) in set.iter().enumerate() {
        h.state_mut().d = Drawer::example();
        f(&mut h.state_mut().d);
        settle(&mut h);
        assert_eq!(h.state().error, None, "case {i}");
    }
    let _ = vec2(0.0, 0.0);
}

/// Close-ups of each kind with its tools hidden, for looking at.
#[test]
fn close_ups() {
    let mut h = empty([1440.0, 920.0]);
    h.state_mut().tools = false;
    let small = Drawer { w: 200.0, d: 160.0, ..Default::default() };
    let cells = |w: i64, d: i64| -> Vec<(i64, i64)> { (0..d).flat_map(|r| (0..w).map(move |c| (c, r))).collect() };
    for k in 0..5 {
        for side in [false, true] {
            let mut what = What::new(k);
            match &mut what {
                What::Bin(b) => { b.label = "M3, M4, M5".into(); b.across = 3; if side { b.across = 1; } }
                What::Sockets(s) => s.lying = side,
                What::Wrenches(w) => { w.flat = side; w.sizes = ["8", "10", "12"].map(String::from).to_vec(); }
                What::Long(l) => { l.length = 145.0; l.pliers = side; l.count = 4; }
                What::Bits(b) => { b.kind = if side { 1 } else { 2 }; b.lying = side; b.sizes = ["2", "3", "4", "5"].map(String::from).to_vec(); }
            }
            h.state_mut().d = Drawer { areas: vec![Area { cells: cells(5, 4), what }], ..small.clone() };
            settle(&mut h);
            h.state_mut().viewer.fit();
            h.run_steps(4);
            shot(&mut h, &format!("close-{k}{}", side as u8));
        }
    }
}

/// Types into the number box beside a label.
fn enter(h: &mut H, label: &str, text: &str) {
    let p = h.get_by_role_and_label(Role::SpinButton, label).rect().center();
    h.hover_at(p);
    h.drag_at(p);
    h.drop_at(p);
    h.run_steps(3);
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text(text.into()));
    h.run_steps(2);
    h.key_press(Key::Enter);
    settle(h);
}
#[test]
fn inches() {
    let dir = std::env::temp_dir().join(format!("ds-inch-{}", std::process::id()));
    let mut h = start(Some(dir.clone()), [1440.0, 1800.0]);
    for s in ["Drawer & printer", "Fit & bins"] { click(&mut h, Role::DisclosureTriangle, s); }
    h.state_mut().sel = Some(1);
    settle(&mut h);
    let was = h.state().d.clone();
    // Looking at it in inches, and back, moves nothing.
    click(&mut h, Role::Button, "Inches");
    let r = h.state().d.room(ends(&h.state().d.areas[1].cells));
    assert!(seen(&h, &format!("{:.2} × {:.2} in", r.w / 25.4, r.d / 25.4)), "sizes are not in inches");
    shot(&mut h, "inches");
    assert_eq!(h.state().d, Drawer { inches: true, ..was.clone() });
    pause(&mut h);
    h.state_mut().undo();
    assert_eq!(h.state().d, Drawer { inches: true, ..was.clone() }, "changing units is not a step to undo");
    // Fractions, and other units.
    enter(&mut h, "Inside width", "22 1/2");
    assert_eq!(h.state().d.w, 571.5);
    enter(&mut h, "Inside depth, front to back", "400 mm");
    assert_eq!(h.state().d.d, 400.0);
    enter(&mut h, "Usable height", "nonsense");
    assert_eq!(h.state().d.h, was.h);
    enter(&mut h, "Inside width", "9999");
    assert_eq!(h.state().d.w, 1500.0);
    pause(&mut h);
    h.state_mut().undo();
    settle(&mut h);
    assert!(h.state().d.inches);
    // Messages use them too.
    h.state_mut().d.h = 25.4;
    settle(&mut h);
    assert!(h.query_by_label_contains("the drawer is 1 in high").is_some());
    let now = h.state().d.clone();
    eframe::App::on_exit(h.state_mut());
    drop(h);
    let mut h = start(Some(dir.clone()), [1440.0, 920.0]);
    assert_eq!(h.state().d, now, "the units are remembered");
    click(&mut h, Role::Button, "mm");
    assert_eq!(h.state().d, Drawer { inches: false, ..now });
    drop(h);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn typed_lengths() {
    for (t, inches, want) in [("22", true, Some(22.0)), ("22 1/16", true, Some(22.0625)), ("22-1/16\"", true, Some(22.0625)), ("3/8", true, Some(0.375)), ("25.4mm", true, Some(1.0)), ("2 in", false, Some(50.8)),
        ("1 1/2 in", false, Some(38.1)), ("40,5", false, Some(40.5)), ("5 cm", false, Some(50.0)), ("1/0", true, None), ("", true, None), ("two", false, None), ("1/2/3", true, None)] {
        match (typed(t, inches), want) { (Some(a), Some(b)) => assert!((a - b).abs() < 1e-9, "{t}: {a}"), (a, b) => assert_eq!(a, b, "{t}") }
    }
}
/// The print list and file name follow the units; the STLs stay in mm.
#[test]
fn inch_print_list() {
    let mm = Drawer { areas: Drawer::example().areas[..2].to_vec(), ..Default::default() };
    let read = |d: &Drawer| {
        let (name, data) = drawer_studio::export::download(d, None).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).unwrap();
        let files: Vec<Vec<u8>> = (0..z.len()).map(|i| { let mut b = Vec::new(); std::io::Read::read_to_end(&mut z.by_index(i).unwrap(), &mut b).unwrap(); b }).collect();
        (name, files)
    };
    let (a, b) = (read(&mm), read(&Drawer { inches: true, ..mm.clone() }));
    assert_eq!((a.0.as_str(), b.0.as_str()), ("drawer_560x370.zip", "drawer_22.05x14.57in.zip"));
    assert!(String::from_utf8_lossy(&a.1[0]).contains("Size, mm") && String::from_utf8_lossy(&b.1[0]).contains("Size, in"));
    assert_eq!(a.1[1..3], b.1[1..3]);
}

#[test]
fn magnets() {
    let mut h = start(None, [1440.0, 1300.0]);
    click(&mut h, Role::DisclosureTriangle, "Magnets");
    assert!(!seen(&h, "Magnet diameter"), "its options wait until it is on");
    click(&mut h, Role::CheckBox, "Magnets in the bases");
    assert!(h.state().d.magnets && h.query_by_label_contains("Pause the print at 2.8 mm").is_some());
    assert!(h.query_by_label_contains("Magnets: 48").is_some());
    enter(&mut h, "Magnet diameter", "8");
    enter(&mut h, "Magnet thickness", "3");
    assert!(h.query_by_label_contains("Pause the print at 3.8 mm").is_some());
    shot(&mut h, "magnets");
    click(&mut h, Role::Button, "2");
    assert!(h.query_by_label_contains("Magnets: 24").is_some());
    no_error(&h);
    let (_, zip) = drawer_studio::export::download(&h.state().d, None).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let (name, mut b) = (f.name().unwrap().to_string(), Vec::new());
        std::io::Read::read_to_end(&mut f, &mut b).unwrap();
        if name.ends_with(".stl") { stl(&name, &b); }
        if name.ends_with(".txt") {
            let t = String::from_utf8(b).unwrap();
            println!("{t}");
            assert!(t.contains("MAGNETS: 24 needed") && t.contains("add a pause at 3.8 mm"));
        }
    }
    // An L keeps its magnets in its own corners.
    h.state_mut().d.areas = vec![Area { cells: vec![(0, 0), (1, 0), (2, 0), (0, 1), (0, 2)], what: What::new(0) }];
    h.state_mut().d.mag_n = 4;
    settle(&mut h);
    h.state_mut().viewer.fit();
    h.run_steps(3);
    shot(&mut h, "magnets-l");
    // Bins close up, for looking at.
    for (n, w, cells, across) in [("bin-a", 160.0, vec![(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)], 2), ("bin-b", 160.0, vec![(0, 0), (1, 0), (2, 0), (0, 1), (0, 2)], 1)] {
        h.state_mut().d = Drawer { w, d: 122.0, magnets: true, areas: vec![Area { cells, what: What::Bin(Bin { across, label: "M3, M4".into(), ..Default::default() }) }], ..Default::default() };
        settle(&mut h);
        h.state_mut().viewer.phi = 0.9;
        h.state_mut().viewer.fit();
        h.run_steps(3);
        shot(&mut h, n);
    }
}
