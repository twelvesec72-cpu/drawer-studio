//! The slow work, kept off the window's thread: the 3D view and downloads.
use crate::drawer::{Drawer, Made, Piece};
use crate::export::{self, all_of};
use case_studio::{solid::M, stl};
use eframe::egui::ColorImage;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something to draw: corners, each with its face's normal, and the box round them.
#[derive(Default)]
pub struct Mesh { pub data: Vec<[f32; 6]>, pub min: [f32; 3], pub max: [f32; 3] }
/// A piece and the tools in it, where they sit in the drawer.
pub struct Drawn { pub area: usize, pub piece: Arc<Mesh>, pub tools: Arc<Mesh> }
pub struct Preview {
    pub of: Drawer,
    /// For each area: what is wrong, and how many pieces it prints as.
    pub areas: Vec<(Option<String>, usize)>,
    pub drawn: Vec<Drawn>,
    pub different: usize,
    pub magnets: usize,
    pub took: Duration,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Which { All, Area(usize), Tests, Layout }
pub enum Done {
    /// How many layouts this one catches up on, and what came of it.
    Preview(usize, Result<Box<Preview>, String>),
    /// Where it went. None if it was cancelled.
    Saved(Result<Option<PathBuf>, String>),
    Opened(Result<Option<Box<Drawer>>, String>),
    /// A photo of tools; None if none was chosen.
    Photo(Result<Option<Box<Loaded>>, String>),
    /// Outlines from a photo, and which asking they answer.
    Outlines(u64, Result<Box<Outlines>, String>),
    /// The bigger network has come; false if it was stopped.
    Sharper(Result<bool, String>),
    /// Tools read from a file.
    Tools(Result<Vec<crate::library::Shape>, String>),
}
fn guard<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> { guard_or("Something went wrong making these pieces. Change a setting and try again.", f) }
fn guard_or<T>(or: &str, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> { catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(or.into())) }
/// A photo, a smaller copy for the screen, and the paper's corners if they were found.
pub struct Loaded { pub img: Arc<image::RgbImage>, pub view: ColorImage, pub corners: Option<[[f64; 2]; 4]> }
/// The sheet from straight above, its size in mm, and what lies on it.
pub struct Outlines { pub view: ColorImage, pub paper: [f64; 2], pub found: Vec<crate::trace::Found> }
fn view(img: &image::RgbImage) -> ColorImage {
    let k = 2048.0 / img.width().max(img.height()) as f64;
    let small;
    let img = if k < 1.0 { small = image::imageops::resize(img, ((img.width() as f64 * k) as u32).max(1), ((img.height() as f64 * k) as u32).max(1), image::imageops::FilterType::Triangle); &small } else { img };
    ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw())
}
fn mesh(all: &[M]) -> Mesh {
    let mut out = Mesh { data: vec![], min: [f32::MAX; 3], max: [f32::MIN; 3] };
    for m in all {
        for t in &stl::tris(m).0 {
            let n = stl::Tris::normal(t);
            for v in t {
                for k in 0..3 { out.min[k] = out.min[k].min(v[k]); out.max[k] = out.max[k].max(v[k]); }
                out.data.push([v[0], v[1], v[2], n[0], n[1], n[2]]);
            }
        }
    }
    out
}
type Cache = Vec<(Piece, Arc<Mesh>, Arc<Mesh>)>;
fn preview(d: Drawer, cache: &mut Cache) -> Result<Box<Preview>, String> {
    let t = Instant::now();
    let made: Vec<Made> = all_of(&d.areas, |a| d.make(a));
    let pieces: Vec<(usize, Piece)> = made.iter().enumerate().flat_map(|(i, m)| m.pieces.iter().map(move |p| (i, p.clone()))).collect();
    let done = all_of(&pieces, |(_, p)| {
        if let Some(c) = cache.iter().find(|c| c.0 == *p) { return Ok((c.1.clone(), c.2.clone())); }
        let s = p.make.solid();
        s.status().map_err(|e| format!("A piece could not be made: {e}"))?;
        Ok((Arc::new(mesh(&[p.place(&s)])), Arc::new(mesh(&p.tools().iter().map(|t| p.place(t)).collect::<Vec<_>>()))))
    }).into_iter().collect::<Result<Vec<_>, String>>()?;
    *cache = pieces.iter().zip(&done).map(|((_, p), (a, b))| (p.clone(), a.clone(), b.clone())).collect();
    let mut different: Vec<&crate::drawer::Make> = Vec::new();
    for (_, p) in &pieces { if !different.contains(&&p.make) { different.push(&p.make); } }
    Ok(Box::new(Preview { different: different.len(), magnets: pieces.iter().map(|p| p.1.make.magnets().len()).sum(), areas: made.iter().map(|m| (m.warn.clone(), m.pieces.len())).collect(),
        drawn: pieces.iter().zip(done).map(|((area, _), (piece, tools))| Drawn { area: *area, piece, tools }).collect(), took: t.elapsed(), of: d }))
}

