//! Every piece is sound, fits the bed and its neighbours, and every tool fits its holder.
use case_studio::solid::*;
use drawer_studio::{library::{self, Finger, Shape}, traced::{self, Placed, Traced}};
use drawer_studio::{bin::Bin, bits::Bits, drawer::*, long_tools::Long, shape::Prim, sizes, sockets::Sockets, wrenches::Wrenches};

/// Repeatable random numbers (xorshift).
struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64 / (1u64 << 53) as f64 }
    fn n(&mut self, n: usize) -> usize { (self.f() * n as f64) as usize }
}
fn volume(m: &M) -> f64 { m.volume() }
/// Every magnet has room, and is sealed in: solid all round it, under it and over it.
fn magnets(tag: &str, d: &Drawer, make: &Make, own: &M) {
    let Some(m) = d.magnet() else { return assert!(make.magnets().is_empty()) };
    for (i, a) in make.magnets().iter().enumerate() {
        let disc = cylinder(d.mag_w / 2.0, d.mag_t, 48).translate(a[0], a[1], 0.6);
        assert!(volume(&disc.intersection(own)) < 0.01, "{tag}: a magnet does not fit in {make:?}");
        let round = cylinder(m.hole + 1.0, m.need() - 0.002, 48).translate(a[0], a[1], 0.001);
        let gone = volume(&round) - volume(&round.intersection(own)) - volume(&m.pocket(*a));
        assert!(gone.abs() < 0.05, "{tag}: a magnet shows: {gone} mm3 missing round it in {make:?}");
        for b in &make.magnets()[..i] { assert!((a[0] - b[0]).hypot(a[1] - b[1]) > 2.0 * m.hole + 1.0, "{tag}: magnets too close"); }
    }
    assert!(m.top >= 0.6 + d.mag_t + 0.149, "{tag}: the nozzle would hit the magnet");
}
/// Checks a finished drawer; `full` when every area should be filled.
fn check(tag: &str, d: &Drawer) -> (usize, usize) {
    let mut boxes: Vec<(usize, Piece, M)> = Vec::new();
    let mut tools = 0;
    for (i, a) in d.areas.iter().enumerate() {
        let m = d.make(a);
        let tall = m.warn.as_deref().is_some_and(|w| w.starts_with("Too tall"));
        for p in m.pieces {
            let own = p.make.solid();
            assert!(!own.is_empty() && volume(&own) > 1.0, "{tag}: empty piece in {:?}", a.what);
            // A sealed pocket is a shell of its own, inside out.
            let loose = own.decompose().iter().filter(|m| volume(m) > 0.0).count();
            assert!(loose == 1, "{tag}: {loose} loose parts in {:?}", a.what);
            magnets(tag, d, &p.make, &own);
            let b = own.bounding_box().unwrap();
            let s = [0, 1, 2].map(|k| b.max()[k] - b.min()[k]);
            assert!(d.fits_bed(s[0] - 0.01, s[1] - 0.01), "{tag}: {s:?} does not fit {:?}: {:?}", d.bed, a.what);
            assert!(b.min()[2].abs() < 1e-6, "{tag}: not on the bed");
            assert!(tall || p.top <= d.h + 0.01, "{tag}: too tall without a word");
            let m = p.place(&own);
            let b = m.bounding_box().unwrap();
            assert!(b.min()[0] > d.edge - 1e-3 && b.min()[1] > d.edge - 1e-3 && b.max()[0] < d.w - d.edge + 1e-3 && b.max()[1] < d.d - d.edge + 1e-3, "{tag}: out of the drawer");
            assert!(b.max()[2] <= p.top + 1e-3, "{tag}: top is {} but {}", p.top, b.max()[2]);
            boxes.push((i, p, m));
        }
    }
    let hit = |a: &M, b: &M| {
        let (p, q) = (a.bounding_box().unwrap(), b.bounding_box().unwrap());
        if (0..3).any(|k| p.max()[k] < q.min()[k] || q.max()[k] < p.min()[k]) { return 0.0; }
        volume(&a.intersection(b))
    };
    for i in 0..boxes.len() { for j in 0..i {
        let v = hit(&boxes[i].2, &boxes[j].2);
        assert!(v < 0.01, "{tag}: pieces overlap by {v}: {:?} and {:?}", d.areas[boxes[i].0].what, d.areas[boxes[j].0].what);
    } }
    for (i, (a, p, _)) in boxes.iter().enumerate() {
        let own: Vec<M> = p.tools();
        for (n, t) in own.iter().enumerate() {
            tools += 1;
            for o in &own[..n] {
                // The two arms of a hex key are one tool.
                let key = matches!(&d.areas[*a].what, What::Bits(b) if b.kind == 2);
                let v = volume(&t.intersection(o));
                assert!(v < 0.01 || key && n % 2 == 1, "{tag}: tools overlap by {v} in {:?}", d.areas[*a].what);
            }
            let t = p.place(t);
            for (j, (b, _, m)) in boxes.iter().enumerate() {
                let v = hit(&t, m);
                assert!(v < 0.01, "{tag}: a tool of piece {i} is {v} mm3 into piece {j}: {:?} / {:?}", d.areas[*a].what, d.areas[*b].what);
            }
        }
        // Lettering: on its block, clear of holes, posts and the other labels.
        if let Make::Block(b) = &p.make {
            let boxes: Vec<_> = b.labels.iter().map(|l| l.outline().bounds()).collect();
            for (k, r) in boxes.iter().enumerate() {
                assert!(r.min()[0] >= 0.5 && r.min()[1] >= 0.5 && r.max()[0] <= b.w - 0.5 && r.max()[1] <= b.d - 0.5, "{tag}: label off the edge");
                for q in &boxes[..k] { assert!(r.max()[0] <= q.min()[0] || q.max()[0] <= r.min()[0] || r.max()[1] <= q.min()[1] || q.max()[1] <= r.min()[1], "{tag}: labels overlap"); }
                let slab = M::cube(r.max()[0] - r.min()[0], r.max()[1] - r.min()[1], 0.4, false).translate(r.min()[0], r.min()[1], b.h - 0.2);
                for c in b.cuts.iter().chain(&b.adds) { assert!(volume(&slab.intersection(&c.solid())) < 1e-6, "{tag}: label over a hole or post in {:?}", d.areas[*a].what); }
            }
        }
    }
    (boxes.len(), tools)
}
fn rect(e: [i64; 4]) -> Vec<(i64, i64)> { (0..e[3]).flat_map(|r| (0..e[2]).map(move |c| (e[0] + c, e[1] + r))).collect() }

