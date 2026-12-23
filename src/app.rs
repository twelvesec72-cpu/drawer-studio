//! The window: the drawer's plan and its options on the left, the drawer on the right.
use crate::bits::Bits;
use crate::drawer::{block, connected, ends, is_rect, short, typed, Area, Drawer, What, INCH};
use crate::long_tools::Long;
use crate::worker::{Done, Preview, Which, Worker};
use crate::library::{Finger, Library, Shape, LONGEST};
use crate::outline_view::{Editor, Press};
use crate::{arrange_view::Arrange, traced::{Placed, Traced}};
use crate::photo_view::{Out, PhotoView, Sharper};
use crate::{rack::names, settings, sizes};
use case_studio::{grid::Board, look::{self, *}, tray::{touching, Square}, viewer::{Shown, Viewer}};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Layout as Flow, Rect, RichText, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const LICENCES: &str = include_str!("../assets/licences.txt");
/// Bin, sockets, wrenches, long tools, bits, traced: on the plan and in 3D.
const KINDS: [(u8, u8, u8); 6] = [(0x5d, 0x83, 0x8f), (0xc4, 0x84, 0x3c), (0x6b, 0x8f, 0x5e), (0xb0, 0x5f, 0x4a), (0x86, 0x74, 0xa3), (0x3f, 0x8a, 0x80)];
fn paint(k: usize) -> Color32 { let c = KINDS[k]; Color32::from_rgb(c.0, c.1, c.2) }
fn shade(k: usize, by: f32) -> [f32; 3] { let c = KINDS[k]; [c.0, c.1, c.2].map(|x| (x as f32 / 255.0 * by).min(1.0)) }
const PHOTOS: [&str; 8] = ["jpg", "jpeg", "png", "webp", "bmp", "heic", "heif", "jfif"];
const EMPTY: Color32 = Color32::from_rgb(0xf3, 0xf1, 0xec);
const HOT: Color32 = Color32::from_rgb(0xdf, 0xe9, 0xe1);
const BOARD: Color32 = Color32::from_rgb(0xcf, 0xca, 0xc0);

pub struct App {
    pub d: Drawer,
    pub viewer: Viewer,
    pub library: Library,
    /// The traced tool whose details are open, and the one in the library about to be deleted.
    pub tool: Option<usize>,
    /// The finger hole being changed, and the outline on the stage.
    pub hole: Option<usize>,
    pub editor: Option<Editor>,
    /// The area whose tools are being moved about.
    pub arrange: Option<Arrange>,
    doomed: Option<usize>,
    /// The photo being traced, the paper it was last on, and the bigger network.
    pub photo: Option<PhotoView>,
    sheet: usize,
    reading: bool,
    pub sharper: Sharper,
    worker: Worker,
    folder: Option<PathBuf>,
    /// Tests: save here without asking.
    pub save_to: Option<PathBuf>,
    open: [bool; 3],
    // The plan
    pub sel: Option<usize>,
    from: Option<Square>,
    undo: Vec<Drawer>,
    /// The layout before the change being made now, and when it last changed.
    before: Drawer,
    changed: Option<Instant>,
    // Rendering
    sent: Option<Drawer>,
    sent_at: Instant,
    pub busy: usize,
    pub shown: Option<Box<Preview>>,
    pub tools: bool,
    dirty: bool,
    pub status: String,
    pub error: Option<String>,
    saving: bool,
    kept: Drawer,
    kept_at: Instant,
    licences: bool,
}

