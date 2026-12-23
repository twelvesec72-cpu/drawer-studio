//! Moving and turning traced tools within their area, seen from above.
use crate::drawer::{short, Drawer, INCH};
use crate::library::area;
use crate::outline_view::Press;
use crate::traced::{arrange, Traced, Tray};
use case_studio::{look::*, solid::{circle, triangles, FillRule, V2, X}};
use eframe::egui::{self, pos2, vec2, Color32, CursorIcon, Key, PointerButton, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo};

const GROUND: Color32 = Color32::from_rgb(0xe4, 0xdf, 0xd4);
const POCKET: Color32 = Color32::from_rgb(0xc9, 0xc0, 0xae);
const TOOL: Color32 = Color32::from_rgb(0xf3, 0xf5, 0xf4);
/// How near to a straight or diagonal angle the handle catches.
const CATCH: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hold { Nothing, Pan, Move(usize, V2), Turn(usize) }
pub struct Arrange {
    /// The area it is for.
    pub of: usize,
    hold: Hold,
    mid: V2,
    /// Points on screen for one mm; 0 until it is fitted.
    scale: f32,
    rect: Rect,
    made: Option<(Traced, [i64; 4], Drawer, Tray)>,
}
impl Arrange {
    pub fn new(of: usize) -> Self { Arrange { of, hold: Hold::Nothing, mid: [0.0; 2], scale: 0.0, rect: Rect::ZERO, made: None } }
    /// The back of the drawer is at the top.
    pub fn screen(&self, p: V2) -> Pos2 { self.rect.center() + vec2((p[0] - self.mid[0]) as f32, (self.mid[1] - p[1]) as f32) * self.scale }
    fn real(&self, p: Pos2) -> V2 { let d = (p - self.rect.center()) / self.scale; [d.x as f64 + self.mid[0], self.mid[1] - d.y as f64] }
    pub fn tray(&self) -> &Tray { &self.made.as_ref().expect("it has been shown").3 }
    fn work(&mut self, d: &Drawer, e: [i64; 4], t: &Traced) {
        if self.made.as_ref().is_some_and(|m| m.0 == *t && m.1 == e && m.2 == *d) { return; }
        let size = self.made.as_ref().map(|m| m.3.size);
        let new = arrange(d, e, t);
        // An area that has just grown is brought back into view.
        if size != Some(new.size) { self.scale = 0.0; }
        self.made = Some((t.clone(), e, d.clone(), new));
    }
    /// Where the round handle of a tool is.
    pub fn handle(&self, i: usize, t: &Traced) -> Pos2 {
        let (p, s) = (self.tray().puts[i].at, &t.tools[i]);
        let (sin, cos) = s.turn.to_radians().sin_cos();
        let r = s.ends().1[1] + 22.0 / self.scale as f64;
        self.screen([p[0] - sin * r, p[1] + cos * r])
    }
    fn under(&self, p: Pos2, picked: Option<usize>) -> Option<usize> {
        let at = self.real(p);
        // A little slack, for thin tools.
        let dot = circle((3.0 / self.scale as f64).max(0.05), 12);
        let holds = |i: &usize| { let q = &self.tray().puts[*i]; !q.cut.intersection(&dot.translate(at[0] - q.at[0], at[1] - q.at[1])).is_empty() };
        picked.filter(|i| holds(i)).or_else(|| (0..self.tray().puts.len()).rev().find(holds))
    }
    /// `d` is the drawer without this area's changes of this moment; only its sizes matter.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect, d: &Drawer, e: [i64; 4], t: &mut Traced, picked: &mut Option<usize>) {
        self.rect = rect;
        self.work(d, e, t);
        if self.scale <= 0.0 {
            let s = self.tray().size;
            self.mid = [s[0] / 2.0, s[1] / 2.0];
            self.scale = ((rect.width() - 120.0) / s[0] as f32).min((rect.height() - 270.0) / s[1] as f32).clamp(0.2, 12.0);
        }
        *picked = picked.filter(|i| *i < t.tools.len());
        let r = ui.interact(rect, ui.scope_id().with("arrange"), Sense::click_and_drag());
        r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "The area from above. Drag tools to move them."));
        self.input(ui, &r, d, e, t, picked);
        self.work(d, e, t);
        self.paint(ui, &r, d, t, *picked);
    }
    fn input(&mut self, ui: &Ui, r: &egui::Response, d: &Drawer, e: [i64; 4], t: &mut Traced, picked: &mut Option<usize>) {
        if r.contains_pointer() {
            let (wheel, pinch, at) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta(), i.pointer.hover_pos()));
            if let (true, Some(at)) = (wheel != 0.0 || pinch != 1.0, at) {
                let was = self.real(at);
                self.scale = (self.scale * (wheel * 0.0024).exp() * pinch).clamp(0.2, 40.0);
                let now = self.real(at);
                for k in 0..2 { self.mid[k] += was[k] - now[k]; }
            }
        }
        if r.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin()).unwrap_or_default();
            self.hold = Hold::Pan;
            if r.drag_started_by(PointerButton::Primary) {
                if let Some(i) = picked.filter(|i| self.handle(*i, t).distance(from) < 13.0) {
                    if !t.fit { t.freeze(d, e); }
                    self.hold = Hold::Turn(i);
                } else if let Some(i) = self.under(from, *picked) {
                    *picked = Some(i);
                    let (at, p) = (self.tray().puts[i].at, self.real(from));
                    // One that fits its tools has nowhere to move them to.
                    self.hold = if t.fit { Hold::Nothing } else { t.freeze(d, e); Hold::Move(i, [at[0] - p[0], at[1] - p[1]]) };
                }
            }
        }
        if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
            let at = self.real(p);
            match self.hold {
                Hold::Move(i, off) => if let Some(s) = t.tools.get_mut(i) {
                    // Its middle stays over the area, so it cannot be lost.
                    let size = self.tray().size;
                    s.at = Some([0, 1].map(|k| ((at[k] + off[k]) * 2.0).round() / 2.0).map(|v: f64| v.max(0.0))).map(|v| [v[0].min(size[0]), v[1].min(size[1])]);
                },
                Hold::Turn(i) => if let Some(s) = t.tools.get_mut(i) {
                    let c = self.made.as_ref().map_or([0.0; 2], |m| m.3.puts[i].at);
                    let v = [at[0] - c[0], at[1] - c[1]];
                    if v[0].hypot(v[1]) > 1.0 {
                        let a = v[1].atan2(v[0]).to_degrees() - 90.0;
                        let near = (a / 45.0).round() * 45.0;
                        s.face(if (a - near).abs() < CATCH { near } else { a.round() });
                    }
                },
                Hold::Pan => { let v = r.drag_delta() / self.scale; self.mid[0] -= v.x as f64; self.mid[1] += v.y as f64; }
                Hold::Nothing => {}
            }
        }
        if r.drag_stopped() { self.hold = Hold::Nothing; }
        if let (true, Some(p)) = (r.clicked(), r.interact_pointer_pos()) {
            if !picked.is_some_and(|i| self.handle(i, t).distance(p) < 13.0) { *picked = self.under(p, None); }
        }
        if ui.ctx().egui_wants_keyboard_input() { return; }
        let Some(i) = *picked else { return };
        let far = if ui.input(|i| i.modifiers.shift) { 10.0 } else { 1.0 };
        let by = ui.input(|i| { let n = |k| i.num_presses(k) as f64 * far; [n(Key::ArrowRight) - n(Key::ArrowLeft), n(Key::ArrowUp) - n(Key::ArrowDown)] });
        if by != [0.0; 2] && !t.fit {
            t.freeze(d, e);
            let (at, size) = (t.tools[i].at.unwrap_or(self.tray().puts[i].at), self.tray().size);
            t.tools[i].at = Some([0, 1].map(|k| (at[k] + by[k]).clamp(0.0, size[k])));
        }
        if ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
            if !t.fit { t.freeze(d, e); }
            t.tools.remove(i);
            *picked = None;
        }
    }
    pub fn buttons(&mut self, ui: &mut Ui, d: &Drawer, e: [i64; 4], t: &mut Traced, picked: Option<usize>, undo: bool) -> Press {
        let mut out = Press::Nothing;
        for (name, by) in [("Turn left 45°", 45.0), ("Turn right 45°", -45.0)] {
            if ui.add_enabled(picked.is_some(), egui::Button::new(name)).on_disabled_hover_text("Click a tool first").clicked() {
                if let Some(i) = picked { if !t.fit { t.freeze(d, e); } let now = t.tools[i].turn; t.tools[i].face(now + by); }
            }
        }
        if ui.add_enabled(!t.fit && t.tools.iter().any(|s| s.at.is_some()), quiet("Lay out for me")).on_hover_text("Puts the tools in rows again, turned as they are").clicked() { for s in &mut t.tools { s.at = None; } }
        if ui.add(quiet("Fit view")).clicked() { self.scale = 0.0; }
        if ui.add_enabled(undo, quiet("Undo")).on_hover_text("Ctrl+Z").clicked() { out = Press::Undo; }
        if ui.add(primary("Done")).clicked() { out = Press::Done; }
        out
    }
    fn paint(&self, ui: &mut Ui, r: &egui::Response, d: &Drawer, t: &Traced, picked: Option<usize>) {
        let p = ui.painter().with_clip_rect(self.rect);
        p.rect_filled(self.rect, 0.0, Color32::from_rgb(0xfa, 0xf9, 0xf6));
        let tray = self.tray();
        let ground = Rect::from_two_pos(self.screen([0.0; 2]), self.screen(tray.size));
        p.rect(ground, 4.0, GROUND, Stroke::new(1.0, POCKET), StrokeKind::Outside);
        let step = if d.inches { INCH / 2.0 } else { 10.0 };
        if self.scale * step as f32 > 5.0 {
            for k in 0..2 { for n in 1..(tray.size[k] / step).ceil() as i64 {
                let v = n as f64 * step;
                let ink = Stroke::new(1.0, Color32::from_black_alpha(if n % (if d.inches { 2 } else { 5 }) == 0 { 20 } else { 8 }));
                if k == 0 { p.vline(self.screen([v, 0.0]).x, ground.y_range(), ink); } else { p.hline(ground.x_range(), self.screen([0.0, v]).y, ink); }
            } }
        }
        let place = |l: &[V2], at: V2| -> Vec<Pos2> { l.iter().map(|v| self.screen([v[0] + at[0], v[1] + at[1]])).collect() };
        let fill = |loops: &[Vec<V2>], at: V2, c: Color32, hole: Color32| {
            for (on, c) in [(true, c), (false, hole)] { for l in loops.iter().filter(|l| (area(l) > 0.0) == on) {
                let mut l = l.clone();
                if !on { l.reverse(); }
                let mut m = egui::Mesh::default();
                for v in place(&l, at) { m.colored_vertex(v, c); }
                for t in triangles(&l) { m.add_triangle(t[0], t[1], t[2]); }
                p.add(Shape::mesh(m));
            } }
        };
        let line = |loops: &[Vec<V2>], at: V2, s: Stroke| for l in loops { p.add(Shape::closed_line(place(l, at), s)); };
        let bad = |i: usize| tray.puts[i].left || tray.out.contains(&i) || tray.clash.iter().any(|c| c.0 == i || c.1 == i);
        let near = r.hover_pos().filter(|_| self.hold == Hold::Nothing).and_then(|q| self.under(q, picked));
        for q in tray.puts.iter().filter(|q| !q.left) { fill(&q.cut.to_polygons(), q.at, POCKET, GROUND); }
        for (i, q) in tray.puts.iter().enumerate() {
            let on = picked == Some(i);
            if !q.left { fill(&q.tool, q.at, TOOL, POCKET); }
            line(&q.cut.to_polygons(), q.at, Stroke::new(if on { 2.0 } else { 1.0 }, if bad(i) { DANGER } else if on || near == Some(i) { ACCENT } else { MUTED }));
            line(&q.tool, q.at, Stroke::new(1.0, if q.left { DANGER } else { INK }));
            if let Some(l) = &q.label { let o: X = l.outline(); fill(&o.to_polygons(), [0.0; 2], MUTED, GROUND); }
        }
        // Where two pockets run into each other.
        for (a, b) in &tray.clash {
            let x = [a, b].map(|i| tray.puts[*i].body.translate(tray.puts[*i].at[0], tray.puts[*i].at[1]));
            let both: X = X::from_polygons_with_fill_rule(&x[0].intersection(&x[1]).to_polygons(), FillRule::NonZero);
            fill(&both.to_polygons(), [0.0; 2], DANGER.gamma_multiply(0.45), Color32::TRANSPARENT);
        }
        if let Some(i) = picked.filter(|i| *i < tray.puts.len()) {
            let (c, h) = (self.screen(tray.puts[i].at), self.handle(i, t));
            let hot = matches!(self.hold, Hold::Turn(_)) || r.hover_pos().is_some_and(|q| q.distance(h) < 13.0);
            p.line_segment([c, h], Stroke::new(1.0, ACCENT.gamma_multiply(0.6)));
            p.circle(h, if hot { 9.0 } else { 7.5 }, if hot { ACCENT } else { Color32::WHITE }, Stroke::new(2.0, ACCENT));
            if matches!(self.hold, Hold::Turn(_)) { centred(ui, h + vec2(0.0, -20.0), &format!("{}°", short(t.tools[i].turn, 1)), 13.0, INK); }
            if hot { ui.set_cursor_icon(CursorIcon::Crosshair); }
        }
        if near.is_some() && !t.fit { ui.set_cursor_icon(if matches!(self.hold, Hold::Move(..)) { CursorIcon::Grabbing } else { CursorIcon::Grab }); }
        centred(ui, pos2(ground.center().x, ground.top() - 11.0), "Back", 11.0, MUTED);
        centred(ui, pos2(ground.center().x, ground.bottom() + 11.0), "Front", 11.0, MUTED);
        let top = |y: f32| pos2(self.rect.center().x, self.rect.top() + y);
        p.rect_filled(Rect::from_center_size(top(46.0), vec2(620.0, 72.0)), 10.0, Color32::from_white_alpha(225));
        centred(ui, top(26.0), if t.fit { "This area fits itself to its tools. Click a tool, then drag its round handle to turn it." } else { "Drag a tool to move it. Click it, then drag its round handle to turn it." }, 13.0, INK);
        centred(ui, top(46.0), "The handle catches at every 45°, and stops anywhere between. Scroll to zoom, right-drag to pan.", 12.0, MUTED);
        let wrong = tray.wrong(t);
        let unnamed: Vec<String> = tray.puts.iter().zip(&t.tools).enumerate().filter(|(_, (q, s))| !q.left && q.label.is_none() && !s.name.trim().is_empty()).map(|(i, _)| t.called(i)).collect();
        if !wrong.is_empty() { let g = line_of(ui, &wrong.join(" "), DANGER); p.galley(top(66.0) - g.size() / 2.0, g, DANGER); }
        else if !unnamed.is_empty() { let g = line_of(ui, &format!("No room for a label beside {}.", unnamed.join(", ")), MUTED); p.galley(top(66.0) - g.size() / 2.0, g, MUTED); }
    }
}
fn line_of(ui: &Ui, text: &str, ink: Color32) -> std::sync::Arc<egui::Galley> { case_studio::look::line(ui, text, font(12.0), ink, 600.0) }