/// A combination wrench: an open end, a shank and a ring.
fn wrench(long: f64) -> X {
    let r = long * 0.09;
    let shank = square(-r * 0.4, r, r * 0.8, long - 2.0 * r);
    let open = circle(r * 1.15, 48).translate(0.0, r).difference(&square(-r * 0.5, -r, r, r * 2.0));
    shank.union(&open).union(&circle(r, 48).translate(0.0, long - r)).difference(&circle(r * 0.6, 24).translate(0.0, long - r))
}
/// A lumpy closed line, with or without a hole, turned any way round.
fn lump(r: &mut Rng) -> Shape {
    let (long, wide, n) = (25.0 + r.f() * 200.0, 0.1 + r.f() * 0.5, 12 + r.n(60));
    let p: Vec<V2> = (0..n).map(|i| { let t = 360.0 * i as f64 / n as f64; let k = long / 2.0 * (0.6 + 0.4 * r.f()); [k * cosd(t) * wide, k * sind(t)] }).collect();
    let mut x = if r.n(3) == 0 { wrench(long) } else { grow(&poly(&p), 1.5, 24) };
    if r.n(3) == 0 { x = x.difference(&circle(long * wide * 0.15, 32)); }
    let big = x.decompose().into_iter().max_by(|a, b| a.area().total_cmp(&b.area())).unwrap();
    let mut s = Shape::new(["", "Pliers", "Long thing with a name"][r.n(3)], &big.rotate(r.f() * 360.0)).unwrap();
    s.thick = 2.0 + r.f() * 25.0;
    s.fingers = (0..r.n(4)).map(|_| Finger { kind: r.n(3), at: [(r.f() - 0.5) * 30.0, (r.f() - 0.5) * long], long: 8.0 + r.f() * 40.0, wide: 8.0 + r.f() * 20.0, turn: r.f() * 180.0 - 90.0 }).collect();
    s
}
fn random(seed: u64) -> Drawer {
    let mut r = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15));
    let mut d = Drawer { w: 200.0 + r.f() * 700.0, d: 200.0 + r.f() * 400.0, h: 30.0 + r.f() * 120.0, square: 25.0 + r.f() * 40.0, gap: r.f(), edge: r.f() * 3.0,
        bin_h: 15.0 + r.f() * 60.0, wall: 0.8 + r.f() * 1.6, round: 2.0 + r.f() * 18.0, loose: r.f() * 0.6, ..Default::default() };
    d.magnets = r.n(3) > 0;
    (d.mag_w, d.mag_t, d.mag_n) = ([6.0, 8.0, 10.0, 12.7, 20.0][r.n(5)], [1.0, 1.7, 2.0, 3.0, 5.0][r.n(5)], [2, 4][r.n(2)]);
    d.bed = [[180.0, 180.0], [220.0, 220.0], [256.0, 256.0], [350.0, 300.0]][r.n(4)];
    let (c, w) = (d.cols(), d.rows());
    let mut free: Vec<(i64, i64)> = rect([0, 0, c, w]);
    while !free.is_empty() {
        let at = free[0];
        let (mut nc, mut nr) = (1 + r.n(8) as i64, 1 + r.n(8) as i64);
        while !rect([at.0, at.1, nc, 1]).iter().all(|q| free.contains(q)) { nc -= 1; }
        while !rect([at.0, at.1, nc, nr]).iter().all(|q| free.contains(q)) { nr -= 1; }
        let mut cells = rect([at.0, at.1, nc, nr]);
        let kind = r.n(8);
        // Some bins lose a corner, and become an L.
        if (kind == 0 || kind == 5 || kind == 6) && nc > 1 && nr > 1 { cells.retain(|q| !(q.0 == at.0 + nc - 1 && q.1 == at.1 + nr - 1)); }
        free.retain(|q| !cells.contains(q));
        let (inch, side) = (r.n(2) == 1, r.n(2) == 1);
        let some = |all: Vec<String>, r: &mut Rng| all.into_iter().filter(|_| r.n(3) > 0).collect::<Vec<_>>();
        let what = match kind {
            1 => { let k = r.n(3); What::Sockets(Sockets { drive: k, inch, deep: r.n(2) == 1, lying: side, sizes: some(drawer_studio::rack::names(sizes::sockets(k, inch)), &mut r), room: r.f() * 6.0 }) }
            2 => What::Wrenches(Wrenches { inch, flat: side, sizes: some(drawer_studio::rack::names(sizes::wrenches(inch)), &mut r) }),
            3 => What::Long(Long { count: 1 + r.n(9), flat: side, length: 90.0 + r.f() * 260.0, width: 12.0 + r.f() * 40.0, thick: 5.0 + r.f() * 12.0, pliers: r.n(2) == 1 }),
            4 => { let k = r.n(3); What::Bits(Bits { kind: k, inch, lying: side, count: 1 + r.n(80), sizes: some(Bits::all(k, inch), &mut r) }) }
            7 => What::Traced(Traced { tools: (0..1 + r.n(5)).map(|_| { let mut p = Placed::from(lump(&mut r)); if side { p.face(r.f() * 360.0); } p }).collect(), deep: 0.2 + r.f() * 0.8, posts: side, fit: false }),
            _ => What::Bin(Bin { across: 1 + r.n(4) as i64, deep: 1 + r.n(3) as i64, scoop: side, label: ["", "Screws", "M3, M4, M5", "Bolts & nuts, Washers"][r.n(4)].into() }),
        };
        d.areas.push(Area { cells, what });
    }
    d
}
/// The pieces cover the drawer but for the gaps.
fn filled(tag: &str, d: &Drawer) {
    let mut left = (d.w - 2.0 * d.edge) * (d.d - 2.0 * d.edge);
    let mut whole = 0;
    for a in &d.areas {
        let m = d.make(a);
        if m.pieces.is_empty() { panic!("{tag}: nothing made: {:?}", m.warn); }
        for p in &m.pieces { let s = p.make.solid().slice_at_z(0.3); left -= X::from_polygons_with_fill_rule(&s, FillRule::NonZero).area(); whole += 1; }
    }
    // Each piece may lose its share of the gaps round it, and its rounded corners.
    let cell = d.cell();
    let gaps = d.areas.iter().map(|a| a.cells.len() as f64 * (cell[0] + cell[1]) * d.gap).sum::<f64>() + 12.0 * whole as f64 * 2.5;
    assert!(left > -0.5 && left < gaps + 5.0, "{tag}: {left:.0} mm2 not covered, gaps are {gaps:.0}");
}
fn seeds(from: u64) {
    let (mut p, mut t) = (0, 0);
    for s in (from..240).step_by(10) {
        let d = random(s + 1);
        let (a, b) = check(&format!("drawer {s}"), &d);
        filled(&format!("drawer {s}"), &d);
        p += a; t += b;
    }
    println!("{p} pieces, {t} tools");
    assert!(p > 60 && t > 60);
}
#[test] fn random_drawers_a() { seeds(0) }
#[test] fn random_drawers_b() { seeds(1) }
#[test] fn random_drawers_c() { seeds(2) }
#[test] fn random_drawers_d() { seeds(3) }
#[test] fn random_drawers_e() { seeds(4) }
#[test] fn random_drawers_f() { seeds(5) }
#[test] fn random_drawers_g() { seeds(6) }
#[test] fn random_drawers_h() { seeds(7) }
#[test] fn random_drawers_i() { seeds(8) }
#[test] fn random_drawers_j() { seeds(9) }