pub(crate) fn head(ui: &mut Ui, text: &str) -> egui::Response { ui.label(RichText::new(text).font(bold(13.5))) }
/// What a number counts: things, or a length kept in mm and shown in mm or inches.
#[derive(Clone, Copy)]
pub(crate) enum Unit { Count, Length { inches: bool } }
/// A labelled number, with a slider. It is only written to when it is changed by hand,
/// so showing it in other units never moves it.
pub(crate) fn number(ui: &mut Ui, text: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, step: f64, unit: Unit) {
    ui.add_space(5.0);
    let l = head(ui, text);
    let (per, inches, suffix) = match unit { Unit::Count => (1.0, false, ""), Unit::Length { inches: true } => (INCH, true, " in"), Unit::Length { inches: false } => (1.0, false, " mm") };
    let step = if !inches { step } else if step >= 0.5 { 1.0 / 16.0 } else { 0.005 };
    let shown = range.start() / per..=range.end() / per;
    let mut new = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = ui.available_width() - 96.0;
        let mut x = *v / per;
        let r = ui.add(egui::Slider::new(&mut x, shown.clone()).step_by(step).show_value(false)).labelled_by(l.id);
        if r.changed() && (r.dragged() || r.clicked() || r.has_focus() || r.is_pointer_button_down_on()) { new = Some(x); }
        let mut x = *v / per;
        let mut box_ = egui::DragValue::new(&mut x).speed(step * 0.25).range(shown).update_while_editing(false).suffix(suffix)
            .custom_formatter(move |x, _| short(x, if inches { 3 } else { 2 }));
        if matches!(unit, Unit::Length { .. }) { box_ = box_.custom_parser(move |t| typed(t, inches)); }
        let r = ui.add_sized([84.0, 28.0], box_).labelled_by(l.id);
        // Dragging goes in steps; typing is taken as it is.
        if r.changed() { new = Some(if r.dragged() { (x / step).round() * step } else { x }); }
    });
    if let Some(x) = new { *v = ((x * per * 1000.0).round() / 1000.0).clamp(*range.start(), *range.end()); }
}
fn toggle(ui: &mut Ui, text: &str, hint: &str, on: &mut bool) -> bool {
    ui.add_space(5.0);
    let mut flipped = false;
    ui.horizontal(|ui| {
        head(ui, text);
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| flipped = switch(ui, on, text));
    });
    if !hint.is_empty() { note(ui, hint, MUTED); }
    flipped
}
/// Buttons in a row, one of them chosen. True when that changes.
fn choose<T: PartialEq + Copy>(ui: &mut Ui, text: &str, v: &mut T, all: &[(T, &str)]) -> bool {
    ui.add_space(5.0);
    if !text.is_empty() { head(ui, text); }
    let was = *v;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let w = (ui.available_width() - 6.0 * (all.len() - 1) as f32) / all.len() as f32;
        for (x, name) in all {
            if chip_button(ui, name, *v == *x, w) { *v = *x; }
        }
    });
    was != *v
}
fn chip_button(ui: &mut Ui, name: &str, on: bool, width: f32) -> bool {
    let (fill, ink, line) = if on { (ACCENT_SOFT, ACCENT, ACCENT) } else { (Color32::WHITE, MUTED, LINE) };
    let r = ui.add(egui::Button::new(RichText::new(name).size(12.5).color(ink)).fill(fill).stroke(Stroke::new(1.0, line)).min_size(vec2(width, 26.0)));
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
    r.clicked()
}
/// Which sizes of a set to make places for.
fn pick(ui: &mut Ui, all: &[String], picked: &mut Vec<String>) {
    ui.add_space(5.0);
    ui.horizontal(|ui| {
        head(ui, "Sizes");
        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
            if ui.add(quiet("None")).clicked() { picked.clear(); }
            if ui.add(quiet("All")).clicked() { *picked = all.to_vec(); }
        });
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        for n in all {
            let on = picked.contains(n);
            if chip_button(ui, n, on, 34.0) {
                if on { picked.retain(|x| x != n); } else { picked.push(n.clone()); }
            }
        }
    });
    picked.sort_by_key(|n| all.iter().position(|x| x == n));
}
/// A small picture of a tool, lying down.
fn thumb(ui: &mut Ui, s: &Shape, colour: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(56.0, 26.0), Sense::hover());
    let ([w, l], (a, b)) = (s.size(), s.ends());
    let mid = vec2((a[1] + b[1]) as f32, (a[0] + b[0]) as f32) / 2.0;
    let k = (r.width() as f64 / l.max(1.0)).min(r.height() as f64 / w.max(1.0)) as f32;
    for p in &s.loops {
        let pts: Vec<egui::Pos2> = p.iter().map(|p| r.center() + (vec2(p[1] as f32, p[0] as f32) - mid) * k).collect();
        ui.painter().add(egui::Shape::closed_line(pts, Stroke::new(1.3, colour)));
    }
}
fn named(ui: &mut Ui, s: &Shape, len: Unit) {
    let inches = matches!(len, Unit::Length { inches: true });
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.set_width((ui.available_width() - 110.0).max(60.0));
        ui.add(egui::Label::new(RichText::new(if s.name.trim().is_empty() { "No name" } else { s.name.trim() }).size(13.0)).truncate());
        let long = s.size()[1];
        ui.label(RichText::new(if inches { format!("{} in long", short(long / INCH, 2)) } else { format!("{} mm long", short(long, 0)) }).size(11.5).color(MUTED));
    });
}
/// What was clicked in a tool's row.
#[derive(PartialEq)]
enum Row { Nothing, Gone, Open, Outline }
/// One tool of an area, its details open or not.
fn tool_row(ui: &mut Ui, s: &mut Shape, turn: &mut f64, open: bool, editing: bool, len: Unit, hole: &mut Option<usize>) -> Row {
    let mut out = Row::Nothing;
    ui.add_space(4.0);
    egui::Frame::new().stroke(Stroke::new(1.0, if open { ACCENT } else { LINE })).corner_radius(8).inner_margin(egui::Margin::symmetric(9, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            thumb(ui, s, INK);
            named(ui, s, len);
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                if ui.add(quiet("Remove")).on_hover_text("Out of this area. It stays in your tools.").clicked() { out = Row::Gone; }
                if ui.add(quiet(if open { "Close" } else { "Edit" })).clicked() { out = Row::Open; }
            });
        });
        if !open { return; }
        ui.add_space(4.0);
        let l = head(ui, "Label");
        ui.add(egui::TextEdit::singleline(&mut s.name).hint_text("No label").char_limit(60).margin(vec2(10.0, 6.0)).desired_width(f32::INFINITY)).labelled_by(l.id);
        number(ui, "Thickness", &mut s.thick, 1.0..=80.0, 0.5, len);
        note(ui, "Measure it lying flat, at its thickest.", MUTED);
        let long = s.size()[1];
        let mut new = long;
        number(ui, "Length", &mut new, 5.0..=LONGEST, 0.5, len);
        if (new - long).abs() > 0.001 { s.stretch(new); }
        note(ui, "Type what you measure, and the whole outline is scaled to match.", MUTED);
        // The slider goes by the straight and diagonal ones; any angle can be typed.
        number(ui, "Rotation, degrees", turn, -180.0..=180.0, 45.0, Unit::Count);
        ui.add_space(6.0);
        if ui.add_enabled(!editing, egui::Button::new(if editing { "Editing the outline" } else { "Edit outline and holes" })).on_hover_text("Move, add and remove its points, and drag finger holes into place").clicked() { out = Row::Outline; }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            head(ui, "Finger holes");
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| if ui.add_enabled(s.fingers.len() < 20, quiet("Add hole")).clicked() {
                s.fingers.push(s.finger());
                *hole = Some(s.fingers.len() - 1);
                out = Row::Outline;
            });
        });
        let mut drop = None;
        for (n, f) in s.fingers.iter_mut().enumerate() {
            ui.push_id(("hole", n), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    note(ui, format!("{}", n + 1), MUTED);
                    for (k, name) in ["Round", "Oval", "Pill"].iter().enumerate() {
                        if chip_button(ui, name, f.kind == k, 46.0) { f.kind = k; if k == 0 { f.long = f.wide; } *hole = Some(n); }
                    }
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        if ui.add(quiet("Remove hole")).clicked() { drop = Some(n); }
                        if ui.add(quiet(if *hole == Some(n) { "Hide" } else { "Size" })).clicked() { *hole = if *hole == Some(n) { None } else { Some(n) }; }
                    });
                });
                if *hole != Some(n) { return; }
                if f.kind == 0 { number(ui, "Hole diameter", &mut f.long, Finger::LEAST..=Finger::WIDE, 1.0, len); }
                else {
                    number(ui, "Hole length", &mut f.long, Finger::LEAST..=Finger::LONG, 1.0, len);
                    number(ui, "Hole width", &mut f.wide, Finger::LEAST..=Finger::WIDE, 1.0, len);
                    number(ui, "Turned, degrees", &mut f.turn, -90.0..=90.0, 5.0, Unit::Count);
                }
            });
        }
        if let Some(n) = drop { s.fingers.remove(n); *hole = None; }
        if s.fingers.is_empty() { note(ui, "None. The tool may be hard to get out.", MUTED); }
    });
    out
}
fn span(a: Square, b: Square) -> [i64; 4] { ends(&[a, b]) }

