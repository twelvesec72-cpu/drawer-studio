//! Drives the real window with no screen. Pictures go to target/shots.
mod made;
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
        assert!(t.elapsed() < Duration::from_secs(90), "waited too long for {what}: {:?}", h.state().error);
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
    for (name, expect) in [("Sockets", "Deep sockets"), ("Wrenches", "Lay them flat"), ("Long tools", "Longest one"), ("Bits and keys", "How many"), ("Traced tools", "Your tools"), ("Bin", "Scoop")] {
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

/// An outline from a file to a finished pocket, kept for the next time.
#[test]
fn traced_tools() {
    let dir = std::env::temp_dir().join(format!("ds-traced-{}", std::process::id()));
    let (keep, out) = (dir.join("settings"), dir.join("out"));
    std::fs::create_dir_all(&out).unwrap();
    let svg = dir.join("my_pliers.svg");
    std::fs::write(&svg, r##"<svg xmlns="http://www.w3.org/2000/svg" width="62mm" height="182mm" viewBox="-31 -91 62 182"><path d="M0-90C8-88 12-60 12-45 28-20 30 30 26 90L14 90C16 40 12 10 0-10-12 10-16 40-14 90L-26 90C-30 30-28-20-12-45-12-60-8-88 0-90Z"/></svg>"##).unwrap();
    let mut h = start(Some(keep.clone()), [1440.0, 1500.0]);
    h.state_mut().save_to = Some(out.clone());
    h.state_mut().d.areas.clear();
    settle(&mut h);
    drag(&mut h, (0, 0), (4, 5));
    kind(&mut h, "Traced tools");
    assert!(h.query_by_label_contains("Add a tool to this area").is_some());
    h.state_mut().open_tool(svg);
    until(&mut h, "the outline", |a| a.library.len() == 1);
    let tool = |h: &H| { let What::Traced(t) = &h.state().d.areas[0].what else { panic!() }; t.tools.clone() };
    assert_eq!((tool(&h).len(), tool(&h)[0].name.as_str()), (1, "my pliers"));
    assert!((tool(&h)[0].size()[1] - 180.0).abs() < 0.1);
    assert_eq!(h.state().news(0).unwrap(), &(None, 1));
    shot(&mut h, "traced");
    // The measured length scales it all, and the library follows.
    let wide = tool(&h)[0].size()[0];
    enter(&mut h, "Length", "190");
    let s = tool(&h)[0].clone();
    assert!((s.size()[1] - 190.0).abs() < 0.01 && (s.size()[0] - wide * 190.0 / 180.0).abs() < 0.02, "{:?}", s.size());
    enter(&mut h, "Thickness", "12");
    assert_eq!(tool(&h)[0].thick, 12.0);
    assert_eq!(h.state().library.iter().next(), Some(&tool(&h)[0].shape));
    // Finger holes: one comes with it; another, made round, then taken out.
    assert_eq!((tool(&h)[0].fingers.len(), tool(&h)[0].fingers[0].kind), (1, 2));
    click(&mut h, Role::Button, "Size");
    enter(&mut h, "Hole width", "26");
    assert_eq!(tool(&h)[0].fingers[0].wide, 26.0);
    click(&mut h, Role::Button, "Oval");
    assert_eq!(tool(&h)[0].fingers[0].kind, 1);
    shot(&mut h, "traced-hole");
    click(&mut h, Role::Button, "Add");
    assert_eq!(tool(&h).len(), 2);
    shot(&mut h, "traced-two");
    click(&mut h, Role::DisclosureTriangle, "Fit & bins");
    click(&mut h, Role::Button, "Save test prints (.zip)");
    until(&mut h, "the test prints", |a| a.status.starts_with("Saved"));
    let mut z = zip::ZipArchive::new(std::fs::File::open(out.join("drawer_test_prints.zip")).unwrap()).unwrap();
    let mut b = Vec::new();
    std::io::Read::read_to_end(&mut z.by_name("test - tool outline.stl").unwrap(), &mut b).unwrap();
    stl("tool outline", &b);
    // Closed and opened again: the drawer and the tools are still there.
    let was = h.state().d.clone();
    eframe::App::on_exit(h.state_mut());
    drop(h);
    let mut h = start(Some(keep.clone()), [1440.0, 1500.0]);
    assert_eq!((h.state().d.clone(), h.state().library.len()), (was.clone(), 1));
    // Deleting takes two clicks, and leaves the drawer alone.
    h.state_mut().sel = Some(0);
    settle(&mut h);
    click(&mut h, Role::Button, "Delete");
    assert_eq!(h.state().library.len(), 1);
    click(&mut h, Role::Button, "Delete it");
    assert_eq!((h.state().library.len(), h.state().d.clone()), (0, was));
    assert_eq!(std::fs::read_dir(keep.join("tools")).unwrap().count(), 0);
    no_error(&h);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Photo to pocket: the paper, the tools on it, an outline put right, and an area with them in.
#[test]
fn from_a_photo() {
    let dir = std::env::temp_dir().join(format!("ds-photo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("tools.jpg");
    let sheet = drawer_studio::photo::SHEETS[0].1;
    let bar = |l: f64| vec![[-9.0, -l], [9.0, -l], [9.0, l], [-9.0, l]];
    // A spanner, a red bar in two pieces, and a green thing to leave out.
    let things = [
        made::Thing { at: made::turned(&made::spanner(), 10.0, [60.0, 140.0]), colour: [38.0, 40.0, 44.0] },
        made::Thing { at: made::turned(&bar(30.0), 0.0, [130.0, 180.0]), colour: [178.0, 40.0, 34.0] },
        made::Thing { at: made::turned(&bar(25.0), 0.0, [130.0, 119.0]), colour: [178.0, 40.0, 34.0] },
        made::Thing { at: made::turned(&bar(10.0), 0.0, [185.0, 60.0]), colour: [30.0, 110.0, 60.0] },
    ];
    let c = [[190.0, 160.0], [1310.0, 130.0], [1370.0, 1560.0], [140.0, 1600.0]];
    made::photo([1500, 1760], sheet, c, &things).save(&file).unwrap();
    let mut h = empty([1440.0, 1000.0]);
    drag(&mut h, (0, 0), (4, 5));
    kind(&mut h, "Traced tools");
    h.state_mut().open_photo(file.clone());
    until(&mut h, "the photo", |a| a.photo.is_some());
    h.run_steps(4);
    shot(&mut h, "photo-paper");
    // A corner pulled away, and put back where it belongs.
    let pull = |h: &mut H, a: Pos2, b: Pos2, name: Option<&str>| {
        h.hover_at(a); h.run_steps(1); h.drag_at(a); h.run_steps(2);
        for k in 1..=4 { h.hover_at(a + (b - a) * k as f32 / 4.0); h.run_steps(1); }
        if let Some(n) = name { shot(h, n); }
        h.drop_at(b);
        h.run_steps(3);
    };
    let was = h.state().photo.as_ref().unwrap().corners;
    for i in 0..4 { assert!((was[i][0] - c[i][0]).hypot(was[i][1] - c[i][1]) < 3.0, "{was:?}"); }
    let from = h.state().photo.as_ref().unwrap().screen(was[2]);
    pull(&mut h, from, from + vec2(-60.0, -40.0), Some("photo-corner"));
    let now = h.state().photo.as_ref().unwrap().corners;
    assert!(now[2][0] < was[2][0] - 40.0 && now[0] == was[0], "{now:?}");
    let off = h.state().photo.as_ref().unwrap().screen(now[2]);
    pull(&mut h, off, from, None);
    let now = h.state().photo.as_ref().unwrap().corners;
    assert!((now[2][0] - was[2][0]).abs() < 2.0 && (now[2][1] - was[2][1]).abs() < 2.0, "{now:?} {was:?}");
    // Another sheet from the list, and back.
    click(&mut h, Role::ComboBox, "The tools are lying on");
    shot(&mut h, "photo-sheets");
    click(&mut h, Role::Button, "Index card, 4 × 6 in");
    assert_eq!(h.state().photo.as_ref().unwrap().sheet, 2);
    click(&mut h, Role::ComboBox, "The tools are lying on");
    click(&mut h, Role::Button, "Letter paper, 8 1/2 × 11 in");
    h.get_by_role_and_label(Role::Button, "Trace the tools").click();
    h.run_steps(2);
    until(&mut h, "the outlines", |a| !a.photo.as_ref().unwrap().cuts.is_empty());
    assert_eq!(h.state().photo.as_ref().unwrap().cuts.len(), 4);
    shot(&mut h, "photo-tools");
    // Clicked in the photo: all but the two red pieces are left out, and those are joined.
    let y = |h: &H, i: usize| h.state().photo.as_ref().unwrap().cuts[i].shape.size();
    let find = |h: &H, long: f64| (0..h.state().photo.as_ref().unwrap().cuts.len()).find(|i| (y(h, *i)[1] - long).abs() < 1.0).unwrap_or_else(|| panic!("nothing {long} long"));
    let press = |h: &mut H, pos: Pos2| {
        h.hover_at(pos); h.run_steps(1);
        for pressed in [true, false] { h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }); h.run_steps(1); }
        h.run_steps(3);
    };
    let (long, small) = (find(&h, 120.0), find(&h, 20.0));
    for i in [long, small] { let p = h.state().photo.as_ref().unwrap().at(i); press(&mut h, p); assert!(!h.state().photo.as_ref().unwrap().cuts[i].on); }
    click(&mut h, Role::Button, "Join these into one");
    assert_eq!(h.state().photo.as_ref().unwrap().cuts.len(), 3);
    let red = find(&h, 116.0);
    let long = find(&h, 120.0);
    let p = h.state().photo.as_ref().unwrap().at(long);
    press(&mut h, p);
    let p = h.get_by_role_and_label(Role::TextInput, &format!("Name of tool {}", long + 1)).rect().center();
    press(&mut h, p);
    h.event(egui::Event::Text("Spanner".into()));
    h.run_steps(3);
    // The outline put right over the photo: a point pulled out, then undone.
    let n = (0..3).filter(|i| h.state().photo.as_ref().unwrap().cuts[*i].on && *i < red).count();
    h.get_all_by_role_and_label(Role::Button, "Fix outline").nth(n).unwrap().click();
    h.run_steps(6);
    shot(&mut h, "photo-fix");
    let v = h.state().photo.as_ref().unwrap().cuts[red].shape.loops[0][0];
    let a = h.state().photo.as_ref().unwrap().editor.as_ref().unwrap().screen(v);
    pull(&mut h, a, a + vec2(30.0, 20.0), None);
    let there = |h: &H| h.state().photo.as_ref().unwrap().cuts[red].shape.loops[0].contains(&v);
    assert!(!there(&h));
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
    h.run_steps(4);
    assert!(there(&h));
    click(&mut h, Role::Button, "Done");
    click(&mut h, Role::Button, "Add 2 to your tools");
    assert!(h.state().photo.is_none());
    let What::Traced(t) = &h.state().d.areas[0].what else { panic!() };
    let mut names: Vec<(&str, f64)> = t.tools.iter().map(|t| (t.name.as_str(), t.size()[1].round())).collect();
    names.sort_by(|a, b| a.0.cmp(b.0));
    assert_eq!((names[1], names.len(), h.state().library.len()), (("Spanner", 120.0), 2, 2));
    settle(&mut h);
    shot(&mut h, "photo-done");
    no_error(&h);
    // Something else by the same name says so, and changes nothing.
    std::fs::write(&file, b"not a photo").unwrap();
    h.state_mut().open_photo(file);
    until(&mut h, "the refusal", |a| a.error.is_some());
    assert!(h.state().photo.is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Putting an outline right with the mouse.
#[test]
fn fixing_an_outline() {
    use drawer_studio::{library::{Finger, Shape}, traced::Traced};
    let mut h = empty([1440.0, 1100.0]);
    // A bar with a dent in one long side, 20 by 120.
    let p = [[-10.0, -60.0], [10.0, -60.0], [10.0, -20.0], [5.0, -10.0], [6.0, 5.0], [10.0, 20.0], [10.0, 60.0], [-10.0, 60.0]];
    let s = Shape { name: "Bar".into(), loops: vec![p.to_vec()], thick: 10.0, fingers: vec![Finger { kind: 2, at: [0.0, 40.0], long: 38.0, wide: 14.0, turn: 0.0 }] };
    let cells = (0..5).flat_map(|r| (0..4).map(move |c| (c, r))).collect();
    h.state_mut().library.add(s.clone());
    h.state_mut().d.areas = vec![Area { cells, what: What::Traced(Traced { tools: vec![s.into()], ..Default::default() }) }];
    h.state_mut().sel = Some(0);
    pause(&mut h);
    click(&mut h, Role::Button, "Edit");
    click(&mut h, Role::Button, "Edit outline and holes");
    let tool = |h: &H| { let What::Traced(t) = &h.state().d.areas[0].what else { panic!() }; t.tools[0].shape.clone() };
    let at = |h: &H, p: [f64; 2]| h.state().editor.as_ref().expect("the editor is open").screen(p);
    let press = |h: &mut H, pos: Pos2, button: egui::PointerButton, modifiers: egui::Modifiers| {
        h.hover_at(pos);
        h.run_steps(1);
        for pressed in [true, false] { h.event(egui::Event::PointerButton { pos, button, pressed, modifiers }); h.run_steps(1); }
        settle(h);
    };
    let pull = |h: &mut H, a: Pos2, b: Pos2| {
        h.hover_at(a); h.run_steps(1); h.drag_at(a); h.run_steps(2);
        for k in 1..=4 { h.hover_at(a + (b - a) * k as f32 / 4.0); h.run_steps(1); }
        h.drop_at(b);
        settle(h);
        pause(h);
    };
    let (left, right, none) = (egui::PointerButton::Primary, egui::PointerButton::Secondary, egui::Modifiers::NONE);
    shot(&mut h, "outline");
    // A point goes where it is dragged.
    let (a, b) = (at(&h, p[6]), at(&h, [14.0, 64.0]));
    pull(&mut h, a, b);
    let v = tool(&h).loops[0][6];
    assert!((v[0] - 14.0).abs() < 0.3 && (v[1] - 64.0).abs() < 0.3, "{v:?}");
    assert_eq!(h.state().library.iter().next(), Some(&tool(&h)), "the library follows");
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
    settle(&mut h);
    assert_eq!(tool(&h).loops[0], p.to_vec());
    assert_eq!(h.state().library.iter().next(), Some(&tool(&h)));
    // A click on the line adds one; a drag from it pulls it out.
    let a = at(&h, [-10.0, 0.0]);
    press(&mut h, a, left, none);
    assert_eq!(tool(&h).loops[0].len(), 9);
    assert!((tool(&h).loops[0][8][0] + 10.0).abs() < 1e-6 && tool(&h).loops[0][8][1].abs() < 0.3);
    let (a, b) = (at(&h, [-10.0, 30.0]), at(&h, [-16.0, 30.0]));
    pull(&mut h, a, b);
    assert_eq!(tool(&h).loops[0].len(), 10);
    assert!(tool(&h).loops[0].iter().any(|v| (v[0] + 16.0).abs() < 0.3));
    // Right-click takes them out again, and so does the Delete key, without touching the area.
    let a = at(&h, [-16.0, 30.0]);
    press(&mut h, a, right, none);
    assert_eq!(tool(&h).loops[0].len(), 9);
    let a = at(&h, [-10.0, 0.0]);
    press(&mut h, a, left, none);
    h.key_press(Key::Delete);
    settle(&mut h);
    assert_eq!((tool(&h).loops[0].clone(), h.state().d.areas.len()), (p.to_vec(), 1));
    // Two points chosen, and everything between them goes: the dent is a straight side.
    let (a, b) = (at(&h, p[2]), at(&h, p[5]));
    press(&mut h, a, left, none);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    press(&mut h, b, left, egui::Modifiers::SHIFT);
    h.event(egui::Event::ModifiersChanged(none));
    h.run_steps(2);
    assert_eq!(h.state().editor.as_ref().unwrap().picked.len(), 2);
    shot(&mut h, "outline-chosen");
    click(&mut h, Role::Button, "Straighten");
    let l = tool(&h).loops[0].clone();
    assert_eq!(l.len(), 6);
    for q in [p[0], p[1], p[2], p[5], p[6], p[7]] { assert!(l.contains(&q), "{l:?}"); }
    // A box round one end chooses its two corners.
    let (a, b) = (at(&h, [-24.0, 66.0]), at(&h, [24.0, 55.0]));
    pull(&mut h, a, b);
    assert_eq!(h.state().editor.as_ref().unwrap().picked.len(), 2);
    // Finger holes: moved by the middle, sized and turned by the end.
    let (a, b) = (at(&h, [0.0, 40.0]), at(&h, [0.0, 0.0]));
    pull(&mut h, a, b);
    let f = tool(&h).fingers[0].clone();
    assert!(f.at[0].abs() < 0.3 && f.at[1].abs() < 0.3 && f.long == 38.0, "{f:?}");
    let (a, b) = (at(&h, f.end()), at(&h, [20.0, 20.0]));
    pull(&mut h, a, b);
    let f = tool(&h).fingers[0].clone();
    assert!((f.long - 56.5).abs() < 1.0 && f.turn == 45.0, "{f:?}");
    let (a, b) = (at(&h, f.side()), at(&h, [-10.0, 10.0]));
    pull(&mut h, a, b);
    assert!((tool(&h).fingers[0].wide - 28.0).abs() < 1.0, "{:?}", tool(&h).fingers[0]);
    click(&mut h, Role::Button, "Add hole");
    assert_eq!(tool(&h).fingers.len(), 2);
    shot(&mut h, "outline-holes");
    click(&mut h, Role::Button, "Done");
    assert!(h.state().editor.is_none());
    shot(&mut h, "outline-done");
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
                What::Traced(_) => {}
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

/// One square grows round a tool; a bigger area is arranged by hand.
#[test]
fn arranging_tools() {
    use drawer_studio::{library::Shape, traced::Traced};
    let mut h = empty([1440.0, 1300.0]);
    let bar = |n: &str, w: f64, l: f64| Shape { name: n.into(), loops: vec![vec![[-w / 2.0, -l / 2.0], [w / 2.0, -l / 2.0], [w / 2.0, l / 2.0], [-w / 2.0, l / 2.0]]], thick: 10.0, fingers: vec![] };
    h.state_mut().library.add(bar("Long", 24.0, 150.0));
    let t = |h: &H, i: usize| -> Traced { let What::Traced(t) = &h.state().d.areas[i].what else { panic!() }; t.clone() };
    let e = |h: &H, i: usize| ends(&h.state().d.areas[i].cells);
    tap(&mut h, (1, 1), egui::PointerButton::Primary);
    kind(&mut h, "Traced tools");
    assert!(h.query_by_label_contains("This square will grow").is_some());
    click(&mut h, Role::Button, "Add");
    assert_eq!((t(&h, 0).fit, e(&h, 0)), (true, [1, 1, 1, 5]));
    assert_eq!(h.state().news(0).unwrap().0, None);
    shot(&mut h, "fit");
    // Turned by the number box, the area turns with it; one undo brings both back.
    pause(&mut h);
    enter(&mut h, "Rotation, degrees", "90");
    let across = e(&h, 0);
    assert!(across[2] == 4 && across[3] <= 2, "{across:?}");
    pause(&mut h);
    h.state_mut().undo();
    settle(&mut h);
    assert_eq!((t(&h, 0).tools[0].turn, e(&h, 0)), (0.0, [1, 1, 1, 5]));
    // Dragged on the plan it moves, but not out of the drawer.
    drag(&mut h, (1, 2), (4, 3));
    assert_eq!(e(&h, 0), [4, 2, 1, 5]);
    drag(&mut h, (4, 2), (4, 8));
    assert_eq!(e(&h, 0), [4, h.state().d.rows() - 5, 1, 5]);
    // Over another area it warns, on both.
    h.state_mut().sel = None;
    drag(&mut h, (8, 4), (9, 6));
    h.state_mut().sel = Some(0);
    settle(&mut h);
    drag(&mut h, (4, 6), (8, 6));
    assert!((0..2).all(|i| h.state().news(i).unwrap().0.as_ref().unwrap().contains("into another area")));
    shot(&mut h, "fit-clash");
    drag(&mut h, (8, 7), (0, 7));
    assert!((0..2).all(|i| h.state().news(i).unwrap().0.is_none()));

    // A bigger area keeps its size, and its tools go where they are dragged.
    h.state_mut().d.areas.truncate(1);
    h.state_mut().sel = None;
    settle(&mut h);
    drag(&mut h, (4, 0), (10, 6));
    kind(&mut h, "Traced tools");
    for _ in 0..2 { click(&mut h, Role::Button, "Add"); }
    assert_eq!((t(&h, 1).fit, e(&h, 1), t(&h, 1).tools.len()), (false, [4, 0, 7, 7], 2));
    pause(&mut h);
    click(&mut h, Role::Button, "Arrange tools");
    shot(&mut h, "arrange");
    let pull = |h: &mut H, a: Pos2, b: Pos2| {
        h.hover_at(a); h.run_steps(1); h.drag_at(a); h.run_steps(2);
        for k in 1..=4 { h.hover_at(a + (b - a) * k as f32 / 4.0); h.run_steps(1); }
        h.drop_at(b);
        settle(h);
        pause(h);
    };
    let v = |h: &H, p: [f64; 2]| h.state().arrange.as_ref().expect("it is open").screen(p);
    let place = |h: &H, i: usize| h.state().arrange.as_ref().unwrap().tray().puts[i].at;
    let (was, other) = (place(&h, 0), place(&h, 1));
    let (a, b) = (v(&h, was), v(&h, [60.0, 180.0]));
    pull(&mut h, a, b);
    let p = t(&h, 1).tools[0].at.unwrap();
    assert!((p[0] - 60.0).abs() < 1.0 && (p[1] - 180.0).abs() < 1.0, "{p:?}");
    assert_eq!(t(&h, 1).tools[1].at, Some(other), "the other one stays");
    assert_eq!(h.state().tool, Some(0));
    // The handle catches at 45, and stops at 60.
    let turn = |h: &mut H, deg: f64| {
        let a = h.state().arrange.as_ref().unwrap().handle(0, &t(h, 1));
        let c = place(h, 0);
        let r = deg.to_radians();
        let b = v(h, [c[0] - r.sin() * 90.0, c[1] + r.cos() * 90.0]);
        pull(h, a, b);
    };
    turn(&mut h, 47.0);
    assert_eq!(t(&h, 1).tools[0].turn, 45.0);
    turn(&mut h, 60.0);
    assert_eq!(t(&h, 1).tools[0].turn, 60.0);
    click(&mut h, Role::Button, "Turn right 45°");
    pause(&mut h);
    assert_eq!(t(&h, 1).tools[0].turn, 15.0);
    assert_eq!(t(&h, 1).tools[1].at, Some(other));
    // On top of the other it stays there, with a warning.
    let (a, b) = (v(&h, place(&h, 0)), v(&h, [other[0] + 5.0, other[1]]));
    pull(&mut h, a, b);
    assert!(h.state().news(1).unwrap().0.as_ref().unwrap().contains("overlap"));
    shot(&mut h, "arrange-clash");
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
    settle(&mut h);
    assert_eq!(h.state().news(1).unwrap().0, None);
    // Arrow keys nudge, Delete takes out the tool and not the area.
    let was = t(&h, 1).tools[0].at.unwrap();
    h.key_press(Key::ArrowRight);
    settle(&mut h);
    assert_eq!(t(&h, 1).tools[0].at, Some([was[0] + 1.0, was[1]]));
    shot(&mut h, "arrange-turned");
    h.key_press(Key::Delete);
    settle(&mut h);
    assert_eq!((h.state().d.areas.len(), t(&h, 1).tools.len()), (2, 1));
    click(&mut h, Role::Button, "Done");
    assert!(h.state().arrange.is_none());
    // Growing the area to the left leaves the tool where it is in the drawer.
    let was = t(&h, 1).tools[0].at.unwrap();
    drag(&mut h, (4, 0), (2, 6));
    let now = t(&h, 1).tools[0].at.unwrap();
    assert!((now[0] - was[0] - 2.0 * h.state().d.cell()[0]).abs() < 1e-6 && now[1] == was[1]);
    shot(&mut h, "arrange-done");
    no_error(&h);
}