/// A pocket is the tool and its looseness, its depth is right, and rings are filled unless asked.
#[test]
fn pockets_match_their_tools() {
    let s = Shape { fingers: vec![], thick: 8.0, ..Shape::new("12 mm", &wrench(170.0).rotate(33.0)).unwrap() };
    assert!((s.size()[1] - 170.0).abs() < 2.0 && s.size()[0] < 36.0, "not turned upright: {:?}", s.size());
    let at = |x: &X, p: V2| x.intersection(&circle(0.05, 8).translate(p[0], p[1])).area() > 0.0;
    let ring = s.loops.iter().find(|l| library::area(l) < 0.0).map(|l| [0, 1].map(|k| l.iter().map(|p| p[k]).sum::<f64>() / l.len() as f64)).unwrap();
    assert!(at(&traced::pocket(&s, false, 0.3), ring) && !at(&traced::pocket(&s, true, 0.3), ring));
    // As wide as the tool and 0.3 mm more on each side.
    let (a, b) = (s.filled().bounds(), traced::pocket(&s, false, 0.3).bounds());
    for k in 0..2 { assert!((a.min()[k] - b.min()[k] - 0.3).abs() < 0.01 && (b.max()[k] - a.max()[k] - 0.3).abs() < 0.01); }
    // Loose enough to turn a little, and no looser.
    let n = Shape { fingers: vec![s.finger()], ..s.clone() };
    assert!(traced::pocket(&n, false, 0.3).bounds().max()[0] > 0.0 && traced::pocket(&n, false, 0.3).area() > traced::pocket(&s, false, 0.3).area() + 200.0);
    for (magnets, bed) in [(false, 256.0), (true, 256.0), (true, 140.0)] {
        let t = Traced { tools: vec![s.clone().into(), n.clone().into()], ..Default::default() };
        let d = Drawer { magnets, bed: [bed, bed], areas: vec![Area { cells: rect([0, 0, 4, 6]), what: What::Traced(t) }], ..Default::default() };
        let m = d.make(&d.areas[0]);
        assert_eq!(m.warn, None);
        assert_eq!(m.pieces.len(), if bed > 200.0 { 1 } else { 4 }, "a long tool lies across a joint");
        check("pockets", &d);
        if bed > 200.0 {
            let Make::Block(b) = &m.pieces[0].make else { panic!() };
            // Half of 8 mm deep, on 2 mm, or on whatever hides a magnet.
            let floor = if magnets { d.magnet().unwrap().need() } else { 2.0 };
            assert!((b.h - 4.0 - floor).abs() < 1e-6 && (b.tools[0].bottom() - floor).abs() < 1e-6, "{} {}", b.h, floor);
            // Moved half a millimetre, the tool touches: the pocket holds it.
            let own = m.pieces[0].make.solid();
            let tool = b.tools[0].solid();
            assert!(volume(&tool.intersection(&own)) < 0.01);
            for v in [[0.5, 0.0], [-0.5, 0.0], [0.0, 0.5], [0.0, -0.5]] { assert!(volume(&tool.translate(v[0], v[1], 0.0).intersection(&own)) > 0.5, "slides {v:?}"); }
        }
    }
    // The thin test frame: the tool drops through, in one piece.
    let f = traced::frame(&s, 0.3).solid();
    assert_eq!(f.decompose().len(), 1);
    let through = extrude(&s.plan(), 10.0).translate(f.bounding_box().unwrap().max()[0] / 2.0, f.bounding_box().unwrap().max()[1] / 2.0, -2.0);
    assert!(volume(&through.intersection(&f)) < 0.01);
}
/// Outlines come in at their real size, the right way round, with white holes cut out.
#[test]
fn outlines_from_svg() {
    // As Tracefinity writes them.
    let one = br##"<svg xmlns="http://www.w3.org/2000/svg" width="42.0mm" height="122.0mm" viewBox="-21 -61 42 122">
<polygon points="-20,-60 20,-60 20,40 0,60 -20,60" fill="black" stroke="none"/><polygon points="-5,-5 5,-5 5,5 -5,5" fill="white" stroke="none"/></svg>"##;
    let s = library::from_svg(one, "Square").unwrap();
    assert_eq!((s.len(), s[0].name.as_str()), (1, "Square"));
    assert!((s[0].size()[0] - 40.0).abs() < 0.01 && (s[0].size()[1] - 120.0).abs() < 0.01, "{:?}", s[0].size());
    assert!(s[0].holes() && (s[0].plan().area() - (40.0 * 120.0 - 200.0 - 100.0)).abs() < 0.5);
    // The cut corner is at the bottom right of the picture.
    let corner = |x: f64, y: f64| !s[0].plan().intersection(&circle(1.0, 8).translate(x, y)).is_empty();
    assert!(!corner(18.0, -58.0) && corner(-18.0, -58.0) && corner(18.0, 58.0), "mirrored");
    // Two in one drawing, in inches, one of them only a line.
    let two = br##"<svg xmlns="http://www.w3.org/2000/svg" width="4in" height="4in" viewBox="0 0 4 4"><rect x="0" y="0" width="1" height="3"/><circle cx="3" cy="3" r=".5" fill="none" stroke="red" stroke-width=".01"/></svg>"##;
    let s = library::from_svg(two, "Set").unwrap();
    assert_eq!(s.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Set 1", "Set 2"]);
    assert!((s[0].size()[1] - 76.2).abs() < 0.01 && (s[1].size()[0] - 25.4).abs() < 0.1, "{:?} {:?}", s[0].size(), s[1].size());
    for bad in [&b"not a drawing"[..], br##"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm"/>"##, br##"<svg xmlns="http://www.w3.org/2000/svg" width="5000mm" height="10mm" viewBox="0 0 5000 10"><rect width="5000" height="10"/></svg>"##] { assert!(library::from_svg(bad, "x").is_err()); }
}
/// Damaged tools in a file are put right or dropped, and good ones are left alone.
#[test]
fn tools_are_tidied() {
    let good = Shape::new("ok", &wrench(150.0)).unwrap();
    let mut d = Drawer { areas: vec![Area { cells: rect([0, 0, 3, 5]), what: What::Traced(Traced { deep: 9.0, tools: [good.clone(), Shape::default(), Shape { loops: vec![vec![[f64::NAN, 0.0], [1.0, 1.0], [0.0, 1.0]]], ..good.clone() }, Shape { thick: -4.0, fingers: vec![Finger { kind: 9, long: f64::NAN, turn: 270.0, ..Default::default() }], ..good.clone() }].map(Into::into).to_vec(), posts: false, fit: false }) }], ..Default::default() };
    d.tidy();
    let What::Traced(t) = &d.areas[0].what else { panic!() };
    assert_eq!((t.tools.len(), &t.tools[0].shape, t.deep), (2, &good, 1.0));
    let f = &t.tools[1].fingers[0];
    assert_eq!((t.tools[1].thick, f.kind, f.long, f.turn), (1.0, 2, 20.0, 90.0));
}
/// Round, oval and pill holes are the size and way round they say, and go as deep as the pocket.
#[test]
fn finger_holes() {
    for (kind, want) in [(0, 400.0 * std::f64::consts::PI), (1, 200.0 * std::f64::consts::PI), (2, 100.0 * std::f64::consts::PI + 400.0)] {
        let f = Finger { kind, at: [50.0, 0.0], long: 40.0, wide: 20.0, turn: 90.0 };
        let b = f.plan().bounds();
        let size = [0, 1].map(|k| b.max()[k] - b.min()[k]);
        assert!((size[1] - 40.0).abs() < 0.1 && (size[0] - if kind == 0 { 40.0 } else { 20.0 }).abs() < 0.1, "{kind}: {size:?}");
        assert!((f.plan().area() / want - 1.0).abs() < 0.01, "{kind}: {}", f.plan().area());
        assert!(f.holds([50.0, 15.0]) && !f.holds([50.0, 21.0]) && f.holds([65.0, 0.0]) == (kind == 0));
        // One away from the tool is a hole of its own.
        let mut s = Shape::new("", &wrench(120.0)).unwrap();
        (s.fingers, s.thick) = (vec![f], 10.0);
        let d = Drawer { areas: vec![Area { cells: rect([0, 0, 4, 5]), what: What::Traced(Traced { tools: vec![s.into()], ..Default::default() }) }], ..Default::default() };
        check("finger", &d);
        let m = d.make(&d.areas[0]).pieces[0].make.solid();
        assert!((m.bounding_box().unwrap().max()[2] - 7.0).abs() < 1e-6);
        let open = |z: f64| m.slice_at_z(z);
        assert!(open(2.1).len() > open(1.9).len(), "{kind}: not as deep as the pocket");
    }
}
/// Every listed tool, each way it can be kept, with nothing left out.
#[test]
fn every_tool_fits() {
    let base = Drawer { w: 1400.0, d: 900.0, h: 400.0, bed: [1000.0, 1000.0], ..Default::default() };
    let mut whats: Vec<What> = Vec::new();
    for inch in [false, true] { for side in [false, true] {
        for drive in 0..3 { for deep in [false, true] {
            whats.push(What::Sockets(Sockets { drive, inch, deep, lying: side, sizes: drawer_studio::rack::names(sizes::sockets(drive, inch)), room: 3.0 }));
        } }
        whats.push(What::Wrenches(Wrenches { inch, flat: side, sizes: drawer_studio::rack::names(sizes::wrenches(inch)) }));
        for kind in 0..3 { whats.push(What::Bits(Bits { kind, inch, lying: side, count: 60, sizes: Bits::all(kind, inch) })); }
        whats.push(What::Long(Long { flat: side, ..Long::start(true) }));
        whats.push(What::Long(Long::start(false)));
    } }
    for (loose, magnets) in [(0.0, false), (0.3, true), (1.0, true)] {
        for w in &whats {
            let d = Drawer { loose, magnets, mag_w: 10.0, mag_t: 3.0, areas: vec![Area { cells: rect([0, 0, 20, 20]), what: w.clone() }], ..base.clone() };
            assert_eq!(d.make(&d.areas[0]).warn, None, "{w:?}");
            check(&format!("{w:?} loose {loose}"), &d);
        }
    }
}
#[test]
fn example_is_right() {
    let mut d = Drawer::example();
    let was = d.clone();
    d.tidy();
    assert_eq!(d, was, "the example is not tidy");
    assert_eq!(d.areas.iter().map(|a| a.cells.len()).sum::<usize>() as i64, d.cols() * d.rows(), "the example leaves a hole");
    for a in &d.areas { let m = d.make(a); assert_eq!(m.warn, None, "{:?}", a.what); println!("{} {}", a.what.name(), m.pieces.len()); }
    check("example", &d);
    filled("example", &d);
}
/// The two halves of a dovetail drop together with a little room, and hold.
#[test]
fn dovetails_hold() {
    let d = Drawer { bed: [180.0, 180.0], areas: vec![Area { cells: rect([0, 0, 4, 9]), what: What::Long(Long { length: 330.0, ..Default::default() }) }], ..Default::default() };
    let m = d.make(&d.areas[0]);
    assert!(m.pieces.len() > 1 && m.warn.is_none(), "{:?}", m.warn);
    let s: Vec<M> = m.pieces.iter().map(|p| p.make.solid()).collect();
    assert!(volume(&s[0].intersection(&s[1])) < 0.01);
    assert!(volume(&s[0].intersection(&s[1].translate(0.0, 1.5, 0.0))) > 1.0, "pulls straight apart");
    assert!(volume(&s[0].intersection(&s[1].translate(0.05, 0.05, 0.0))) < 0.01, "no room to slide in");
    let _ = Prim::Box([0.0; 3], [1.0; 3]).top();
}
/// The checks above can fail: holes smaller than the tool, and areas that overlap.
#[test]
#[should_panic(expected = "a tool of piece")]
fn tight_holes_are_caught() {
    let a = Area { cells: rect([0, 0, 8, 6]), what: What::Bits(Bits::default()) };
    check("tight", &Drawer { loose: -0.4, areas: vec![a], ..Default::default() });
}
#[test]
#[should_panic(expected = "pieces overlap")]
fn overlaps_are_caught() {
    let a = |x| Area { cells: rect([x, 0, 3, 2]), what: What::Bin(Bin::default()) };
    check("overlap", &Drawer { areas: vec![a(0), a(2)], ..Default::default() });
}
/// The test prints: small, each in one piece, and right for the tools they stand for.
#[test]
fn test_prints_are_sound() {
    let d = Drawer::default();
    let all = drawer_studio::export::tests(&d);
    assert_eq!(all.len(), 6);
    for (name, m) in &all {
        let m = drawer_studio::export::printed(m).unwrap();
        let b = m.bounding_box().unwrap().max();
        assert!(m.decompose().len() == 1 && b[0] < 80.0 && b[1] < 60.0 && b[2] < 40.0, "{name}: {b:?}");
        println!("{name}: {:.1} x {:.1} x {:.1} mm, {:.1} cm3", b[0], b[1], b[2], volume(&m) / 1000.0);
    }
    let whole = |i: usize| all[i].1.solid();
    // Kept in target/ for printing.
    let (name, data) = drawer_studio::export::test_prints(&d).unwrap();
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(name), data).unwrap();
    assert!(volume(&whole(3).intersection(&whole(4))) < 0.01);
    assert!(volume(&whole(3).intersection(&whole(4).translate(0.0, 1.5, 0.0))) > 1.0);
    for (k, x) in [15.0, 37.0, 59.0].iter().enumerate() {
        let s = Prim::Socket([*x, 18.0, 4.0], 10.0, 30.0, [sizes::SQUARE[k] + 0.05, sizes::POST[k] + 0.5]).solid();
        assert!(volume(&s.intersection(&whole(0))) < 0.01, "post {k}");
    }
}
/// Magnets change nothing until they are switched on, and then every piece of the example gets four.
#[test]
fn magnets_in_every_piece() {
    let off = Drawer::example();
    let on = Drawer { magnets: true, ..off.clone() };
    for (a, i) in on.areas.iter().zip(0..) {
        assert!(off.make(&off.areas[i]).pieces.iter().all(|p| p.make.magnets().is_empty()));
        let m = on.make(a);
        assert_eq!(m.warn, None);
        for p in &m.pieces { assert_eq!(p.make.magnets().len(), 4, "{:?}", a.what); }
    }
    check("magnets", &on);
    let two = Drawer { mag_n: 2, ..on.clone() };
    assert!(two.areas.iter().all(|a| two.make(a).pieces.iter().all(|p| p.make.magnets().len() == 2)));
    // The plan's own numbers: a 2 mm magnet on a 0.6 mm skin is sealed at 2.8, a 3 mm one at 3.8.
    let top = |t: f64| Drawer { mag_t: t, ..on.clone() }.magnet().unwrap().top;
    assert!((top(2.0) - 2.8).abs() < 1e-9 && (top(3.0) - 3.8).abs() < 1e-9);
    // Too big a magnet for a small piece is said, not forced in.
    let tiny = Drawer { magnets: true, mag_w: 20.0, square: 20.0, areas: vec![Area { cells: rect([0, 0, 1, 1]), what: What::Bin(Bin::default()) }], ..Default::default() };
    assert!(tiny.make(&tiny.areas[0]).warn.unwrap().contains("too small for this magnet"));
    let t = drawer_studio::export::tests(&on);
    assert_eq!(t.len(), 7);
    for (n, m) in &t { let s = m.solid(); magnets(n, &on, m, &s); assert!(!s.is_empty()); }
}
/// The floor of a bin is flat, raised all over by magnets, and curves up into every wall and divider.
#[test]
fn bin_floors() {
    for (magnets, cells, across) in [(false, rect([0, 0, 4, 3]), 1), (true, rect([0, 0, 4, 3]), 1), (true, rect([0, 0, 4, 3]), 2), (true, vec![(0, 0), (1, 0), (2, 0), (0, 1), (0, 2)], 1)] {
        let d = Drawer { magnets, mag_w: 8.0, mag_t: 3.0, areas: vec![Area { cells: cells.clone(), what: What::Bin(Bin { across, scoop: false, ..Default::default() }) }], ..Default::default() };
        let m = d.make(&d.areas[0]).pieces[0].make.solid();
        let floor = if magnets { 4.6 } else { 1.2 };
        let open = |z: f64| {
            let all = X::from_polygons_with_fill_rule(&m.slice_at_z(z), FillRule::NonZero);
            let b = m.bounding_box().unwrap().max();
            if cells.len() == 12 { square(0.0, 0.0, b[0], b[1]).area() - all.area() } else { X::from_polygons_with_fill_rule(&m.slice_at_z(0.3), FillRule::NonZero).area() - all.area() }
        };
        assert!(open(floor - 0.05) < 12.0, "a hole in the floor at {}: {}", floor - 0.05, open(floor - 0.05));
        // It opens out as it rises, up to the full radius of 8 mm, and then stays as it is.
        let o = [0.1, 1.0, 3.0, 6.0, 8.1, 20.0].map(|z| open(floor + z));
        assert!(o[0] > 2000.0 && o.windows(2).take(4).all(|w| w[1] > w[0] + 5.0) && (o[5] - o[4]).abs() < 0.1, "{magnets} {across}: {o:?}");
        // The walls keep their thickness half way up a side.
        let wall = M::cube(d.wall - 0.02, 1.0, 10.0, false).translate(0.01, 20.0, 20.0);
        assert!((volume(&wall.intersection(&m)) - volume(&wall)).abs() < 1e-6);
        assert!(volume(&M::cube(1.0, 1.0, 10.0, false).translate(d.wall + 0.01, 20.0, 20.0).intersection(&m)) < 1e-6);
    }
}

fn bar(name: &str, w: f64, l: f64) -> Shape { Shape { fingers: vec![], ..Shape::new(name, &square(0.0, 0.0, w, l)).unwrap() } }
fn put(s: &Shape, at: V2, turn: f64) -> Placed { Placed { shape: s.clone(), at: Some(at), turn } }
/// Tools placed by hand go exactly there, at any angle, however the area is cut up for the bed.
#[test]
fn placed_by_hand() {
    let (a, b) = (bar("One", 20.0, 150.0), bar("Two", 14.0, 100.0));
    let t = Traced { tools: vec![put(&a, [100.0, 150.0], 90.0), put(&b, [60.0, 60.0], 37.0), put(&b, [170.0, 65.0], -45.0)], ..Default::default() };
    for (bed, magnets) in [([400.0, 400.0], false), ([400.0, 400.0], true), ([150.0, 150.0], true), ([250.0, 120.0], false), ([120.0, 250.0], true)] {
        let d = Drawer { bed, magnets, areas: vec![Area { cells: rect([2, 1, 6, 5]), what: What::Traced(t.clone()) }], ..Default::default() };
        let m = d.make(&d.areas[0]);
        assert_eq!(m.warn, None);
        assert!((m.pieces.len() == 1) == (bed == [400.0, 400.0]));
        let (_, n) = check(&format!("by hand {bed:?}"), &d);
        assert_eq!(n, 3, "each tool is shown once");
        let o = d.room(ends(&d.areas[0].cells)).at;
        let all = union(&m.pieces.iter().map(|p| p.place(&p.make.solid())).collect::<Vec<_>>());
        let top = all.bounding_box().unwrap().max()[2];
        for p in &t.tools {
            let at = p.at.unwrap();
            let own = extrude(&p.plan().rotate(p.turn), 1.0).translate(o[0] + at[0], o[1] + at[1], top - 2.0);
            assert!(volume(&own.intersection(&all)) < 0.01, "{bed:?}: no pocket at {at:?}");
            assert!(volume(&own.translate(1.0, 0.0, 0.0).intersection(&all)) > 1.0);
        }
        let labels: usize = m.pieces.iter().map(|p| if let Make::Block(b) = &p.make { b.labels.len() } else { 0 }).sum();
        assert!(labels >= 3, "{labels} labels");
    }
}
/// Overlaps and edges are pointed out, but never moved; finger holes may overlap.
#[test]
fn clashes_are_named() {
    let mut a = bar("Left", 20.0, 100.0);
    let b = bar("", 20.0, 100.0);
    let warn = |tools: Vec<Placed>| { let d = Drawer { areas: vec![Area { cells: rect([0, 0, 4, 4]), what: What::Traced(Traced { tools, ..Default::default() }) }], ..Default::default() }; let m = d.make(&d.areas[0]); assert!(m.pieces.iter().all(|p| p.make.solid().volume() > 1.0)); m.warn };
    assert_eq!(warn(vec![put(&a, [40.0, 80.0], 0.0), put(&b, [80.0, 80.0], 0.0)]), None);
    assert_eq!(warn(vec![put(&a, [40.0, 80.0], 0.0), put(&b, [55.0, 80.0], 0.0)]).unwrap(), "“Left” and Tool 2 overlap.");
    assert_eq!(warn(vec![put(&a, [5.0, 80.0], 0.0), put(&b, [80.0, 80.0], 0.0)]).unwrap(), "“Left” runs into the area's edge.");
    a.fingers = vec![Finger { kind: 2, at: [0.0; 2], long: 70.0, wide: 20.0, turn: 0.0 }];
    assert_eq!(warn(vec![put(&a, [40.0, 80.0], 0.0), put(&b, [80.0, 80.0], 0.0)]), None, "a finger hole may run into another pocket");
    // Fixing them in place changes nothing, and a new one goes in a gap.
    let mut t = Traced { tools: vec![a.into(), b.clone().into()], ..Default::default() };
    let (d, e) = (Drawer::default(), [0, 0, 5, 4]);
    let was: Vec<V2> = traced::arrange(&d, e, &t).puts.iter().map(|p| p.at).collect();
    t.freeze(&d, e);
    assert_eq!(t.tools.iter().map(|p| p.at.unwrap()).collect::<Vec<_>>(), was);
    t.tools.push(bar("New", 10.0, 80.0).into());
    let tray = traced::arrange(&d, e, &t);
    assert!(!tray.puts[2].left && tray.clash.is_empty() && tray.out.is_empty());
    t.tools.push(bar("Huge", 90.0, 150.0).into());
    assert!(traced::arrange(&d, e, &t).wrong(&t)[0].starts_with("No room for “Huge”"));
}
/// An area that fits its tools takes just the squares it needs, and says when it is in the way.
#[test]
fn areas_that_fit() {
    let area = |at: (i64, i64), tools: Vec<Placed>| Area { cells: vec![at], what: What::Traced(Traced { tools, fit: true, ..Default::default() }) };
    let size = |d: &Drawer, i: usize| { let e = ends(&d.areas[i].cells); assert!(is_rect(&d.areas[i].cells)); [e[2], e[3]] };
    let long = bar("", 30.0, 150.0);
    for (turn, want) in [(0.0, [1, 4]), (90.0, [4, 1]), (45.0, [4, 4]), (180.0, [1, 4])] {
        let mut d = Drawer { areas: vec![area((2, 1), vec![Placed { turn, ..long.clone().into() }])], ..Default::default() };
        d.refit();
        assert_eq!((size(&d, 0), d.areas[0].cells[0], d.make(&d.areas[0]).warn.as_deref()), (want, (2, 1), None), "{turn}");
        let was = d.clone();
        d.refit();
        assert_eq!(d, was, "it settles");
        check("fits", &d);
        // One square less each way would be too small.
        if turn == 0.0 { let r = d.room([0, 0, 1, 3]); assert!(r.d < 150.0); }
        assert_eq!(serde_json::from_str::<Drawer>(&serde_json::to_string(&d).unwrap()).unwrap(), was);
    }
    // Two side by side.
    let mut d = Drawer { areas: vec![area((0, 0), vec![long.clone().into(), long.clone().into()])], ..Default::default() };
    d.refit();
    assert_eq!((size(&d, 0), d.make(&d.areas[0]).warn), ([2, 4], None));
    // Past the edge, and into something else: whole, with a word about it.
    let mut d = Drawer { areas: vec![area((0, 7), vec![long.clone().into()]), Area { cells: rect([5, 2, 2, 2]), what: What::new(0) }, area((5, 0), vec![long.into()])], ..Default::default() };
    d.refit();
    let warn = |i: usize| d.make(&d.areas[i]).warn.unwrap();
    assert!(warn(0).contains("past the drawer's edge") && warn(1).contains("into another area") && warn(2).contains("into another area"), "{} {} {}", warn(0), warn(1), warn(2));
    assert_eq!(size(&d, 0), [1, 4]);
    let was = d.clone();
    d.tidy();
    assert_eq!(d, was, "opening it again leaves it alone");
    // Layouts from before tools could be placed still open.
    let old = r#"{"tools":[{"name":"A","loops":[[[0,0],[9,0],[9,50],[0,50]]],"thick":8,"fingers":[]}],"deep":0.5,"posts":false}"#;
    let t: Traced = serde_json::from_str(old).unwrap();
    assert_eq!((t.fit, t.tools[0].at, t.tools[0].turn, t.tools[0].name.as_str()), (false, None, 0.0, "A"));
}
