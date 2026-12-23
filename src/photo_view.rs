//! From a photo to outlines: the paper's corners first, then the tools found on it.
use crate::app::{head, number, Unit};
use crate::library::{join, Place, Shape, LONGEST};
use crate::outline_view::{Editor, Press};
use crate::photo::{MARGIN, SHEETS};
use crate::sharper::{self, Fetch};
use crate::worker::{Loaded, Outlines, Worker};
use case_studio::{look::*, solid::{FillRule, V2, X}};
use eframe::egui::{self, pos2, vec2, Align, Color32, CursorIcon, Key, Layout, PointerButton, Pos2, Rect, RichText, Role, Sense, Stroke, StrokeKind, TextureHandle, Ui, UiBuilder, WidgetInfo};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;

const ON: Color32 = Color32::from_rgb(0xe0, 0x2a, 0x8c);
const OFF: Color32 = Color32::from_rgb(0x8a, 0x8a, 0x8a);
const SIDE: f32 = 340.0;

/// The bigger network, if there is one to use.
#[derive(Default)]
pub struct Sharper { pub folder: Option<PathBuf>, pub have: bool, pub on: bool, pub fetch: Option<Fetch>, pub wrong: Option<String> }
/// One outline found on the paper.
pub struct Cut {
    pub on: bool,
    pub shape: Shape,
    /// Where on the paper it lies.
    place: Place,
    /// The length that was measured, if one was typed.
    pub long: Option<f64>,
    unsure: bool,
    edge: bool,
}
pub struct PhotoView {
    photo: Box<Loaded>,
    pic: Option<TextureHandle>,
    /// The paper's corners, in the photo's pixels.
    pub corners: [V2; 4],
    pub sheet: usize,
    hold: Option<usize>,
    rect: Rect,
    /// Which tracing is under way.
    waiting: Option<u64>,
    flat: Option<(TextureHandle, V2)>,
    pub cuts: Vec<Cut>,
    pub editor: Option<Editor>,
    hole: Option<usize>,
    steps: Vec<Shape>,
    was: Option<Shape>,
    pub wrong: Option<String>,
}
#[derive(PartialEq)]
pub enum Out { Stay, Close, Another, Add(Vec<Shape>) }