impl App {
    /// `folder` is where the layout is kept; None forgets it.
    pub fn new(cc: &eframe::CreationContext<'_>, folder: Option<PathBuf>) -> Self {
        look::setup(&cc.egui_ctx);
        let d = folder.as_deref().map(settings::load).unwrap_or_else(Drawer::example);
        let ctx = cc.egui_ctx.clone();
        let mut viewer = Viewer::new(cc.wgpu_render_state.clone());
        (viewer.theta, viewer.phi) = (252f32.to_radians(), 42f32.to_radians());
        let have = folder.as_deref().is_some_and(crate::sharper::have);
        App { photo: None, sheet: 0, reading: false, sharper: Sharper { folder: folder.clone(), have, on: have, ..Default::default() }, library: Library::open(folder.as_deref()), tool: None, hole: None, editor: None, arrange: None, doomed: None, viewer, worker: Worker::new(move || ctx.request_repaint()), folder, save_to: None, open: [false; 3], sel: None, from: None, undo: vec![], before: d.clone(), changed: None,
            sent: None, sent_at: Instant::now(), busy: 0, shown: None, tools: true, dirty: false, status: String::new(), error: None, saving: false, kept: d.clone(), kept_at: Instant::now(), licences: false, d }
    }
    fn hear(&mut self, ctx: &egui::Context) {
        while let Ok(x) = self.worker.done.try_recv() {
            match x {
                Done::Preview(n, r) => {
                    self.busy -= n;
                    match r {
                        Ok(p) => {
                            self.status = format!("Rendered in {:.1} s", p.took.as_secs_f64().max(0.05));
                            self.shown = Some(p);
                            self.dirty = true;
                            self.error = None;
                        }
                        Err(e) => { self.error = Some(e); self.status = "Not rendered".into(); }
                    }
                }
                Done::Saved(r) => {
                    self.saving = false;
                    match r {
                        Ok(Some(p)) => self.status = format!("Saved {}", p.file_name().unwrap_or_default().to_string_lossy()),
                        Ok(None) => {}
                        Err(e) => self.error = Some(e),
                    }
                }
                Done::Opened(r) => match r {
                    Ok(Some(d)) => { self.settle(); self.swap(*d); self.sel = None; self.error = None; }
                    Ok(None) => {}
                    Err(e) => self.error = Some(e),
                },
                Done::Photo(r) => {
                    self.reading = false;
                    match r {
                        Ok(Some(p)) => { self.editor = None; self.error = None; self.photo = Some(PhotoView::new(p, self.sheet)); }
                        Ok(None) => {}
                        Err(e) => if let Some(p) = &mut self.photo { p.wrong = Some(e); } else { self.error = Some(e); },
                    }
                }
                Done::Outlines(id, r) => if let Some(p) = &mut self.photo { p.take(ctx, id, r); },
                Done::Sharper(r) => {
                    self.sharper.fetch = None;
                    match r { Ok(got) => { (self.sharper.have, self.sharper.on) = (got, got); } Err(e) => self.sharper.wrong = Some(e) }
                }
                Done::Tools(r) => match r {
                    Ok(l) => { if !l.is_empty() { self.error = None; } self.take(l); }
                    Err(e) => self.error = Some(e),
                },
            }
        }
    }
    /// New tools go in the library, and in the area on screen if it is for them.
    pub fn take(&mut self, new: Vec<Shape>) {
        for s in &new { self.library.add(s.clone()); }
        if let Some(i) = self.sel { self.put(i, new); }
    }
    /// Puts tools in an area. One square grows to fit them; a bigger area keeps its size.
    fn put(&mut self, i: usize, new: Vec<Shape>) {
        let (Some(a), false) = (self.d.areas.get(i), new.is_empty()) else { return };
        let one = a.cells.len() == 1;
        let room = self.d.room(ends(&self.d.live(a)));
        let Some(What::Traced(t)) = self.d.areas.get_mut(i).map(|a| &mut a.what) else { return };
        if one && t.tools.is_empty() { t.fit = true; }
        self.tool = Some(t.tools.len());
        self.hole = None;
        for s in new {
            let mut s = Placed::from(s);
            // One that only fits lying across starts that way.
            let [w, l] = s.size();
            if !t.fit && l + 8.0 > room.d && l + 8.0 <= room.w && w + 8.0 <= room.d { s.face(90.0); }
            t.tools.push(s);
        }
    }
    /// Renders, remembers and saves what has changed.
    fn keep_up(&mut self, ctx: &egui::Context) {
        if self.sent.as_ref() != Some(&self.d) {
            self.d.refit();
            self.worker.render(self.d.clone());
            self.sent = Some(self.d.clone());
            self.busy += 1;
            self.sent_at = Instant::now();
            if self.d != self.before { self.changed = Some(Instant::now()); }
        }
        // A step to undo ends when things have been still for a moment, not at every tick of a slider.
        if let Some(t) = self.changed {
            if t.elapsed() > Duration::from_millis(350) && !ctx.input(|i| i.pointer.any_down()) { self.settle(); } else { ctx.request_repaint_after(Duration::from_millis(370)); }
        }
        if self.kept != self.d || self.library.unsaved() {
            if self.kept_at.elapsed() > Duration::from_millis(400) { self.keep(); } else { ctx.request_repaint_after(Duration::from_millis(420)); }
        }
    }
    fn len(&self) -> Unit { Unit::Length { inches: self.d.inches } }
    /// Which units to show. Not a step to undo: nothing in the drawer changes.
    pub fn units(&mut self, inches: bool) { (self.d.inches, self.before.inches) = (inches, inches); }
    /// Puts another layout in, keeping the units on screen.
    fn swap(&mut self, d: Drawer) { self.d = Drawer { inches: self.d.inches, ..d }; }
    fn settle(&mut self) {
        self.changed = None;
        if self.before != self.d {
            self.undo.push(std::mem::replace(&mut self.before, self.d.clone()));
            if self.undo.len() > 100 { self.undo.remove(0); }
        }
    }
    pub fn undo(&mut self) {
        self.settle();
        if let Some(d) = self.undo.pop() {
            // The library goes back with the tools it lent.
            for (now, was) in self.d.areas.iter().zip(&d.areas) {
                if let (What::Traced(a), What::Traced(b)) = (&now.what, &was.what) {
                    if a.tools.len() == b.tools.len() { for (x, y) in a.tools.iter().zip(&b.tools) { if x.shape != y.shape { self.library.follow(x, y); } } }
                }
            }
            self.swap(d);
            self.before = self.d.clone();
            self.sel = self.sel.filter(|i| *i < self.d.areas.len());
        }
    }
    fn keep(&mut self) {
        if let Some(f) = &self.folder {
            // Not being able to save the layout is no reason to stop.
            if let Err(e) = settings::save(f, &self.d) { eprintln!("layout not saved: {e}"); }
        }
        if let Err(e) = self.library.save() { eprintln!("tools not saved: {e}"); }
        self.kept = self.d.clone();
        self.kept_at = Instant::now();
    }
    /// What the last render said about an area, if it is still about this one.
    pub fn news(&self, i: usize) -> Option<&(Option<String>, usize)> {
        self.shown.as_ref().filter(|s| s.of.areas.get(i) == self.d.areas.get(i)).and_then(|s| s.areas.get(i))
    }

