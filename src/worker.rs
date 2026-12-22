//! The slow work, kept off the window's thread: the 3D view and downloads.
use crate::drawer::{Drawer, Made, Piece};
use crate::export::{self, all_of};
use case_studio::{solid::M, stl};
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
}
fn guard<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err("Something went wrong making these pieces. Change a setting and try again.".into()))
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
    pub fn open(&self, ask: impl FnOnce() -> Option<PathBuf> + Send + 'static) {
        self.run(move || Done::Opened(guard(|| ask().map(|p| crate::settings::read(&p).map(Box::new)).transpose())));
    }
}