fn inside(l: &[V2], p: V2) -> bool {
    (0..l.len()).filter(|i| { let (a, b) = (l[*i], l[(i + 1) % l.len()]); (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] }).count() % 2 == 1
}
impl PhotoView {
    pub fn new(photo: Box<Loaded>, sheet: usize) -> Self {
        let (w, h) = (photo.img.width() as f64, photo.img.height() as f64);
        let corners = photo.corners.unwrap_or([[0.15, 0.15], [0.85, 0.15], [0.85, 0.85], [0.15, 0.85]].map(|p| [p[0] * w, p[1] * h]));
        PhotoView { photo, pic: None, corners, sheet, hold: None, rect: Rect::ZERO, waiting: None, flat: None, cuts: vec![], editor: None, hole: None, steps: vec![], was: None, wrong: None }
    }
    pub fn tracing(&self) -> bool { self.waiting.is_some() }
    /// What came of tracing. An answer to an older question is dropped.
    pub fn take(&mut self, ctx: &egui::Context, id: u64, r: Result<Box<Outlines>, String>) {
        if self.waiting != Some(id) { return; }
        self.waiting = None;
        match r {
            Err(e) => self.wrong = Some(e),
            Ok(o) => {
                self.wrong = None;
                self.cuts = o.found.iter().filter_map(|f| {
                    let (shape, place) = Shape::placed("", &X::from_polygons_with_fill_rule(&f.loops, FillRule::EvenOdd))?;
                    let edge = f.loops.iter().flatten().any(|p| (0..2).any(|k| p[k] < 1.0 || p[k] > o.paper[k] - 1.0));
                    Some(Cut { on: true, shape, place, long: None, unsure: f.unsure, edge })
                }).collect();
                if self.cuts.is_empty() { self.wrong = Some("No tools were found. Check that the corners are on the paper, and that the tools stand out from it.".into()); }
                else { self.flat = Some((ctx.load_texture("sheet", o.view, egui::TextureOptions::LINEAR), o.paper)); }
            }
        }
    }
    /// The photo on screen, kept in shape.
    fn frame(&self) -> (Rect, f32) {
        let (w, h) = (self.photo.img.width() as f32, self.photo.img.height() as f32);
        let k = ((self.rect.width() - 48.0) / w).min((self.rect.height() - 48.0) / h).max(0.01);
        (Rect::from_center_size(self.rect.center(), vec2(w, h) * k), k)
    }
    /// A place in the photo, on screen.
    pub fn screen(&self, p: V2) -> Pos2 { let (r, k) = self.frame(); r.min + vec2(p[0] as f32, p[1] as f32) * k }
    /// The straightened sheet on screen, with a little round it.
    fn table(&self) -> (Rect, f32) {
        let s = self.flat.as_ref().map_or([1.0; 2], |f| f.1).map(|v| v as f32 + 16.0);
        let k = ((self.rect.width() - 32.0) / s[0]).min((self.rect.height() - 32.0) / s[1]).max(0.01);
        (Rect::from_center_size(self.rect.center(), vec2(s[0], s[1]) * k), k)
    }
    /// A place on the sheet, on screen: mm from its bottom left.
    pub fn on_sheet(&self, p: V2) -> Pos2 {
        let (r, k) = self.table();
        r.min + vec2(p[0] as f32 + 8.0, (self.flat.as_ref().map_or(1.0, |f| f.1[1]) - p[1]) as f32 + 8.0) * k
    }
    /// The middle of a tool on screen.
    pub fn at(&self, i: usize) -> Pos2 { self.on_sheet(self.cuts[i].place.back([0.0; 2])) }

    pub fn show(&mut self, ui: &mut Ui, worker: &Worker, sharp: &mut Sharper, inches: bool) -> Out {
        let all = ui.max_rect();
        let side = Rect::from_min_max(pos2(all.right() - SIDE, all.top()), all.max);
        self.rect = Rect::from_min_max(all.min, pos2(side.left(), all.bottom()));
        ui.painter().rect_filled(self.rect, 0.0, Color32::from_rgb(0x3b, 0x3d, 0x3c));
        let mut out = Out::Stay;
        ui.painter().rect_filled(side, 0.0, PANEL);
        ui.scope_builder(UiBuilder::new().id_salt("photo side").max_rect(side.shrink2(vec2(16.0, 14.0))), |ui| {
            if self.editor.is_some() { self.fixing(ui); }
            else if self.flat.is_some() { out = self.list(ui, inches); }
            else { out = self.paper(ui, worker, sharp); }
        });
        ui.scope_builder(UiBuilder::new().id_salt("photo").max_rect(self.rect), |ui| {
            if self.editor.is_some() { self.edit(ui, inches); }
            else if self.flat.is_some() { self.sheet_view(ui); }
            else { self.corner_view(ui); }
        });
        out
    }
    fn say(&self, ui: &mut Ui) {
        if let Some(e) = &self.wrong { ui.add_space(6.0); egui::Frame::new().fill(DANGER_BG).stroke(Stroke::new(1.0, DANGER_LINE)).corner_radius(8).inner_margin(10).show(ui, |ui| note(ui, e.clone(), DANGER)); }
    }