    // -------------------------------------------------------- the panel ---
    fn panel(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        egui::Panel::bottom("foot").frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 8))).show(ui, |ui| {
            ui.horizontal(|ui| {
                note(ui, concat!("v", env!("CARGO_PKG_VERSION")), MUTED);
                ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                    if ui.add(quiet("Example")).on_hover_text("Replaces the layout with the example drawer. Undo brings yours back.").clicked() { self.settle(); self.swap(Drawer::example()); self.sel = None; }
                    if ui.add(quiet("Licences")).clicked() { self.licences = true; }
                    if ui.add(quiet("Save as…")).on_hover_text("Saves this layout as a file, one for each drawer").clicked() { self.save(Which::Layout, frame); }
                    if ui.add(quiet("Open…")).clicked() { self.open_file(frame); }
                });
            });
        });
        egui::CentralPanel::no_frame().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin { left: 18, right: 18, top: 18, bottom: 12 }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Drawer Studio").font(bold(19.0)));
                        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if chip_button(ui, "Inches", self.d.inches, 60.0) { self.units(true); }
                            if chip_button(ui, "mm", !self.d.inches, 44.0) { self.units(false); }
                        });
                    });
                    ui.label(RichText::new("Bins and tool holders that fill a drawer").size(13.0).color(MUTED));
                    ui.add_space(12.0);
                    let d = &self.d;
                    let sum = format!("{} × {} × {}", d.show(d.w), d.show(d.d), d.long(d.h));
                    self.fold(ui, 0, "Drawer & printer", &sum, |me, ui| {
                        let len = me.len();
                        number(ui, "Inside width", &mut me.d.w, 80.0..=1500.0, 0.5, len);
                        number(ui, "Inside depth, front to back", &mut me.d.d, 80.0..=1000.0, 0.5, len);
                        number(ui, "Usable height", &mut me.d.h, 20.0..=400.0, 0.5, len);
                        note(ui, "From the drawer's floor to the lowest thing above it when it is shut.", MUTED);
                        number(ui, "Printer bed width", &mut me.d.bed[0], 120.0..=1000.0, 1.0, len);
                        number(ui, "Printer bed depth", &mut me.d.bed[1], 120.0..=1000.0, 1.0, len);
                    });
                    self.boxed(ui, |me, ui| me.plan(ui));
                    if self.sel.is_some() { self.boxed(ui, |me, ui| me.contents(ui, frame)); }
                    let sum = if self.d.magnets { format!("{} × {}", self.d.fine(self.d.mag_w).trim_end_matches([' ', 'm', 'i', 'n']), self.d.fine(self.d.mag_t)) } else { "Off".into() };
                    self.fold(ui, 2, "Magnets", &sum, |me, ui| {
                        toggle(ui, "Magnets in the bases", "Sealed pockets in the bottom of every piece, to hold it still in a steel drawer", &mut me.d.magnets);
                        if !me.d.magnets { return; }
                        let len = me.len();
                        number(ui, "Magnet diameter", &mut me.d.mag_w, 3.0..=20.0, 0.5, len);
                        number(ui, "Magnet thickness", &mut me.d.mag_t, 1.0..=5.0, 0.5, len);
                        choose(ui, "In each piece, at most", &mut me.d.mag_n, &[(2, "2"), (4, "4")]);
                        ui.add_space(5.0);
                        if let Some(m) = me.d.magnet() {
                            note(ui, format!("Pause the print at {:.1} mm, drop the magnets in, and carry on. The next layers seal them in. That is for 0.2 mm layers; the print list explains others.", m.top), INK);
                        }
                    });
                    let sum = format!("{} loose · {} bins", self.d.fine(self.d.loose), self.d.long(self.d.bin_h));
                    self.fold(ui, 1, "Fit & bins", &sum, |me, ui| {
                        let len = me.len();
                        number(ui, "Looseness", &mut me.d.loose, 0.0..=1.0, 0.05, len);
                        note(ui, "Added to every hole and slot, and taken off socket posts.", MUTED);
                        if ui.add_enabled(!me.saving, egui::Button::new("Save test prints (.zip)")).on_hover_text("Small pieces that show whether the fits are right on your printer").clicked() { me.save(Which::Tests, frame); }
                        number(ui, "Bin height", &mut me.d.bin_h, 15.0..=200.0, 1.0, len);
                        if me.d.bin_h > me.d.h { note(ui, "Bins stop at the drawer's height.", MUTED); }
                        number(ui, "Bin wall", &mut me.d.wall, 0.8..=4.0, 0.1, len);
                        number(ui, "Inside corner radius", &mut me.d.round, 2.0..=20.0, 0.5, len);
                        note(ui, "Rounds the bottom edges of bins so small things slide out. Narrow compartments use less.", MUTED);
                        number(ui, "Gap between pieces", &mut me.d.gap, 0.0..=3.0, 0.1, len);
                        number(ui, "Gap round the edge", &mut me.d.edge, 0.0..=10.0, 0.1, len);
                        number(ui, "Plan square", &mut me.d.square, 20.0..=80.0, 1.0, len);
                        note(ui, "About how wide one square is. Changing it changes the size of every area.", MUTED);
                    });
                });
            });
        });
    }
    fn boxed(&mut self, ui: &mut Ui, add: impl FnOnce(&mut Self, &mut Ui)) {
        egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, LINE)).corner_radius(10).inner_margin(egui::Margin { left: 14, right: 14, top: 10, bottom: 12 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(self, ui);
        });
        ui.add_space(6.0);
    }
    fn fold(&mut self, ui: &mut Ui, i: usize, title: &str, summary: &str, add: impl FnOnce(&mut Self, &mut Ui)) {
        egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, LINE)).corner_radius(10).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if section_bar(ui, title, summary, self.open[i]) { self.open[i] = !self.open[i]; }
            if self.open[i] {
                let r = ui.max_rect();
                ui.painter().hline(r.x_range(), ui.cursor().top(), Stroke::new(1.0, LINE));
                egui::Frame::new().inner_margin(egui::Margin { left: 14, right: 14, top: 6, bottom: 12 }).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    add(self, ui);
                });
            }
        });
        ui.add_space(6.0);
    }

    // --------------------------------------------------------- the plan ---
    /// Adds the empty squares of a block to an area, as far as they hang together.
    fn grow(&mut self, i: usize, e: [i64; 4]) {
        self.settle();
        let mut c = self.d.areas[i].cells.clone();
        c.extend(block(e).filter(|q| self.d.owner(*q).is_none()));
        self.reshape(i, connected(&c));
    }
    /// Changes an area's squares, leaving tools placed by hand where they are in the drawer.
    fn reshape(&mut self, i: usize, cells: Vec<Square>) {
        let (was, now, s) = (ends(&self.d.areas[i].cells), ends(&cells), self.d.cell());
        self.d.areas[i].cells = cells;
        if let What::Traced(t) = &mut self.d.areas[i].what {
            for p in t.tools.iter_mut().filter_map(|s| s.at.as_mut()) { for k in 0..2 { p[k] += (was[k] - now[k]) as f64 * s[k]; } }
        }
    }
    /// The area under a square: the chosen one if it is there, as areas of traced tools may overlap.
    fn owner(&self, q: Square) -> Option<usize> { self.sel.filter(|i| self.d.areas.get(*i).is_some_and(|a| a.cells.contains(&q))).or_else(|| self.d.owner(q)) }
    /// Where an area that fits its tools goes when it is dragged this far: in the drawer, if it is not too big.
    fn moved(&self, i: usize, a: Square, b: Square) -> [i64; 4] {
        let e = ends(&self.d.areas[i].cells);
        [(e[0] + b.0 - a.0).min(self.d.cols() - e[2]).max(0), (e[1] + b.1 - a.1).min(self.d.rows() - e[3]).max(0), e[2], e[3]]
    }
    fn fits(&self, i: usize) -> bool { self.d.areas.get(i).is_some_and(Area::fits) }
    fn start(&mut self, e: [i64; 4], from: Square) {
        self.settle();
        // From the square the drag began on, so that is the part kept if something is in the way.
        let mut c = vec![from];
        c.extend(block(e).filter(|q| *q != from && self.d.owner(*q).is_none()));
        self.d.areas.push(Area { cells: connected(&c), what: What::new(0) });
        self.sel = Some(self.d.areas.len() - 1);
    }
    fn remove(&mut self, i: usize) {
        self.settle();
        self.d.areas.remove(i);
        self.sel = None;
    }
    fn plan(&mut self, ui: &mut Ui) {
        let (nc, nr) = (self.d.cols(), self.d.rows());
        if self.sel.is_some_and(|i| i >= self.d.areas.len()) { self.sel = None; }
        ui.horizontal(|ui| {
            head(ui, "Layout");
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                if ui.add_enabled(!self.d.areas.is_empty(), quiet("Clear")).on_hover_text("Empties the plan. Undo brings it back.").clicked() { self.settle(); self.d.areas.clear(); self.sel = None; }
                if ui.add_enabled(!self.undo.is_empty() || self.changed.is_some(), quiet("Undo")).on_hover_text("Ctrl+Z").clicked() { self.undo(); }
            });
        });
        note(ui, if self.sel.is_some_and(|i| self.fits(i)) { "Drag this area to move it. It sizes itself to its tools." } else if self.sel.is_none() { "Drag over empty squares to make an area. Click an area to choose what goes in it." }
            else { "Drag from this area, or click an empty square beside it, to add to it. Right-click a square to take it out." }, MUTED);
        ui.add_space(2.0);
        let w = ui.available_width();
        let h = (w * (self.d.d / self.d.w) as f32).clamp(w * 0.3, w * 1.3);
        let side = |ui: &mut Ui, t: &str| { let (r, _) = ui.allocate_exact_size(vec2(w, 14.0), Sense::hover()); centred(ui, r.center(), t, 11.0, MUTED); };
        side(ui, "Back");
        let (rect, r) = ui.allocate_exact_size(vec2(w, h), Sense::click_and_drag());
        r.widget_info(|| WidgetInfo::labeled(Role::Image, true, format!("Plan of the drawer, {nc} by {nr} squares")));
        let board = Board { rect, cols: nc, rows: nr };
        let (press, right, held, released, now) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.secondary_clicked(), i.pointer.primary_down(), i.pointer.primary_released(), i.pointer.interact_pos()));
        if let (true, true, Some(x)) = (press, r.is_pointer_button_down_on(), now) { self.from = board.at(x, 0.0); }
        let to = now.and_then(|x| board.at(rect.clamp(x), 0.0));
        let mut drag = None;
        if let (Some(a), Some(b)) = (self.from, to) {
            drag = Some((a, span(a, b)));
            if released {
                match (self.owner(a), a == b) {
                    (Some(i), true) => self.sel = if self.sel == Some(i) { None } else { Some(i) },
                    (Some(i), false) if self.fits(i) => { self.settle(); self.sel = Some(i); self.d.areas[i].cells = block(self.moved(i, a, b)).collect(); }
                    (Some(i), false) => { self.sel = Some(i); self.grow(i, span(a, b)); }
                    // An empty square beside the chosen area joins it.
                    (None, true) => match self.sel.filter(|i| !self.fits(*i) && self.d.areas[*i].cells.iter().any(|q| touching(*q, a))) {
                        Some(i) => self.grow(i, span(a, a)),
                        None => self.start(span(a, a), a),
                    },
                    (None, false) => self.start(span(a, b), a),
                }
                drag = None;
            }
        }
        if released || !held { self.from = None; }
        if let (true, true, Some(q)) = (right, r.contains_pointer(), to) {
            if let Some(i) = self.owner(q).filter(|i| !self.fits(*i)) {
                let mut c = self.d.areas[i].cells.clone();
                c.retain(|x| *x != q);
                // The biggest part stays if this cuts it in two.
                let (mut best, mut rest) = (Vec::new(), c);
                while !rest.is_empty() {
                    let part = connected(&rest);
                    rest.retain(|x| !part.contains(x));
                    if part.len() > best.len() { best = part; }
                }
                self.sel = Some(i);
                if best.is_empty() { self.remove(i); } else {
                    self.settle();
                    self.reshape(i, best); }
            }
        }
        // Tab moves between areas; Enter or Space chooses one.
        let mut ring = None;
        for i in 0..self.d.areas.len() {
            let cells = self.d.live(&self.d.areas[i]);
            let Some(first) = cells.first() else { continue };
            let b = ui.interact(board.square(*first), r.id.with(i), Sense::focusable_noninteractive());
            let on = self.sel == Some(i);
            b.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("Area {}: {}", i + 1, self.title(i))));
            if b.has_focus() {
                ring = Some(i);
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) || i.consume_key(egui::Modifiers::NONE, egui::Key::Space)) { self.sel = if on { None } else { Some(i) }; }
            }
        }

        let pt = ui.painter();
        pt.rect_filled(rect, 8.0, BOARD);
        let hot = r.hover_pos().filter(|_| drag.is_none()).and_then(|x| board.at(x, 0.0));
        // An area being moved shows where it would go.
        let going = drag.and_then(|(a, _)| Some((self.owner(a).filter(|i| self.fits(*i))?, a, to?))).map(|(i, a, b)| self.moved(i, a, b));
        if going.is_some() { drag = None; }
        for q in block([0, 0, nc, nr]).filter(|q| self.d.owner(*q).is_none()) {
            let lit = hot == Some(q) || drag.is_some_and(|(_, e)| (e[0]..e[0] + e[2]).contains(&q.0) && (e[1]..e[1] + e[3]).contains(&q.1));
            board.paint(pt, &[q], if lit { HOT } else { EMPTY });
        }
        // The chosen one last, so that it is on top.
        let order: Vec<usize> = (0..self.d.areas.len()).filter(|i| self.sel != Some(*i)).chain(self.sel).collect();
        for i in order {
            let a = &self.d.areas[i];
            let cells = self.d.live(a);
            if cells.is_empty() { continue; }
            let on = self.sel == Some(i);
            let k = paint(a.what.kind());
            let fill = if on { k } else { Color32::WHITE.lerp_to_gamma(k, if hot.is_some_and(|q| cells.contains(&q)) { 0.62 } else { 0.48 }) };
            board.paint(pt, &cells, fill);
            // Named in the widest stretch of its rows.
            let best = cells.iter().map(|q| { let n = (q.0..).take_while(|c| cells.contains(&(*c, q.1))).count() as i64; (n, *q) }).max_by_key(|x| x.0).unwrap();
            let mut box_ = board.square(best.1).union(board.square((best.1.0 + best.0 - 1, best.1.1)));
            if is_rect(&cells) { let e = ends(&cells); box_ = board.square((e[0], e[1])).union(board.square((e[0] + e[2] - 1, e[1] + e[3] - 1))); }
            let wrong = self.news(i).is_some_and(|n| n.0.is_some());
            let ink = if on { Color32::WHITE } else { INK };
            let g = line(ui, &self.title(i), if on { bold(11.5) } else { look::font(11.5) }, ink, box_.width() - if wrong { 20.0 } else { 6.0 });
            let at = box_.center() - g.size() / 2.0;
            if box_.width() > 24.0 { pt.galley(at + if wrong { vec2(6.0, 0.0) } else { vec2(0.0, 0.0) }, g, ink); }
            if wrong {
                let c = pos2(if box_.width() > 24.0 { (at.x - 4.0).max(box_.left() + 8.0) } else { box_.center().x }, box_.center().y);
                pt.circle_filled(c, 7.0, DANGER);
                centred(ui, c, "!", 11.0, Color32::WHITE);
            }
            if ring == Some(i) { pt.rect_stroke(box_, 4.0, Stroke::new(2.0, INK), StrokeKind::Outside); }
        }
        // Squares that two areas want.
        let mut seen = std::collections::HashSet::new();
        for q in self.d.areas.iter().flat_map(|a| self.d.live(a)) { if !seen.insert(q) { pt.rect_filled(board.square(q), 2.0, DANGER.gamma_multiply(0.45)); } }
        if let Some(e) = going {
            let r = board.square((e[0], e[1])).union(board.square((e[0] + e[2] - 1, e[1] + e[3] - 1)));
            pt.with_clip_rect(rect.expand(2.0)).rect(r, 4.0, ACCENT.gamma_multiply(0.2), Stroke::new(2.0, ACCENT), StrokeKind::Inside);
        }
        side(ui, "Front");
    }
    fn title(&self, i: usize) -> String {
        let w = &self.d.areas[i].what;
        match w {
            What::Bin(b) if !b.label.trim().is_empty() => b.label.trim().into(),
            What::Long(l) => if l.pliers { "Pliers" } else { "Screwdrivers" }.into(),
            What::Bits(b) => ["Bits", "Drills", "Hex keys"][b.kind].into(),
            What::Traced(t) if t.tools.len() == 1 && !t.tools[0].name.trim().is_empty() => t.tools[0].name.trim().into(),
            What::Sockets(s) => format!("Sockets {}", sizes::DRIVES[s.drive]),
            _ => w.name().into(),
        }
    }

    // ------------------------------------------------- what an area holds ---
    fn contents(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let Some(i) = self.sel.filter(|i| *i < self.d.areas.len()) else { return };
        let cells = self.d.whole(&self.d.areas[i]);
        let e = ends(&cells);
        let room = self.d.room(e);
        let news = self.news(i).cloned();
        let len = self.len();
        ui.horizontal(|ui| {
            head(ui, "What goes here");
            ui.with_layout(Flow::right_to_left(Align::Center), |ui| if ui.add(quiet("Delete area")).clicked() { self.remove(i); });
        });
        if self.sel.is_none() { return; }
        let pieces = match news.as_ref().map(|n| n.1) { Some(n) if n > 1 => format!(" · {n} pieces"), _ => String::new() };
        if !cells.is_empty() { note(ui, format!("{} × {}{}{pieces}", self.d.show(if self.d.inches { room.w } else { room.w.round() }), self.d.long(if self.d.inches { room.d } else { room.d.round() }), if is_rect(&cells) { "" } else { " overall" }), MUTED); }
        let mut kind = self.d.areas[i].what.kind();
        ui.add_space(4.0);
        egui::ComboBox::from_id_salt("kind").selected_text(What::NAMES[kind]).width(ui.available_width()).show_ui(ui, |ui| {
            for (k, n) in What::NAMES.iter().enumerate() { ui.selectable_value(&mut kind, k, *n); }
        }).response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, "What goes here"));
        if kind != self.d.areas[i].what.kind() { self.settle(); self.d.areas[i].what = What::new(kind); }
        if let Some(w) = news.and_then(|n| n.0) {
            ui.add_space(4.0);
            egui::Frame::new().fill(DANGER_BG).stroke(Stroke::new(1.0, DANGER_LINE)).corner_radius(8).inner_margin(9).show(ui, |ui| { ui.set_width(ui.available_width()); note(ui, w, DANGER); });
        }
        let (mut ask, mut snap, mut add) = (false, false, None);
        let ground = Drawer { areas: vec![], ..self.d.clone() };
        ui.push_id(("area", i, kind), |ui| match &mut self.d.areas[i].what {
            What::Bin(b) => {
                ui.add_space(5.0);
                let l = head(ui, "Label");
                let many = b.across * b.deep > 1;
                ui.add(egui::TextEdit::singleline(&mut b.label).hint_text(if many { "M3, M4, M5" } else { "No label" }).char_limit(200).margin(vec2(10.0, 6.0)).desired_width(f32::INFINITY)).labelled_by(l.id);
                if many { note(ui, "One for each compartment with commas between, back row first.", MUTED); }
                if is_rect(&cells) {
                    let (mut a, mut c) = (b.across as f64, b.deep as f64);
                    number(ui, "Compartments across", &mut a, 1.0..=12.0, 1.0, Unit::Count);
                    number(ui, "Compartments front to back", &mut c, 1.0..=12.0, 1.0, Unit::Count);
                    (b.across, b.deep) = (a as i64, c as i64);
                } else { note(ui, "Dividers need a rectangle.", MUTED); }
                toggle(ui, "Scoop", "A curved front, so small parts slide out", &mut b.scoop);
            }
            What::Sockets(s) => {
                let mut new = choose(ui, "Drive, inch", &mut s.drive, &[(0, "1/4"), (1, "3/8"), (2, "1/2")]);
                new |= choose(ui, "", &mut s.inch, &[(false, "Metric"), (true, "Inch sizes")]);
                let all = names(sizes::sockets(s.drive, s.inch));
                if new { s.sizes = all.clone(); }
                pick(ui, &all, &mut s.sizes);
                toggle(ui, "Deep sockets", "", &mut s.deep);
                toggle(ui, "Lay them down", "In troughs instead of on posts, for a shallow drawer", &mut s.lying);
                number(ui, "Space between", &mut s.room, 0.0..=20.0, 0.5, len);
            }
            What::Wrenches(w) => {
                let new = choose(ui, "Combination wrenches", &mut w.inch, &[(false, "Metric"), (true, "Inch sizes")]);
                let all = names(sizes::wrenches(w.inch));
                if new { w.sizes = all.clone(); }
                pick(ui, &all, &mut w.sizes);
                toggle(ui, "Lay them flat", "In channels instead of on edge, for a shallow drawer", &mut w.flat);
                note(ui, "Places are cut for typical wrenches. Brands differ, so check your biggest one.", MUTED);
            }
            What::Long(l) => {
                let mut pliers = l.pliers;
                if choose(ui, "", &mut pliers, &[(false, "Screwdrivers"), (true, "Pliers")]) { *l = Long::start(pliers); }
                let mut n = l.count as f64;
                number(ui, "How many", &mut n, 1.0..=40.0, 1.0, Unit::Count);
                l.count = n as usize;
                number(ui, "Longest one", &mut l.length, 60.0..=500.0, 1.0, len);
                number(ui, if pliers { "Width across both handles" } else { "Handle width" }, &mut l.width, 8.0..=120.0, 1.0, len);
                if pliers {
                    number(ui, "Thickness", &mut l.thick, 2.0..=40.0, 0.5, len);
                    toggle(ui, "Lay them flat", "Instead of on edge, for a shallow drawer", &mut l.flat);
                }
            }
            What::Bits(b) => {
                let mut new = choose(ui, "", &mut b.kind, &[(0, "1/4\" bits"), (1, "Drills"), (2, "Hex keys")]);
                if b.kind == 0 {
                    let mut n = b.count as f64;
                    number(ui, "How many", &mut n, 1.0..=400.0, 1.0, Unit::Count);
                    b.count = n as usize;
                } else {
                    new |= choose(ui, "", &mut b.inch, &[(false, "Metric"), (true, "Inch sizes")]);
                    let all = Bits::all(b.kind, b.inch);
                    if new { b.sizes = all.clone(); }
                    pick(ui, &all, &mut b.sizes);
                    if b.kind == 1 { toggle(ui, "Lay them down", "In troughs instead of standing in holes", &mut b.lying); }
                }
            }
            What::Traced(t) => {
                let mut gone = None;
                let before = t.clone();
                for (k, s) in t.tools.iter_mut().enumerate() {
                    let was = s.clone();
                    ui.push_id(("tool", k), |ui| match tool_row(ui, &mut s.shape, &mut s.turn, self.tool == Some(k), self.editor.is_some(), len, &mut self.hole) {
                        Row::Gone => gone = Some(k),
                        Row::Open => { self.tool = if self.tool == Some(k) { None } else { Some(k) }; (self.hole, self.editor) = (None, None); }
                        Row::Outline => if self.editor.is_none() { self.editor = Some(Editor::new((i, k))); },
                        Row::Nothing => {}
                    });
                    if s.shape != was.shape { self.library.follow(&was, s); }
                }
                // Turning one tool, or taking it out, leaves the others where they are.
                if !t.fit && !cells.is_empty() && (gone.is_some() || t.tools.iter().zip(&before.tools).any(|(a, b)| a.turn != b.turn)) {
                    let mut was = before;
                    was.freeze(&ground, e);
                    for (s, w) in t.tools.iter_mut().zip(was.tools) { s.at = w.at; }
                }
                if let Some(k) = gone { t.tools.remove(k); (self.tool, self.hole, self.editor) = (None, None, None); }
                if !t.tools.is_empty() {
                    ui.add_space(6.0);
                    let on = self.arrange.is_some();
                    if ui.add_enabled(!on && self.editor.is_none(), primary(if on { "Arranging the tools" } else { "Arrange tools" })).on_hover_text("Move and turn them, seen from above").clicked() { self.arrange = Some(Arrange::new(i)); }
                    if toggle(ui, "Fit area to tools", "The area sizes itself to them. Turn this off to keep its size and move tools by hand.", &mut t.fit) {
                        if t.fit { for s in &mut t.tools { s.at = None; } }
                    }
                    let mut deep = t.deep * 100.0;
                    number(ui, "Pocket depth, % of the tool's thickness", &mut deep, 20.0..=100.0, 5.0, Unit::Count);
                    t.deep = (deep / 100.0).clamp(0.2, 1.0);
                    if t.tools.iter().any(|s| s.holes()) { toggle(ui, "Posts in holes", "Leave posts standing in rings and slots instead of filling them in", &mut t.posts); }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    head(ui, "Your tools");
                    ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled(!self.reading, egui::Button::new("From a photo…")).on_hover_text("Tools laid on a sheet of paper or an index card").clicked() { snap = true; }
                        if ui.add(quiet("Add SVG…")).on_hover_text("A real-size outline, such as Tracefinity's SVG download").clicked() { ask = true; }
                    });
                });
                if self.library.is_empty() { note(ui, "None yet. Take a photo of your tools on Letter paper or an index card, then add it here or drop it on the window. SVG outlines work too.", MUTED); }
                if t.tools.is_empty() && cells.len() == 1 { note(ui, "This square will grow to fit the tool you add. For a tray to arrange yourself, make a bigger area.", MUTED); }
                let mut delete = None;
                for (k, s) in self.library.iter().enumerate() {
                    ui.push_id(("kept", k), |ui| ui.horizontal(|ui| {
                        thumb(ui, s, ACCENT);
                        named(ui, s, len);
                        ui.with_layout(Flow::right_to_left(Align::Center), |ui| {
                            let sure = self.doomed == Some(k);
                            if ui.add(quiet(if sure { "Delete it" } else { "Delete" })).on_hover_text(if sure { "Click again to delete it from your tools for good" } else { "Out of your tools. Drawers that use it keep it." }).clicked() { if sure { delete = Some(k); } else { self.doomed = Some(k); } }
                            if ui.add(quiet("Add")).on_hover_text("Put it in this area").clicked() { add = Some(s.clone()); }
                        });
                    }));
                }
                if let Some(k) = delete { self.doomed = None; if let Err(e) = self.library.remove(k) { self.error = Some(format!("That tool could not be deleted: {e}")); } }
            }
        });
        if let Some(s) = add { self.doomed = None; self.put(i, vec![s]); }
        if ask { self.open_tools(frame); }
        if snap { self.ask_photo(frame); }
    }

    fn open_tools(&mut self, frame: &eframe::Frame) {
        let ask = rfd::FileDialog::new().set_parent(frame).add_filter("SVG outline", &["svg"]);
        self.worker.tools(move || ask.pick_files().unwrap_or_default());
    }
    fn ask_photo(&mut self, frame: &eframe::Frame) {
        let ask = rfd::FileDialog::new().set_parent(frame).add_filter("Photo", &PHOTOS);
        self.reading = true;
        self.worker.photo(move || ask.pick_file());
    }
    pub fn open_photo(&mut self, path: PathBuf) { self.reading = true; self.worker.photo(move || Some(path)); }
    /// The photo, in place of the 3D view. False if there is none.
    fn tracing(&mut self, ui: &mut Ui, frame: &eframe::Frame) -> bool {
        let Some(mut p) = self.photo.take() else { return false };
        let out = p.show(ui, &self.worker, &mut self.sharper, self.d.inches);
        self.sheet = p.sheet;
        match out {
            Out::Stay => self.photo = Some(p),
            Out::Another => { self.photo = Some(p); self.ask_photo(frame); }
            Out::Close => self.dirty = true,
            Out::Add(new) => { self.take(new); self.dirty = true; }
        }
        true
    }
    pub fn open_tool(&mut self, path: PathBuf) { self.worker.tools(move || vec![path]); }

    // -------------------------------------------------------- the stage ---
    /// Hands the viewer the pieces, the tools and the drawer's floor.
    fn load_view(&mut self) {
        let Some(p) = &self.shown else { return };
        let (w, d) = (p.of.w as f32, p.of.d as f32);
        let corners = [[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]];
        let floor: Vec<[f32; 6]> = [0, 1, 2, 0, 2, 3].map(|i| [corners[i][0], corners[i][1], -0.6, 0.0, 0.0, 1.0]).to_vec();
        let mut all = vec![Shown { name: "", data: &floor, min: [0.0, 0.0, -0.6], max: [w, d, 0.0], colour: [0.80, 0.79, 0.77] }];
        for x in &p.drawn {
            let on = self.sel == Some(x.area);
            let k = p.of.areas[x.area].what.kind();
            if !x.piece.data.is_empty() { all.push(Shown { name: "", data: &x.piece.data, min: x.piece.min, max: x.piece.max, colour: if on { [0.88, 0.70, 0.30] } else { shade(k, 1.0) } }); }
            if self.tools && !x.tools.data.is_empty() { all.push(Shown { name: "", data: &x.tools.data, min: x.tools.min, max: x.tools.max, colour: [0.70, 0.72, 0.75] }); }
        }
        self.viewer.set(&all);
    }
    /// The outline editor, in place of the 3D view. False if nothing is being edited.
    fn outline(&mut self, ui: &mut Ui) -> bool {
        let Some(mut e) = self.editor.take() else { return false };
        let loose = self.d.loose;
        if self.sel != Some(e.of.0) || self.tool != Some(e.of.1) { return false; }
        let Some(What::Traced(t)) = self.d.areas.get_mut(e.of.0).map(|a| &mut a.what) else { return false };
        let posts = t.posts;
        let Some(s) = t.tools.get_mut(e.of.1) else { return false };
        let was = s.clone();
        let rect = ui.max_rect();
        let pocket = crate::traced::pocket(s, posts, loose).to_polygons();
        e.show(ui, rect, s, &mut self.hole, &pocket, self.d.inches);
        let mut s = s.clone();
        let inner = rect.shrink(16.0);
        let size = ui.data(|d| d.get_temp::<egui::Vec2>(egui::Id::unique(("card", "outline")))).unwrap_or(vec2(560.0, 46.0));
        let mut done = ui.input(|i| i.key_pressed(egui::Key::Escape));
        self.card(ui, "outline", Rect::from_min_size(pos2(inner.center().x - size.x / 2.0, inner.bottom() - size.y), size), |me, ui| {
            match e.buttons(ui, &mut s, !me.undo.is_empty() || me.changed.is_some()) {
                Press::Undo => { me.undo(); s = was.clone(); e.picked.clear(); }
                Press::Done => done = true,
                Press::Nothing => {}
            }
        });
        // Undo has put its own outline in; anything else is this one's.
        if let Some(What::Traced(t)) = self.d.areas.get_mut(e.of.0).map(|a| &mut a.what) {
            if let Some(now) = t.tools.get_mut(e.of.1) { if s != was { self.library.follow(&was, &s); *now = s; } }
        }
        if done { self.hole = None; self.dirty = true; } else { self.editor = Some(e); }
        true
    }
    /// The area from above, in place of the 3D view. False if nothing is being arranged.
    fn arranging(&mut self, ui: &mut Ui) -> bool {
        let Some(mut v) = self.arrange.take() else { return false };
        let i = v.of;
        if self.sel != Some(i) { self.dirty = true; return false; }
        let ground = Drawer { areas: vec![], ..self.d.clone() };
        let Some(a) = self.d.areas.get(i) else { return false };
        let cells = self.d.whole(a);
        let What::Traced(t) = &a.what else { return false };
        // Nothing to show, or part way through something the panel is about to explain.
        if t.tools.is_empty() || !is_rect(&cells) || t.tools.iter().any(|s| s.plan().is_empty()) { self.dirty = true; return false; }
        let mut t: Traced = t.clone();
        let (e, was, rect) = (ends(&cells), t.clone(), ui.max_rect());
        let had = self.tool;
        v.show(ui, rect, &ground, e, &mut t, &mut self.tool);
        if self.tool != had { self.hole = None; }
        let inner = rect.shrink(16.0);
        let size = ui.data(|d| d.get_temp::<egui::Vec2>(egui::Id::unique(("card", "arrange")))).unwrap_or(vec2(620.0, 46.0));
        let mut done = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let mut back = false;
        self.card(ui, "arrange", Rect::from_min_size(pos2(inner.center().x - size.x / 2.0, inner.bottom() - size.y), size), |me, ui| {
            match v.buttons(ui, &ground, e, &mut t, me.tool, !me.undo.is_empty() || me.changed.is_some()) {
                Press::Undo => back = true,
                Press::Done => done = true,
                Press::Nothing => {}
            }
        });
        if back { self.undo(); } else if t != was { self.d.areas[i].what = What::Traced(t); }
        if done { self.dirty = true; } else { self.arrange = Some(v); }
        true
    }
    fn stage(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        if self.tracing(ui, frame) || self.outline(ui) || self.arranging(ui) { return; }
        let rect = ui.max_rect();
        backdrop(ui, rect);
        let r = ui.interact(rect, ui.scope_id().with("view"), Sense::click_and_drag());
        r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "3D preview of the drawer. Drag to rotate, scroll to zoom, right-drag to pan."));
        let r = r.on_hover_cursor(egui::CursorIcon::Grab);
        let key = (self.sel, self.tools);
        let id = egui::Id::unique("in view");
        if self.dirty || ui.data(|x| x.get_temp::<(Option<usize>, bool)>(id)) != Some(key) {
            self.dirty = false;
            ui.data_mut(|x| x.insert_temp(id, key));
            self.load_view();
        }
        if r.dragged() {
            ui.set_cursor_icon(egui::CursorIcon::Grabbing);
            let pan = !r.dragged_by(egui::PointerButton::Primary) || ui.input(|i| i.modifiers.shift);
            if pan { self.viewer.pan(r.drag_delta(), rect.height()); } else { self.viewer.turn(r.drag_delta()); }
        }
        if r.double_clicked() { self.viewer.fit(); }
        if r.contains_pointer() {
            let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            if wheel != 0.0 || pinch != 1.0 { self.viewer.zoom((-wheel * 0.0024).exp() / pinch); }
        }
        let ppp = ui.pixels_per_point();
        let px = [(rect.width() * ppp).round() as u32, (rect.height() * ppp).round() as u32];
        if let Some(id) = self.viewer.draw(px) {
            ui.painter().image(id, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        } else if !self.viewer.works() {
            centred(ui, rect.center(), "The 3D preview is off: this PC's graphics could not be started. Downloads still work.", 13.5, MUTED);
        }

        // Status, top right
        let inner = rect.shrink(16.0);
        let mut y = inner.top();
        let busy = self.busy > 0 && self.sent_at.elapsed() > Duration::from_millis(150);
        if self.busy > 0 { ui.request_repaint_after(Duration::from_millis(80)); }
        let status = if self.saving { "Saving…".to_string() } else if busy { "Rendering…".into() } else { self.status.clone() };
        for (t, gap) in [(status.as_str(), 24.0), ("Drag to rotate", 17.0), ("Right-drag to pan · scroll to zoom", 17.0)] {
            let g = line(ui, t, look::font(12.0), MUTED, 260.0);
            let at = pos2(inner.right() - g.size().x, y + 5.0);
            if gap > 20.0 {
                ui.interact(Rect::from_min_size(at, g.size().max(vec2(1.0, 1.0))), ui.scope_id().with("status"), Sense::hover()).widget_info(|| WidgetInfo::labeled(Role::Label, true, t));
                if busy || self.saving { egui::Spinner::new().color(ACCENT).paint_at(ui, Rect::from_center_size(at + vec2(-14.0, g.size().y / 2.0), vec2(13.0, 13.0))); }
            }
            ui.painter().galley(at, g, MUTED);
            y += gap;
        }
        // Facts, top left
        let (left, right) = (inner.left(), inner.right() - 220.0);
        let mut at = inner.min;
        if let Some(p) = &self.shown {
            let n = p.drawn.len();
            let text = if n == p.different { format!("{n}") } else { format!("{n}, {} different", p.different) };
            at = chip(ui, at, "Pieces", &text, false, right, left);
            let free = block([0, 0, p.of.cols(), p.of.rows()]).filter(|q| p.of.owner(*q).is_none()).count();
            if free > 0 { at = chip(ui, at, "Empty", &format!("{free} square{}", if free == 1 { "" } else { "s" }), false, right, left); }
            if p.magnets > 0 { at = chip(ui, at, "Magnets", &p.magnets.to_string(), false, right, left); }
            let wrong = p.areas.iter().filter(|a| a.0.is_some()).count();
            if wrong > 0 { at = chip(ui, at, "Check", &format!("{wrong} area{} marked with !", if wrong == 1 { "" } else { "s" }), true, right, left); }
        }
        if let Some(e) = &self.error {
            let area = Rect::from_min_size(pos2(left, at.y + if at.x > left { 39.0 } else { 0.0 }), vec2(inner.width().min(560.0), 200.0));
            ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                egui::Frame::new().fill(DANGER_BG).stroke(Stroke::new(1.0, DANGER_LINE)).corner_radius(10).inner_margin(12).show(ui, |ui| ui.add(egui::Label::new(RichText::new(e).size(13.0).color(DANGER)).wrap()));
            });
        }

        let known = |ui: &Ui, n: &str| ui.data(|d| d.get_temp::<egui::Vec2>(egui::Id::unique(("card", n)))).unwrap_or(vec2(300.0, 46.0));
        let (a, b) = (known(ui, "view"), known(ui, "files"));
        let up = if a.x + b.x + 12.0 > inner.width() { b.y + 8.0 } else { 0.0 };
        self.card(ui, "view", Rect::from_min_size(pos2(inner.left(), inner.bottom() - up - a.y), a), |me, ui| {
            note(ui, "Show tools", MUTED);
            switch(ui, &mut me.tools, "Show tools");
            if ui.add(quiet("From above")).clicked() { (me.viewer.theta, me.viewer.phi) = (270f32.to_radians(), 1.5); me.viewer.fit(); }
            if ui.add(quiet("Fit view")).clicked() { me.viewer.fit(); }
        });
        self.card(ui, "files", Rect::from_min_size(pos2(inner.right() - b.x, inner.bottom() - b.y), b), |me, ui| {
            note(ui, "Download", MUTED);
            if let Some(i) = me.sel {
                if ui.add_enabled(!me.saving, egui::Button::new("This area")).on_hover_text("One STL, or a zip if it takes more than one").clicked() { me.save(Which::Area(i), frame); }
            }
            if ui.add_enabled(!me.saving && !me.d.areas.is_empty(), primary("All pieces (.zip)")).on_hover_text("Every STL with a print list").clicked() { me.save(Which::All, frame); }
        });
    }
    fn card(&mut self, ui: &mut Ui, name: &str, rect: Rect, add: impl FnOnce(&mut Self, &mut Ui)) {
        let r = ui.scope_builder(UiBuilder::new().id_salt(name).max_rect(Rect::from_min_size(rect.min, vec2(2000.0, 200.0))).layout(Flow::left_to_right(Align::Min)), |ui| {
            egui::Frame::new().fill(Color32::from_white_alpha(235)).stroke(Stroke::new(1.0, Color32::from_black_alpha(15))).corner_radius(12)
                .shadow(egui::Shadow { offset: [0, 2], blur: 12, spread: 0, color: Color32::from_black_alpha(18) }).inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 7.0; add(self, ui) })).response.rect
        }).inner;
        let key = egui::Id::unique(("card", name));
        if ui.data(|d| d.get_temp::<egui::Vec2>(key)) != Some(r.size()) {
            ui.data_mut(|d| d.insert_temp(key, r.size()));
            ui.request_repaint();
        }
    }
    fn save(&mut self, which: Which, frame: &eframe::Frame) {
        self.saving = true;
        self.error = None;
        let to = self.save_to.clone();
        let ask = rfd::FileDialog::new().set_parent(frame);
        self.worker.save(self.d.clone(), which, move |name| match to {
            Some(dir) => Some(dir.join(name)),
            None => {
                let ext = name.rsplit('.').next().unwrap_or("").to_string();
                ask.set_file_name(name).add_filter(match ext.as_str() { "stl" => "STL model", "zip" => "Zip file", _ => "Drawer layout" }, &[ext]).save_file()
            }
        });
    }
    fn open_file(&mut self, frame: &eframe::Frame) {
        let ask = rfd::FileDialog::new().set_parent(frame).add_filter("Drawer layout", &["json"]);
        self.worker.open(move || ask.pick_file());
    }
    pub fn open_path(&mut self, path: PathBuf) { self.worker.open(move || Some(path)); }
    fn licence_window(&mut self, ctx: &egui::Context) {
        let mut open = self.licences;
        egui::Window::new("Licences").open(&mut open).collapsible(false).default_size([640.0, 520.0]).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            let lines: Vec<&str> = LICENCES.lines().collect();
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 16.0, lines.len(), |ui, rows| {
                for l in &lines[rows] { ui.add(egui::Label::new(RichText::new(if l.is_empty() { " " } else { *l }).size(12.0)).truncate()); }
            });
        });
        self.licences = open;
    }
}
impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.hear(&ctx);
        // A layout dropped on the window is opened.
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()).filter(|p| p.is_file())) {
            let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if PHOTOS.contains(&ext.as_str()) { self.open_photo(p); } else if ext == "svg" { self.open_tool(p); } else { self.open_path(p); }
        }
        let typing = ctx.egui_wants_keyboard_input();
        if !typing && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) { if let Some(p) = &mut self.photo { p.undo(); } else { self.undo(); } }
        if let (false, Some(i), true) = (typing || self.editor.is_some() || self.photo.is_some() || self.arrange.is_some(), self.sel, ctx.input(|i| i.key_pressed(egui::Key::Delete))) { if i < self.d.areas.len() { self.remove(i); } }
        let w = (ui.max_rect().width() * 0.3).clamp(370.0, 460.0);
        egui::Panel::left("options").exact_size(w).resizable(false).frame(egui::Frame::new().fill(PANEL)).show(ui, |ui| self.panel(ui, frame));
        egui::CentralPanel::no_frame().show(ui, |ui| self.stage(ui, frame));
        self.licence_window(&ctx);
        self.keep_up(&ctx);
    }
    fn on_exit(&mut self) {
        self.keep();
        // A download must not run on without the app.
        if let Some(f) = &self.sharper.fetch { f.stop.store(true, std::sync::atomic::Ordering::Relaxed); std::thread::sleep(Duration::from_millis(400)); }
    }
}
pub fn icon() -> egui::IconData {
    let i = image::load_from_memory(include_bytes!("../assets/icon.png")).expect("built-in icon").into_rgba8();
    egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
}
