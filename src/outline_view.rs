//! Putting an outline right by hand: its points, its lines and its finger holes.
use crate::drawer::{short, INCH};
use crate::library::{area, Finger, Shape, LONGEST};
use case_studio::{look::*, solid::{triangles, V2}};
use eframe::egui::{self, pos2, vec2, Color32, CursorIcon, Key, PointerButton, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo};

/// How near the pointer has to be, on screen.
const NEAR: f32 = 9.0;
const TOOL: Color32 = Color32::from_rgb(0xc9, 0xd6, 0xd3);
const PAPER: Color32 = Color32::from_rgb(0xfa, 0xf9, 0xf6);
const HOLE: Color32 = Color32::from_rgb(0xb0, 0x5f, 0x4a);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hold { Nothing, Points, Hole(usize), End(usize), Side(usize), Pan, Box(Pos2) }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit { Point(usize, usize), Line(usize, usize), Hole(usize), End(usize), Side(usize), Nothing }

pub struct Editor {
    /// The area and tool it is for.
    pub of: (usize, usize),
    /// Chosen points: loop, and place in it.
    pub picked: Vec<(usize, usize)>,
    hold: Hold,
    last: V2,
    mid: V2,
    /// Points on screen for one mm; 0 until it is fitted.
    scale: f32,
    rect: Rect,
    coarse: f64,
    /// A photo under the outline, and where its corners go: top left first, then clockwise.
    pub behind: Option<(egui::TextureHandle, [V2; 4])>,
}
/// A button that is not about the outline itself.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press { Nothing, Undo, Done }
fn near_line(p: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    let ab = b - a;
    let k = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    ((a + ab * k).distance(p), k)
}
fn fine(v: f64) -> f64 { (v * 1000.0).round() / 1000.0 }
impl Editor {
    pub fn new(of: (usize, usize)) -> Self { Editor { of, picked: vec![], hold: Hold::Nothing, last: [0.0; 2], mid: [0.0; 2], scale: 0.0, rect: Rect::ZERO, coarse: 0.1, behind: None } }
    pub fn fit(&mut self) { self.scale = 0.0; }
    /// Tools lie down here: their front is at the left.
    pub fn screen(&self, p: V2) -> Pos2 { self.rect.center() + vec2((p[1] - self.mid[1]) as f32, (p[0] - self.mid[0]) as f32) * self.scale }
    fn real(&self, p: Pos2) -> V2 { let d = (p - self.rect.center()) / self.scale; [d.y as f64 + self.mid[0], d.x as f64 + self.mid[1]] }
    fn hit(&self, s: &Shape, hole: Option<usize>, p: Pos2) -> Hit {
        if let Some((i, f)) = hole.and_then(|i| Some((i, s.fingers.get(i)?))) {
            if self.screen(f.end()).distance(p) < NEAR { return Hit::End(i); }
            if f.kind != 0 && self.screen(f.side()).distance(p) < NEAR { return Hit::Side(i); }
        }
        let mut best = (NEAR, Hit::Nothing);
        for (l, q) in s.loops.iter().enumerate() { for (i, v) in q.iter().enumerate() {
            let d = self.screen(*v).distance(p);
            if d < best.0 { best = (d, Hit::Point(l, i)); }
        } }
        if best.1 != Hit::Nothing { return best.1; }
        best.0 = NEAR * 0.8;
        for (l, q) in s.loops.iter().enumerate() { for i in 0..q.len() {
            let d = near_line(p, self.screen(q[i]), self.screen(q[(i + 1) % q.len()])).0;
            if d < best.0 { best = (d, Hit::Line(l, i)); }
        } }
        if best.1 != Hit::Nothing { return best.1; }
        let at = self.real(p);
        (0..s.fingers.len()).rev().find(|i| s.fingers[*i].holds(at)).map_or(Hit::Nothing, Hit::Hole)
    }
    /// Puts a point on a line, where it was clicked, and chooses it.
    fn split(&mut self, s: &mut Shape, l: usize, i: usize, p: Pos2) {
        let q = &mut s.loops[l];
        let (a, b) = (q[i], q[(i + 1) % q.len()]);
        let k = near_line(p, self.screen(a), self.screen(b)).1 as f64;
        q.insert(i + 1, [0, 1].map(|n| fine(a[n] + (b[n] - a[n]) * k)));
        self.picked = vec![(l, i + 1)];
    }
    /// Takes the chosen points out. An outline keeps at least three; a hole may go altogether.
    pub fn remove(&mut self, s: &mut Shape) {
        for l in (0..s.loops.len()).rev() {
            let left: Vec<V2> = s.loops[l].iter().enumerate().filter(|(i, _)| !self.picked.contains(&(l, *i))).map(|x| *x.1).collect();
            if left.len() >= 3 { s.loops[l] = left; } else if area(&s.loops[l]) < 0.0 { s.loops.remove(l); }
        }
        self.picked.clear();
    }
    /// The run of points between the chosen ones, if there is something in it to take out.
    fn run(&self, s: &Shape) -> Option<(usize, usize, usize)> {
        let l = self.picked.first()?.0;
        if self.picked.len() < 2 || self.picked.iter().any(|p| p.0 != l) { return None; }
        let q = s.loops.get(l)?;
        let n = q.len();
        let mut on: Vec<usize> = self.picked.iter().map(|p| p.1).collect();
        on.sort_unstable();
        let long = |a: usize, b: usize| { let (mut i, mut sum) = (a, 0.0); while i != b { let j = (i + 1) % n; sum += (q[j][0] - q[i][0]).hypot(q[j][1] - q[i][1]); i = j; } sum };
        // The longest stretch with nothing chosen in it is the part to keep.
        let (last, first) = (0..on.len()).map(|k| (on[k], on[(k + 1) % on.len()])).max_by(|a, b| long(a.0, a.1).total_cmp(&long(b.0, b.1)))?;
        let between = (last + n - first) % n;
        (between >= 2 && n - (between - 1) >= 3).then_some((l, first, between - 1))
    }
    pub fn can_straighten(&self, s: &Shape) -> bool { self.run(s).is_some() }
    /// One straight line from the first chosen point to the last.
    pub fn straighten(&mut self, s: &mut Shape) {
        let Some((l, first, gone)) = self.run(s) else { return };
        let n = s.loops[l].len();
        s.loops[l] = (0..n - gone).map(|i| s.loops[l][(first + gone + 1 + i) % n]).collect();
        // The two ends stay chosen: they are now the last point and the first.
        self.picked = vec![(l, 0), (l, n - gone - 1)];
    }
    /// Drops points that hardly matter; every use drops more.
    pub fn thin(&mut self, s: &mut Shape) {
        let was: usize = s.loops.iter().map(Vec::len).sum();
        while self.coarse < 1.5 {
            let new = s.plan().simplify(self.coarse).to_polygons();
            self.coarse *= 1.5;
            if !new.is_empty() && new.iter().map(Vec::len).sum::<usize>() < was { s.loops = new.iter().map(|l| l.iter().map(|p| p.map(fine)).collect()).collect(); break; }
        }
        self.picked.clear();
    }