pub struct Worker { render: Sender<Drawer>, send: Sender<Done>, pub done: Receiver<Done>, wake: Arc<dyn Fn() + Send + Sync> }
impl Worker {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (render, jobs) = channel::<Drawer>();
        let (send, done) = channel();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        let (out, ping) = (send.clone(), wake.clone());
        std::thread::spawn(move || {
            let mut cache = Cache::new();
            while let Ok(mut job) = jobs.recv() {
                // Only the newest matters; dragging a number queues many.
                let mut n = 1;
                while let Ok(newer) = jobs.try_recv() { job = newer; n += 1; }
                if out.send(Done::Preview(n, guard(|| preview(job, &mut cache)))).is_err() { break; }
                ping();
            }
        });
        Worker { render, send, done, wake }
    }
    pub fn render(&self, d: Drawer) { let _ = self.render.send(d); }
    fn run(&self, f: impl FnOnce() -> Done + Send + 'static) {
        let (out, ping) = (self.send.clone(), self.wake.clone());
        std::thread::spawn(move || { let _ = out.send(f()); ping(); });
    }
    /// Makes a download, asks where to put it, and writes it.
    pub fn save(&self, d: Drawer, which: Which, ask: impl FnOnce(&str) -> Option<PathBuf> + Send + 'static) {
        self.run(move || Done::Saved(guard(|| {
            let (name, data) = match which {
                Which::All => export::download(&d, None)?,
                Which::Area(i) => export::download(&d, Some(i))?,
                Which::Tests => export::test_prints(&d)?,
                Which::Layout => (format!("{}.json", export::drawer_name(&d)), crate::settings::text(&d).into_bytes()),
            };
            let Some(path) = ask(&name) else { return Ok(None) };
            std::fs::write(&path, data).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
            Ok(Some(path))
        })));
    }
    /// Reads tools from SVG files.
    pub fn tools(&self, ask: impl FnOnce() -> Vec<PathBuf> + Send + 'static) {
        self.run(move || Done::Tools(guard(|| {
            let mut out = Vec::new();
            for p in ask() {
                let name = p.file_stem().unwrap_or_default().to_string_lossy().replace(['_', '-'], " ");
                let data = std::fs::read(&p).map_err(|e| format!("That file could not be opened: {e}"))?;
                out.extend(crate::library::from_svg(&data, &name).map_err(|e| format!("{}: {e}", p.file_name().unwrap_or_default().to_string_lossy()))?);
            }
            Ok(out)
        })));
    }
    /// Reads a photo and looks for the paper in it.
    pub fn photo(&self, ask: impl FnOnce() -> Option<PathBuf> + Send + 'static) {
        self.run(move || Done::Photo(guard_or("That photo could not be read.", || {
            let Some(p) = ask() else { return Ok(None) };
            let img = crate::photo::read(&std::fs::read(&p).map_err(|e| format!("That photo could not be opened: {e}"))?)?;
            Ok(Some(Box::new(Loaded { view: view(&img), corners: crate::photo::find_paper(&img), img: Arc::new(img) })))
        })));
    }
    /// Straightens a photo by the paper's corners and draws round what is on it. Says which asking this is.
    pub fn trace(&self, img: Arc<image::RgbImage>, corners: [[f64; 2]; 4], sheet: [f64; 2], big: Option<PathBuf>) -> u64 {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.run(move || Done::Outlines(id, guard_or("That photo could not be traced. Check that the corners are on the paper.", || {
            let f = crate::photo::flat(&img, corners, sheet).ok_or("Those corners do not make a sheet of paper. Drag each one onto its own corner.")?;
            let found = match big { Some(b) => crate::trace::trace(&f, &crate::trace::big(&b)?)?, None => crate::trace::trace(&f, crate::trace::small()?)? };
            Ok(Box::new(Outlines { view: view(&f.img), paper: f.paper, found }))
        })));
        id
    }
    pub fn sharper(&self, folder: PathBuf, f: crate::sharper::Fetch) {
        self.run(move || Done::Sharper(guard_or("The download failed.", || crate::sharper::fetch(&folder, &f))));
    }
    pub fn open(&self, ask: impl FnOnce() -> Option<PathBuf> + Send + 'static) {
        self.run(move || Done::Opened(guard(|| ask().map(|p| crate::settings::read(&p).map(Box::new)).transpose())));
    }
}
