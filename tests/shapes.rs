//! Every piece is sound, fits the bed and its neighbours, and every tool fits its holder.
use case_studio::solid::*;
use drawer_studio::{bin::Bin, bits::Bits, drawer::*, long_tools::Long, shape::Prim, sizes, sockets::Sockets, wrenches::Wrenches};

/// Repeatable random numbers (xorshift).
struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64 / (1u64 << 53) as f64 }
    fn n(&mut self, n: usize) -> usize { (self.f() * n as f64) as usize }
}
fn volume(m: &M) -> f64 { m.volume() }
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
            assert!(own.decompose().len() == 1, "{tag}: {} loose parts in {:?}", own.decompose().len(), a.what);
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

fn random(seed: u64) -> Drawer {
    let mut r = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15));
    let mut d = Drawer { w: 200.0 + r.f() * 700.0, d: 200.0 + r.f() * 400.0, h: 30.0 + r.f() * 120.0, square: 25.0 + r.f() * 40.0, gap: r.f(), edge: r.f() * 3.0,
        bin_h: 15.0 + r.f() * 60.0, wall: 0.8 + r.f() * 1.6, loose: r.f() * 0.6, ..Default::default() };
    d.bed = [[180.0, 180.0], [220.0, 220.0], [256.0, 256.0], [350.0, 300.0]][r.n(4)];
    let (c, w) = (d.cols(), d.rows());
    let mut free: Vec<(i64, i64)> = rect([0, 0, c, w]);
    while !free.is_empty() {
        let at = free[0];
        let (mut nc, mut nr) = (1 + r.n(8) as i64, 1 + r.n(8) as i64);
        while !rect([at.0, at.1, nc, 1]).iter().all(|q| free.contains(q)) { nc -= 1; }
        while !rect([at.0, at.1, nc, nr]).iter().all(|q| free.contains(q)) { nr -= 1; }
        let mut cells = rect([at.0, at.1, nc, nr]);
        let kind = r.n(7);
        // Some bins lose a corner, and become an L.
        if kind > 4 && nc > 1 && nr > 1 { cells.retain(|q| !(q.0 == at.0 + nc - 1 && q.1 == at.1 + nr - 1)); }
        free.retain(|q| !cells.contains(q));
        let (inch, side) = (r.n(2) == 1, r.n(2) == 1);
        let some = |all: Vec<String>, r: &mut Rng| all.into_iter().filter(|_| r.n(3) > 0).collect::<Vec<_>>();
        let what = match kind {
            1 => { let k = r.n(3); What::Sockets(Sockets { drive: k, inch, deep: r.n(2) == 1, lying: side, sizes: some(drawer_studio::rack::names(sizes::sockets(k, inch)), &mut r), room: r.f() * 6.0 }) }
            2 => What::Wrenches(Wrenches { inch, flat: side, sizes: some(drawer_studio::rack::names(sizes::wrenches(inch)), &mut r) }),
            3 => What::Long(Long { count: 1 + r.n(9), flat: side, length: 90.0 + r.f() * 260.0, width: 12.0 + r.f() * 40.0, thick: 5.0 + r.f() * 12.0, pliers: r.n(2) == 1 }),
            4 => { let k = r.n(3); What::Bits(Bits { kind: k, inch, lying: side, count: 1 + r.n(80), sizes: some(Bits::all(k, inch), &mut r) }) }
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
    for s in (from..240).step_by(6) {
        let d = random(s + 1);
        let (a, b) = check(&format!("drawer {s}"), &d);
        filled(&format!("drawer {s}"), &d);
        p += a; t += b;
    }
    println!("{p} pieces, {t} tools");
    assert!(p > 100 && t > 100);
}
#[test] fn random_drawers_a() { seeds(0) }
#[test] fn random_drawers_b() { seeds(1) }
#[test] fn random_drawers_c() { seeds(2) }
#[test] fn random_drawers_d() { seeds(3) }
#[test] fn random_drawers_e() { seeds(4) }
#[test] fn random_drawers_f() { seeds(5) }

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
    for loose in [0.0, 0.3, 1.0] {
        for w in &whats {
            let d = Drawer { loose, areas: vec![Area { cells: rect([0, 0, 20, 20]), what: w.clone() }], ..base.clone() };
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