    /// Everything that is not done with the pointer.
    pub fn buttons(&mut self, ui: &mut Ui, s: &mut Shape, undo: bool) -> Press {
        let mut out = Press::Nothing;
        if ui.add_enabled(self.can_straighten(s), egui::Button::new("Straighten")).on_hover_text("One straight line between the chosen points: everything in between goes. Choose two or more first.").clicked() { self.straighten(s); }
        if ui.add_enabled(!self.picked.is_empty(), egui::Button::new("Remove points")).on_hover_text("Delete key").clicked() { self.remove(s); }
        if ui.add(egui::Button::new("Fewer points")).on_hover_text("Drops points that hardly change the shape. Click again to drop more.").clicked() { self.thin(s); }
        if ui.add(quiet("Fit view")).clicked() { self.fit(); }
        if ui.add_enabled(undo, quiet("Undo")).on_hover_text("Ctrl+Z").clicked() { out = Press::Undo; }
        if ui.add(primary("Done")).clicked() { out = Press::Done; }
        out
    }
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, s: &mut Shape, hole: &mut Option<usize>, pocket: &[Vec<V2>], inches: bool) {
        self.rect = rect;
        if self.scale <= 0.0 {
            let (a, b) = s.ends();
            self.mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            self.scale = ((rect.width() - 140.0) / (b[1] - a[1] + 10.0) as f32).min((rect.height() - 260.0) / (b[0] - a[0] + 30.0) as f32).clamp(0.3, 40.0);
        }
        self.picked.retain(|p| s.loops.get(p.0).is_some_and(|l| p.1 < l.len()));
        *hole = hole.filter(|i| *i < s.fingers.len());
        let r = ui.interact(rect, ui.scope_id().with("outline"), Sense::click_and_drag());
        r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Outline of the tool. Drag points to move them."));
        self.input(ui, &r, s, hole);
        self.paint(ui, &r, s, *hole, pocket, inches);
    }
    fn input(&mut self, ui: &Ui, r: &egui::Response, s: &mut Shape, hole: &mut Option<usize>) {
        let shift = ui.input(|i| i.modifiers.shift);
        if r.contains_pointer() {
            let (wheel, pinch, at) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta(), i.pointer.hover_pos()));
            if let (true, Some(at)) = (wheel != 0.0 || pinch != 1.0, at) {
                // Whatever is under the pointer stays there.
                let was = self.real(at);
                self.scale = (self.scale * (wheel * 0.0024).exp() * pinch).clamp(0.3, 80.0);
                let now = self.real(at);
                for k in 0..2 { self.mid[k] += was[k] - now[k]; }
            }
        }
        if r.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin()).unwrap_or_default();
            self.last = self.real(from);
            self.hold = if !r.drag_started_by(PointerButton::Primary) { Hold::Pan } else {
                match self.hit(s, *hole, from) {
                    Hit::Point(l, i) => { if !self.picked.contains(&(l, i)) { self.picked = vec![(l, i)]; } Hold::Points }
                    Hit::Line(l, i) => { self.split(s, l, i, from); Hold::Points }
                    Hit::Hole(i) => { *hole = Some(i); self.picked.clear(); Hold::Hole(i) }
                    Hit::End(i) => Hold::End(i),
                    Hit::Side(i) => Hold::Side(i),
                    Hit::Nothing => { if !shift { self.picked.clear(); } Hold::Box(from) }
                }
            };
        }
        if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
            let at = self.real(p);
            let by = [at[0] - self.last[0], at[1] - self.last[1]];
            match self.hold {
                Hold::Points => {
                    for (l, i) in &self.picked { let v = &mut s.loops[*l][*i]; *v = [0, 1].map(|k| fine((v[k] + by[k]).clamp(-LONGEST, LONGEST))); }
                    self.last = at;
                    self.coarse = 0.1;
                }
                Hold::Hole(i) => if let Some(f) = s.fingers.get_mut(i) { f.at = [0, 1].map(|k| fine((f.at[k] + by[k]).clamp(-LONGEST, LONGEST))); self.last = at; },
                Hold::End(i) => if let Some(f) = s.fingers.get_mut(i) {
                    let v = [at[0] - f.at[0], at[1] - f.at[1]];
                    f.long = ((v[0].hypot(v[1]) * 4.0).round() / 2.0).clamp(Finger::LEAST, Finger::LONG);
                    if f.kind != 0 {
                        // Straight and diagonal are easy to land on.
                        let t = v[1].atan2(v[0]).to_degrees();
                        let snap = (t / 45.0).round() * 45.0;
                        f.turn = if (t - snap).abs() < 4.0 { snap } else { t.round() };
                    }
                    f.tidy();
                },
                Hold::Side(i) => if let Some(f) = s.fingers.get_mut(i) {
                    let v = [at[0] - f.at[0], at[1] - f.at[1]];
                    let t = f.turn.to_radians();
                    f.wide = (((v[1] * t.cos() - v[0] * t.sin()).abs() * 4.0).round() / 2.0).clamp(Finger::LEAST, Finger::WIDE);
                    f.tidy();
                },
                Hold::Pan => { let d = r.drag_delta() / self.scale; self.mid[0] -= d.y as f64; self.mid[1] -= d.x as f64; }
                Hold::Box(_) | Hold::Nothing => {}
            }
        }
        if r.drag_stopped() {
            if let (Hold::Box(a), Some(b)) = (self.hold, r.interact_pointer_pos()) {
                let b = Rect::from_two_pos(a, b);
                for (l, q) in s.loops.iter().enumerate() { for (i, v) in q.iter().enumerate() {
                    if b.contains(self.screen(*v)) && !self.picked.contains(&(l, i)) { self.picked.push((l, i)); }
                } }
            }
            self.hold = Hold::Nothing;
        }
        if let Some(p) = r.interact_pointer_pos() {
            let hit = || self.hit(s, *hole, p);
            if r.clicked() {
                match hit() {
                    Hit::Point(l, i) if shift => if self.picked.contains(&(l, i)) { self.picked.retain(|x| *x != (l, i)); } else { self.picked.push((l, i)); },
                    Hit::Point(l, i) => { self.picked = vec![(l, i)]; *hole = None; }
                    Hit::Line(l, i) => { self.split(s, l, i, p); *hole = None; }
                    Hit::Hole(i) => { *hole = Some(i); self.picked.clear(); }
                    Hit::Nothing if !shift => { self.picked.clear(); *hole = None; }
                    _ => {}
                }
            } else if r.secondary_clicked() {
                match hit() {
                    Hit::Point(l, i) => { self.picked = vec![(l, i)]; self.remove(s); }
                    Hit::Hole(i) => { s.fingers.remove(i); *hole = None; }
                    _ => {}
                }
            }
        }
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
            if !self.picked.is_empty() { self.remove(s); } else if let Some(i) = hole.take() { s.fingers.remove(i); }
        }
    }
    fn paint(&self, ui: &mut Ui, r: &egui::Response, s: &Shape, hole: Option<usize>, pocket: &[Vec<V2>], inches: bool) {
        let p = ui.painter().with_clip_rect(self.rect);
        p.rect_filled(self.rect, 0.0, PAPER);
        if let Some((t, c)) = &self.behind {
            let mut m = egui::Mesh::with_texture(t.id());
            for (v, uv) in c.iter().zip([pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)]) { m.vertices.push(egui::epaint::Vertex { pos: self.screen(*v), uv, color: Color32::WHITE }); }
            m.indices = vec![0, 1, 2, 0, 2, 3];
            p.add(egui::Shape::mesh(m));
        }
        let ink = if self.behind.is_some() { Color32::from_rgb(0xe0, 0x2a, 0x8c) } else { INK };
        // A grid of 10 mm, or half an inch.
        let step = if inches { INCH / 2.0 } else { 10.0 };
        if self.behind.is_none() && self.scale * step as f32 > 6.0 {
            let (a, b) = (self.real(self.rect.min), self.real(self.rect.max));
            for k in 0..2 {
                for n in (a[k] / step).ceil() as i64..=(b[k] / step).floor() as i64 {
                    let v = n as f64 * step;
                    let ink = Stroke::new(1.0, Color32::from_black_alpha(if n % (if inches { 2 } else { 5 }) == 0 { 22 } else { 9 }));
                    if k == 0 { p.hline(self.rect.x_range(), self.screen([v, 0.0]).y, ink); } else { p.vline(self.screen([0.0, v]).x, self.rect.y_range(), ink); }
                }
            }
        }
        let fill = |l: &[V2], c: Color32| {
            let mut m = egui::Mesh::default();
            for v in l { m.colored_vertex(self.screen(*v), c); }
            for t in triangles(l) { m.add_triangle(t[0], t[1], t[2]); }
            p.add(egui::Shape::mesh(m));
        };
        let line = |l: &[V2], w: f32, c: Color32| { p.add(egui::Shape::closed_line(l.iter().map(|v| self.screen(*v)).collect(), Stroke::new(w, c))); };
        // The pocket under the tool, then the tool. Holes are painted over.
        if self.behind.is_none() { for (loops, c) in [(pocket, Color32::from_rgb(0xec, 0xe5, 0xd8)), (s.plan().to_polygons().as_slice(), TOOL)] {
            for l in loops.iter().filter(|l| area(l) > 0.0) { fill(l, c); }
            for l in loops.iter().filter(|l| area(l) < 0.0) { let mut l = l.clone(); l.reverse(); fill(&l, if c == TOOL { Color32::from_rgb(0xec, 0xe5, 0xd8) } else { PAPER }); }
        }
        }
        for l in pocket { line(l, 1.0, Color32::from_rgb(0xb8, 0xa9, 0x8c)); }
        for (i, f) in s.fingers.iter().enumerate() {
            let on = hole == Some(i);
            for l in f.plan().to_polygons() { line(&l, if on { 2.0 } else { 1.3 }, HOLE); }
            if on {
                p.circle(self.screen(f.end()), 5.5, Color32::WHITE, Stroke::new(2.0, HOLE));
                if f.kind != 0 { p.rect(Rect::from_center_size(self.screen(f.side()), vec2(10.0, 10.0)), 2.0, Color32::WHITE, Stroke::new(2.0, HOLE), StrokeKind::Middle); }
            }
        }
        for l in &s.loops { line(l, 1.6, ink); }
        let near = r.hover_pos().filter(|_| self.hold == Hold::Nothing).map_or(Hit::Nothing, |q| self.hit(s, hole, q));
        for (l, q) in s.loops.iter().enumerate() { for (i, v) in q.iter().enumerate() {
            let (on, hot) = (self.picked.contains(&(l, i)), near == Hit::Point(l, i));
            // Small where they are crowded.
            let next = self.screen(q[(i + 1) % q.len()]).distance(self.screen(*v));
            let size = if on || hot { 5.0 } else { (next * 0.3).clamp(1.8, 3.6) };
            p.circle(self.screen(*v), size, if on { ACCENT } else { Color32::WHITE }, Stroke::new(if on || hot { 1.8 } else { 1.0 }, if on || hot { ACCENT } else { ink }));
        } }
        match near {
            Hit::Line(l, i) => if let Some(q) = r.hover_pos() {
                let (a, b) = (self.screen(s.loops[l][i]), self.screen(s.loops[l][(i + 1) % s.loops[l].len()]));
                let at = a + (b - a) * near_line(q, a, b).1;
                p.circle(at, 6.5, ACCENT, Stroke::NONE);
                let w = Stroke::new(1.6, Color32::WHITE);
                p.line_segment([pos2(at.x - 3.5, at.y), pos2(at.x + 3.5, at.y)], w);
                p.line_segment([pos2(at.x, at.y - 3.5), pos2(at.x, at.y + 3.5)], w);
                ui.set_cursor_icon(CursorIcon::Copy);
            },
            Hit::Point(..) | Hit::Hole(_) => ui.set_cursor_icon(CursorIcon::Grab),
            Hit::End(_) | Hit::Side(_) => ui.set_cursor_icon(CursorIcon::Crosshair),
            Hit::Nothing => {}
        }
        if let (Hold::Box(a), Some(b)) = (self.hold, r.interact_pointer_pos()) {
            p.rect(Rect::from_two_pos(a, b), 0.0, ACCENT.gamma_multiply(0.12), Stroke::new(1.0, ACCENT), StrokeKind::Middle);
        }
        if self.behind.is_some() { p.rect_filled(Rect::from_center_size(pos2(self.rect.center().x, self.rect.top() + 46.0), vec2(520.0, 66.0)), 10.0, Color32::from_white_alpha(225)); }
        let [w, l] = s.size();
        let show = |v: f64| if inches { format!("{} in", short(v / INCH, 2)) } else { format!("{} mm", short(v, 1)) };
        let n: usize = s.loops.iter().map(Vec::len).sum();
        let text = format!("{} long · {} wide · {n} points{}", show(l), show(w), if self.picked.is_empty() { String::new() } else { format!(", {} chosen", self.picked.len()) });
        centred(ui, pos2(self.rect.center().x, self.rect.top() + 26.0), &text, 13.0, INK);
        centred(ui, pos2(self.rect.center().x, self.rect.top() + 48.0), "Drag a point to move it. Click the line to add one. Right-click a point to remove it.", 12.0, MUTED);
        centred(ui, pos2(self.rect.center().x, self.rect.top() + 66.0), "Drag a box to choose several, or Shift-click. Scroll to zoom, right-drag to pan.", 12.0, MUTED);
    }
}
