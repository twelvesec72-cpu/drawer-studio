//! From photo to outline, on photos whose every size is known.
mod made;
use drawer_studio::{library::{join, Shape}, photo::{find_paper, flat, read, SHEETS}, sharper, trace};
use case_studio::solid::{poly, square, FillRule, X};
use made::*;

fn worst(found: &[Vec<P>], real: &[P]) -> f64 {
    let off = |p: P, l: &[P]| (0..l.len()).map(|i| {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let k = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
        (p[0] - a[0] - d[0] * k).hypot(p[1] - a[1] - d[1] * k)
    }).fold(f64::MAX, f64::min);
    found[0].iter().map(|p| off(*p, real)).chain(real.iter().map(|p| off(*p, &found[0]))).fold(0.0, f64::max)
}
/// Every sheet, held at a slant: the paper is found, and the outlines are true to size.
#[test]
fn outlines_are_true_to_size() {
    let dark = [38.0, 40.0, 44.0];
    std::thread::scope(|s| { for (n, sheet) in SHEETS.iter().enumerate() { s.spawn(move || {
        let sheet = sheet.1;
        let small = sheet[0] < 150.0;
        let k = if small { sheet[1] / 190.0 } else { 1.0 };
        let sized: Vec<P> = spanner().iter().map(|p| p.map(|v| v * k)).collect();
        let bar: Vec<P> = [[-9.0, -40.0], [9.0, -40.0], [9.0, 40.0], [-9.0, 40.0]].iter().map(|p: &P| p.map(|v| v * k)).collect();
        let real = [turned(&sized, 12.0, [sheet[0] * 0.32, sheet[1] * 0.5]), turned(&bar, -20.0, [sheet[0] * 0.75, sheet[1] * 0.4])];
        let things = [Thing { at: real[0].clone(), colour: dark }, Thing { at: real[1].clone(), colour: [178.0, 40.0, 34.0] }];
        // As wide as the sheet is, 1600 high, and leaning.
        let (h, w) = (1500.0, 1500.0 * sheet[0] / sheet[1]);
        let c = [[190.0, 160.0], [150.0 + w, 130.0], [210.0 + w, 60.0 + h], [140.0, 100.0 + h]];
        let img = photo([(w + 360.0) as u32, (h + 260.0) as u32], sheet, c, &things);
        let at = find_paper(&img).unwrap_or_else(|| panic!("no paper on {}", SHEETS[n].0));
        for i in 0..4 { assert!((at[i][0] - c[i][0]).hypot(at[i][1] - c[i][1]) < 3.0, "{}: corner {i} at {:?}, not {:?}", SHEETS[n].0, at[i], c[i]); }
        let found = trace::trace(&flat(&img, at, sheet).unwrap(), trace::small().unwrap()).unwrap();
        assert_eq!(found.len(), 2, "{}", SHEETS[n].0);
        for r in &real {
            let e = found.iter().map(|f| worst(&f.loops, r)).fold(f64::MAX, f64::min);
            assert!(e < 0.9, "{}: {e:.2} mm off", SHEETS[n].0);
        }
    }); } });
}
/// Corners put down by hand, in any order; and ones that are no sheet at all.
#[test]
fn corners_by_hand() {
    let img = image::RgbImage::from_pixel(900, 1100, image::Rgb([90, 90, 90]));
    assert!(find_paper(&img).is_none(), "paper where there is none");
    let c = [[100.0, 100.0], [800.0, 110.0], [790.0, 1000.0], [110.0, 990.0]];
    let sheet = SHEETS[0].1;
    let a = flat(&img, c, sheet).unwrap();
    assert_eq!(a.paper, sheet);
    let b = flat(&img, [c[2], c[0], c[3], c[1]], sheet).unwrap();
    assert!(a.img == b.img);
    // Lying on its side, the sheet is wider than it is high.
    assert_eq!(flat(&img, [[50.0, 300.0], [850.0, 300.0], [850.0, 900.0], [50.0, 900.0]], sheet).unwrap().paper, [sheet[1], sheet[0]]);
    for bad in [[c[0]; 4], [c[0], c[1], c[2], [400.0, 300.0]], [[100.0, 100.0], [400.0, 400.0], [700.0, 700.0], [800.0, 800.0]], [c[0], c[1], [790.0, 130.0], [110.0, 130.0]]] {
        assert!(flat(&img, bad, sheet).is_none(), "{bad:?}");
    }
    // A bare sheet has no tools on it.
    let bare = photo([900, 1100], sheet, c, &[]);
    assert!(trace::trace(&flat(&bare, c, sheet).unwrap(), trace::small().unwrap()).unwrap().is_empty());
}
#[test]
fn what_is_not_a_photo() {
    let mut heic = vec![0, 0, 0, 24];
    heic.extend(b"ftypheic0000mif1heic");
    assert!(read(&heic).unwrap_err().contains("HEIC"));
    for bad in [&b""[..], b"hello", b"\xff\xd8\xff\xe0 cut short"] { assert!(read(bad).is_err()); }
    assert!(!sharper::right(b"anything else"));
    let none = std::env::temp_dir().join("ds-no-such-file");
    assert!(!sharper::have(&none) && trace::big(&none).is_err());
}
/// A tool that was traced in pieces, and where it lay.
#[test]
fn pieces_and_places() {
    let two = [square(0.0, 0.0, 12.0, 60.0), square(1.0, 66.0, 10.0, 50.0)];
    let one = join(&two).unwrap();
    assert_eq!(one.decompose().len(), 1);
    assert!(one.area() > 60.0 * 12.0 + 500.0 && one.area() < 60.0 * 12.0 + 500.0 + 90.0, "{}", one.area());
    assert!(join(&[square(0.0, 0.0, 10.0, 10.0), square(100.0, 0.0, 10.0, 10.0)]).is_none());
    let real = turned(&spanner(), 57.0, [80.0, 140.0]);
    let (s, place) = Shape::placed("x", &poly(&real)).unwrap();
    assert!((s.size()[1] - 120.0).abs() < 0.1);
    let back: Vec<Vec<P>> = s.loops.iter().map(|l| l.iter().map(|p| place.back(*p)).collect()).collect();
    assert!(worst(&back, &real) < 0.03);
    let p = place.back(place.to([33.0, 44.0]));
    assert!((p[0] - 33.0).abs() < 1e-9 && (p[1] - 44.0).abs() < 1e-9);
    assert!((X::from_polygons_with_fill_rule(&back, FillRule::NonZero).area() - poly(&real).area()).abs() < 1.0);
}