    // ---------------------------------------------------------- the paper ---
    fn paper(&mut self, ui: &mut Ui, worker: &Worker, sharp: &mut Sharper) -> Out {
        let mut out = Out::Stay;
        let busy = self.tracing();
        ui.label(RichText::new("1. Find the paper").font(bold(17.0)));
        ui.add_space(6.0);
        let l = head(ui, "The tools are lying on");
        ui.add_enabled_ui(!busy, |ui| egui::ComboBox::from_id_salt("sheet").width(ui.available_width()).selected_text(SHEETS[self.sheet].0).show_ui(ui, |ui| {
            for (i, s) in SHEETS.iter().enumerate() { ui.selectable_value(&mut self.sheet, i, s.0); }
        }).response.labelled_by(l.id));
        note(ui, "This sets the size of everything, so it has to be right.", MUTED);
        ui.add_space(8.0);
        let found = self.photo.corners.is_some();
        note(ui, if found { "The paper was found. Check that each circle is on a corner of it, and drag any that are off." } else { "The paper was not found. Drag the four circles onto its corners." }, if found { INK } else { DANGER });
        ui.add_space(8.0);
        self.sharper(ui, sharp, worker);
        self.say(ui);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, primary("Trace the tools")).clicked() {
                self.wrong = None;
                self.hold = None;
                let big = if sharp.on && sharp.have { sharp.folder.as_deref().map(sharper::file) } else { None };
                self.waiting = Some(worker.trace(self.photo.img.clone(), self.corners, SHEETS[self.sheet].1, big));
            }
            if busy { ui.spinner(); note(ui, if sharp.on && sharp.have { "Tracing, up to 20 seconds…" } else { "Tracing…" }, MUTED); }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, quiet("Another photo…")).clicked() { out = Out::Another; }
            if ui.add(quiet("Cancel")).clicked() { out = Out::Close; }
        });
        ui.add_space(14.0);
        head(ui, "For a good outline");
        for t in ["Hold the camera straight above, about 2 feet (60 cm) up or more.", "Lay the tools flat with space between them, wholly on the paper.", "Use soft, even light. Hard shadows get traced with the tool.", "Keep all four corners of the paper in the photo."] { note(ui, format!("•  {t}"), MUTED); }
        ui.add_space(8.0);
        note(ui, "Photos stay on this PC.", MUTED);
        out
    }
    fn sharper(&mut self, ui: &mut Ui, s: &mut Sharper, worker: &Worker) {
        let Some(folder) = s.folder.clone() else { return };
        if s.have {
            ui.horizontal(|ui| {
                head(ui, "Sharper tracing");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| switch(ui, &mut s.on, "Sharper tracing"));
            });
            note(ui, "Slower, and better with chrome and shadows.", MUTED);
        } else if let Some(f) = &s.fetch {
            let k = f.got.load(Relaxed) as f32 / sharper::SIZE as f32;
            head(ui, "Getting sharper tracing");
            ui.add(egui::ProgressBar::new(k).text(format!("{:.0} of {:.0} MB", k * sharper::SIZE as f32 / 1e6, sharper::SIZE as f32 / 1e6)));
            if ui.add(quiet("Stop")).clicked() { f.stop.store(true, Relaxed); }
            ui.request_repaint_after(std::time::Duration::from_millis(200));
        } else {
            head(ui, "Sharper tracing");
            note(ui, "A larger model that does better with chrome and shadows. It is downloaded once from GitHub, then works offline.", MUTED);
            if ui.button("Download it (179 MB)").clicked() {
                let f = Fetch::default();
                (s.wrong, s.fetch) = (None, Some(f.clone()));
                worker.sharper(folder, f);
            }
        }
        if let Some(e) = &s.wrong { note(ui, e.clone(), DANGER); }
    }
    fn corner_view(&mut self, ui: &mut Ui) {
        let (area, k) = self.frame();
        let pic = self.pic.get_or_insert_with(|| ui.ctx().load_texture("photo", self.photo.view.clone(), egui::TextureOptions::LINEAR)).id();
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(pic, area, whole, Color32::WHITE);
        let r = ui.interact(self.rect, ui.scope_id().with("corners"), if self.tracing() { Sense::hover() } else { Sense::click_and_drag() });
        r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "The photo. Drag the circles onto the paper's corners."));
        let near = |me: &Self, p: Pos2| (0..4).map(|i| (me.screen(me.corners[i]).distance(p), i)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|n| n.0 < 32.0).map(|n| n.1);
        if r.drag_started_by(PointerButton::Primary) { self.hold = ui.input(|i| i.pointer.press_origin()).and_then(|p| near(self, p)); }
        if let (Some(i), true) = (self.hold, r.dragged()) {
            // Moved by as much as the pointer, so that picking it up does not shift it.
            let d = r.drag_delta() / k;
            let most = [self.photo.img.width() as f64, self.photo.img.height() as f64];
            for (n, by) in [d.x, d.y].into_iter().enumerate() { self.corners[i][n] = (self.corners[i][n] + by as f64).clamp(0.0, most[n]); }
        }
        if r.drag_stopped() { self.hold = None; }
        if self.hold.is_some() || r.hover_pos().and_then(|p| near(self, p)).is_some() { ui.set_cursor_icon(CursorIcon::Grab); }
        let p = ui.painter().with_clip_rect(self.rect);
        let q = self.corners.map(|c| self.screen(c));
        p.add(egui::Shape::closed_line(q.to_vec(), Stroke::new(1.5, ON)));
        for c in q { p.circle_stroke(c, 9.0, Stroke::new(4.0, Color32::from_black_alpha(90))); p.circle_stroke(c, 9.0, Stroke::new(2.0, Color32::WHITE)); p.circle_filled(c, 2.0, ON); }
        // A magnifier beside the corner being moved.
        if let Some(i) = self.hold {
            let (c, half) = (q[i], 70.0);
            let to = |at: f32, lo: f32, hi: f32| if at + 30.0 + 2.0 * half < hi { at + 30.0 + half } else { (at - 30.0 - half).max(lo + half) };
            let mid = pos2(to(c.x, self.rect.left(), self.rect.right()), to(c.y, self.rect.top(), self.rect.bottom()));
            let glass = Rect::from_center_size(mid, vec2(half, half) * 2.0);
            let u = (c - area.min) / area.size();
            let d = vec2(half, half) / 5.0 / area.size();
            p.rect_filled(glass, 0.0, Color32::BLACK);
            p.image(pic, glass, Rect::from_min_max((u - d).to_pos2(), (u + d).to_pos2()), Color32::WHITE);
            let w = Stroke::new(1.0, ON);
            p.hline(glass.x_range(), mid.y, w);
            p.vline(mid.x, glass.y_range(), w);
            p.rect_stroke(glass, 0.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
        }
    }

    // ---------------------------------------------------------- the tools ---
    fn list(&mut self, ui: &mut Ui, inches: bool) -> Out {
        let mut out = Out::Stay;
        let len = Unit::Length { inches };
        ui.label(RichText::new("2. Check the tools").font(bold(17.0)));
        note(ui, "Turn off anything that is not a tool, here or by clicking it in the photo. Type how thick each one is: the photo cannot show that.", MUTED);
        ui.add_space(4.0);
        let some = self.cuts.iter().filter(|c| c.on).count();
        let foot = 74.0;
        let (mut edit, mut sew) = (None, false);
        egui::ScrollArea::vertical().max_height((ui.available_height() - foot).max(80.0)).auto_shrink([false, true]).show(ui, |ui| {
            ui.set_width(ui.available_width() - 10.0);
            for (i, c) in self.cuts.iter_mut().enumerate() {
                ui.push_id(("cut", i), |ui| egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, LINE)).corner_radius(8).inner_margin(egui::Margin::symmetric(9, 7)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        head(ui, &format!("{}", i + 1));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            switch(ui, &mut c.on, &format!("Use tool {}", i + 1));
                            let r = ui.add_enabled(c.on, egui::TextEdit::singleline(&mut c.shape.name).hint_text("Name").char_limit(60).margin(vec2(8.0, 5.0)).desired_width(f32::INFINITY));
                            let on = c.on;
                            r.widget_info(|| WidgetInfo::labeled(Role::TextInput, on, format!("Name of tool {}", i + 1)));
                        });
                    });
                    if !c.on { return; }
                    number(ui, "Thickness", &mut c.shape.thick, 1.0..=80.0, 0.5, len);
                    let mut long = c.long.unwrap_or((c.shape.size()[1] * 10.0).round() / 10.0);
                    let was = long;
                    number(ui, "Length", &mut long, 5.0..=LONGEST, 0.5, len);
                    if long != was { c.long = Some(long); }
                    note(ui, "Measure the real tool and type it to get the size exact.", MUTED);
                    if c.unsure { note(ui, "The tracing was not sure here. Look for shadow inside the line.", DANGER); }
                    if c.edge { note(ui, "This reaches the paper's edge, so part of it may be cut off.", DANGER); }
                    if ui.button("Fix outline").on_hover_text("Move, add and remove points, with the photo behind").clicked() { edit = Some(i); }
                }));
                ui.add_space(6.0);
            }
            if some > 1 && ui.add(quiet("Join these into one")).on_hover_text("For one tool that was traced in pieces. Turn off the others first.").clicked() { sew = true; }
            self.say(ui);
        });
        if let Some(i) = edit { self.open(i); }
        if sew { self.sew(); }
        ui.add_space(6.0);
        if ui.add_enabled(some > 0, primary(&if some == 1 { "Add it to your tools".to_string() } else { format!("Add {some} to your tools") })).clicked() {
            out = Out::Add(self.cuts.iter().filter(|c| c.on).map(|c| { let mut s = c.shape.clone(); if let Some(l) = c.long { s.stretch(l); } s }).collect());
        }
        ui.horizontal(|ui| {
            if ui.add(quiet("Back to the paper")).clicked() { (self.flat, self.wrong) = (None, None); self.cuts.clear(); }
            if ui.add(quiet("Cancel")).clicked() { out = Out::Close; }
        });
        out
    }
    /// One tool from the pieces it was traced in.
    pub fn sew(&mut self) {
        let parts: Vec<X> = self.cuts.iter().filter(|c| c.on).map(|c| {
            let l: Vec<Vec<V2>> = c.shape.loops.iter().map(|l| l.iter().map(|p| c.place.back(*p)).collect()).collect();
            X::from_polygons_with_fill_rule(&l, FillRule::NonZero)
        }).collect();
        let Some(((mut shape, place), first)) = join(&parts).and_then(|x| Shape::placed("", &x)).zip(self.cuts.iter().position(|c| c.on)) else {
            self.wrong = Some("Those are too far apart to be one tool.".into());
            return;
        };
        self.wrong = None;
        let was: Vec<&Cut> = self.cuts.iter().filter(|c| c.on).collect();
        shape.name = was.iter().map(|c| c.shape.name.clone()).find(|n| !n.trim().is_empty()).unwrap_or_default();
        shape.thick = was[0].shape.thick;
        let new = Cut { on: true, shape, place, long: None, unsure: was.iter().any(|c| c.unsure), edge: was.iter().any(|c| c.edge) };
        self.cuts.retain(|c| !c.on);
        self.cuts.insert(first.min(self.cuts.len()), new);
    }
    fn paint_sheet(&self, ui: &Ui) {
        let Some((t, paper)) = &self.flat else { return };
        let (area, _) = self.table();
        // The straightened picture has a margin; only a little of it is shown.
        let at = |k: usize, mm: f64| (mm / (paper[k] + 2.0 * MARGIN)) as f32;
        let uv = Rect::from_min_max(pos2(at(0, MARGIN - 8.0), at(1, MARGIN - 8.0)), pos2(at(0, paper[0] + MARGIN + 8.0), at(1, paper[1] + MARGIN + 8.0)));
        ui.painter().image(t.id(), area, uv, Color32::WHITE);
    }
    fn sheet_view(&mut self, ui: &mut Ui) {
        self.paint_sheet(ui);
        let r = ui.interact(self.rect, ui.scope_id().with("tools"), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "The tools on the paper. Click one to leave it out or put it back."));
        let hit = |me: &Self, p: Pos2| (0..me.cuts.len()).rev().find(|i| {
            let c = &me.cuts[*i];
            c.shape.loops.first().is_some() && c.shape.loops.iter().filter(|l| inside(&l.iter().map(|q| { let s = me.on_sheet(c.place.back(*q)); [s.x as f64, s.y as f64] }).collect::<Vec<_>>(), [p.x as f64, p.y as f64])).count() % 2 == 1
        });
        if let (true, Some(i)) = (r.clicked(), r.interact_pointer_pos().and_then(|p| hit(self, p))) { self.cuts[i].on ^= true; }
        if r.hover_pos().and_then(|p| hit(self, p)).is_some() { ui.set_cursor_icon(CursorIcon::PointingHand); }
        let p = ui.painter().with_clip_rect(self.rect);
        for (i, c) in self.cuts.iter().enumerate() {
            let ink = if c.on { ON } else { OFF };
            for l in &c.shape.loops { p.add(egui::Shape::closed_line(l.iter().map(|q| self.on_sheet(c.place.back(*q))).collect(), Stroke::new(if c.on { 2.0 } else { 1.2 }, ink))); }
            let at = self.at(i);
            p.circle(at, 11.0, ink, Stroke::new(1.5, Color32::WHITE));
            centred(ui, at, &format!("{}", i + 1), 13.0, Color32::WHITE);
        }
    }

    // ------------------------------------------------------- one outline ---
    fn open(&mut self, i: usize) {
        let Some((t, paper)) = &self.flat else { return };
        let mut e = Editor::new((0, i));
        // The photo's corners, seen from the tool: top left first, then clockwise.
        let (a, b) = ([-MARGIN, -MARGIN], [paper[0] + MARGIN, paper[1] + MARGIN]);
        e.behind = Some((t.clone(), [[a[0], b[1]], b, [b[0], a[1]], a].map(|p| self.cuts[i].place.to(p))));
        (self.editor, self.hole, self.steps, self.was) = (Some(e), None, vec![], Some(self.cuts[i].shape.clone()));
    }
    pub fn undo(&mut self) {
        let Some(e) = &mut self.editor else { return };
        let Some(c) = self.cuts.get_mut(e.of.1) else { return };
        if let Some(s) = self.steps.pop() { c.shape.loops = s.loops; c.shape.fingers = s.fingers; e.picked.clear(); self.was = Some(c.shape.clone()); }
    }
    fn edit(&mut self, ui: &mut Ui, inches: bool) {
        let Some(e) = &mut self.editor else { return };
        let Some(c) = self.cuts.get_mut(e.of.1) else { return };
        e.show(ui, self.rect, &mut c.shape, &mut self.hole, &[], inches);
        // One step to undo for each drag or click.
        if !ui.input(|i| i.pointer.any_down()) && self.was.as_ref() != Some(&c.shape) { if let Some(w) = self.was.replace(c.shape.clone()) { self.steps.push(w); } }
    }
    fn fixing(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Fix the outline").font(bold(17.0)));
        note(ui, "Drag points onto the tool's edge. Click the line to add a point, right-click a point to remove it.", MUTED);
        ui.add_space(8.0);
        let Some(e) = &mut self.editor else { return };
        let Some(c) = self.cuts.get_mut(e.of.1) else { self.editor = None; return };
        let press = ui.vertical(|ui| { ui.spacing_mut().item_spacing.y = 7.0; e.buttons(ui, &mut c.shape, !self.steps.is_empty()) }).inner;
        ui.add_space(6.0);
        note(ui, "Straighten: choose two points, and everything between them becomes one straight line.", MUTED);
        if press == Press::Undo { self.undo(); }
        if press == Press::Done || ui.input(|i| i.key_pressed(Key::Escape)) { self.editor = None; }
    }
}
