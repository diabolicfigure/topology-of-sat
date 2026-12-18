//! The seven panels of update.md §3 and the control bar.

use crate::certify::{cert_id, Status};
use crate::explorer::clause_text;
use crate::jobs::{Dataset, GROUPS};
use crate::render3d::{self, SceneOpts};
use crate::theme::{self, AMBER, DANGER, DIM, GREEN, GRID, PRIMARY, TEXT};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind};
use tlab_core::formula::{lifecycle_alphas, py_round};
use tlab_core::Kind;

pub const HARD_WINDOW: (f64, f64) = (3.5, 4.5);

// ---------------------------------------------------------------- charts ---

pub struct Series {
    pub name: String,
    pub color: Color32,
    pub pts: Vec<(f64, f64)>,
    pub dashed: bool,
    pub width: f32,
}

#[derive(Default)]
pub struct ChartOpts<'a> {
    pub title: &'a str,
    pub band: Option<(f64, f64)>,
    pub vline: Option<f64>,
    pub x_ticks: Vec<(f64, String)>,
    pub y_max: Option<f64>,
    pub log_y: bool,
}

fn fmt_num(v: f64) -> String {
    if v.abs() >= 1000.0 {
        format!("{:.0}", v)
    } else if v.abs() >= 10.0 || v == 0.0 {
        format!("{:.0}", v)
    } else if v.abs() >= 1.0 {
        format!("{:.1}", v)
    } else if v.abs() >= 0.1 {
        format!("{:.2}", v)
    } else {
        format!("{:.3}", v)
    }
}

/// A small line chart. Returns the data-x of a click/drag inside the plot.
pub fn chart(ui: &mut egui::Ui, height: f32, xr: (f64, f64), series: &[Series], o: &ChartOpts) -> Option<f64> {
    let (resp, painter) = ui.allocate_painter(vec2(ui.available_width(), height), Sense::click_and_drag());
    let rect = resp.rect;
    let plot = Rect::from_min_max(pos2(rect.left() + 38.0, rect.top() + 20.0), pos2(rect.right() - 6.0, rect.bottom() - 14.0));
    let ty = |y: f64| if o.log_y { (1.0 + y.max(0.0)).log10() } else { y };
    let mut ymax = o.y_max.unwrap_or(0.0);
    if o.y_max.is_none() {
        for s in series {
            for &(_, y) in &s.pts {
                if y.is_finite() {
                    ymax = ymax.max(y);
                }
            }
        }
    }
    if ymax <= 0.0 {
        ymax = 1.0;
    }
    let (t0, t1) = (ty(0.0), ty(ymax) * 1.08);
    let to = |x: f64, y: f64| -> Pos2 {
        let fx = ((x - xr.0) / (xr.1 - xr.0)) as f32;
        let fy = ((ty(y) - t0) / (t1 - t0)) as f32;
        pos2(plot.left() + fx * plot.width(), plot.bottom() - fy * plot.height())
    };
    painter.rect_stroke(plot, 0.0, Stroke::new(1.0, GRID), StrokeKind::Inside);
    if let Some((a, b)) = o.band {
        let r = Rect::from_min_max(pos2(to(a, 0.0).x, plot.top()), pos2(to(b, 0.0).x, plot.bottom()));
        painter.rect_filled(r, 0.0, AMBER.gamma_multiply(0.10));
    }
    let small = FontId::monospace(9.5);
    for i in 0..=3 {
        let yv = if o.log_y { 10f64.powf(t1 * i as f64 / 3.0) - 1.0 } else { ymax * 1.08 * i as f64 / 3.0 };
        let p = to(xr.0, yv);
        painter.hline(plot.x_range(), p.y, Stroke::new(1.0, GRID));
        painter.text(pos2(plot.left() - 4.0, p.y), Align2::RIGHT_CENTER, fmt_num(yv), small.clone(), DIM);
    }
    for (x, label) in &o.x_ticks {
        let p = to(*x, 0.0);
        painter.vline(p.x, plot.y_range(), Stroke::new(1.0, GRID));
        painter.text(pos2(p.x, plot.bottom() + 2.0), Align2::CENTER_TOP, label, small.clone(), DIM);
    }
    for s in series {
        let mut run: Vec<Pos2> = Vec::new();
        let flush = |run: &mut Vec<Pos2>| {
            if run.len() >= 2 {
                let st = Stroke::new(s.width, s.color);
                if s.dashed {
                    painter.extend(Shape::dashed_line(run, st, 4.0, 3.0));
                } else {
                    painter.add(Shape::line(std::mem::take(run), st));
                }
            }
            run.clear();
        };
        for &(x, y) in &s.pts {
            if y.is_finite() {
                run.push(to(x, y));
            } else {
                flush(&mut run);
            }
        }
        flush(&mut run);
    }
    if let Some(x) = o.vline {
        painter.vline(to(x, 0.0).x, plot.y_range(), Stroke::new(1.0, PRIMARY.gamma_multiply(0.8)));
    }
    painter.text(pos2(rect.left() + 2.0, rect.top()), Align2::LEFT_TOP, o.title, FontId::monospace(10.5), TEXT);
    let mut lx = rect.right() - 4.0;
    for s in series.iter().rev() {
        let g = painter.layout_no_wrap(s.name.clone(), small.clone(), s.color);
        lx -= g.size().x;
        painter.galley(pos2(lx, rect.top() + 1.0), g, s.color);
        lx -= 10.0;
    }
    if resp.clicked() || resp.dragged() {
        if let Some(p) = resp.interact_pointer_pos() {
            let f = ((p.x - plot.left()) / plot.width()).clamp(0.0, 1.0) as f64;
            return Some(xr.0 + f * (xr.1 - xr.0));
        }
    }
    None
}

fn alpha_ticks() -> Vec<(f64, String)> {
    (1..=5).map(|a| (a as f64, format!("{}", a))).collect()
}

fn kind_color(k: Kind) -> Color32 {
    match k {
        Kind::Uniform => PRIMARY,
        Kind::Planted => GREEN,
    }
}

fn group_color(g: &str) -> Color32 {
    match g {
        "uniform" => PRIMARY,
        "planted" => GREEN,
        "null·uniform" => Color32::from_rgb(0x8A, 0x9B, 0xA8),
        _ => Color32::from_rgb(0x6B, 0x7F, 0x5F),
    }
}

// ------------------------------------------------------------------ app ---

impl App {
    pub(crate) fn dataset(&self) -> Option<&Dataset> {
        if let Some(j) = &self.jobs.running {
            if j.spec.n == self.s.key.n {
                return Some(&j.dataset);
            }
        }
        self.dataset.as_ref().filter(|d| d.n == self.s.key.n)
    }

    fn set_m(&mut self, m: f64) {
        if let Some(ex) = &self.explorer {
            self.s.mc = m.clamp(ex.m_start as f64, ex.m_end as f64);
            self.relax_frames = 240;
        }
    }

    // ------------------------------------------------------- controls ---
    pub(crate) fn controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("TOPOLOGY LAB").color(PRIMARY).strong().size(14.0));
            ui.separator();
            ui.label("n");
            egui::ComboBox::from_id_salt("n")
                .width(48.0)
                .selected_text(format!("{}", self.s.key.n))
                .show_ui(ui, |ui| {
                    for n in (8..=18).step_by(2) {
                        ui.selectable_value(&mut self.s.key.n, n, format!("{}", n));
                    }
                });
            egui::ComboBox::from_id_salt("kind")
                .width(80.0)
                .selected_text(self.s.key.kind.as_str())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.s.key.kind, Kind::Uniform, "uniform");
                    ui.selectable_value(&mut self.s.key.kind, Kind::Planted, "planted");
                });
            ui.label("seed");
            if ui.small_button("◀").clicked() {
                self.s.key.seed -= 1;
            }
            ui.add(egui::DragValue::new(&mut self.s.key.seed).speed(0.2));
            if ui.small_button("▶").clicked() {
                self.s.key.seed += 1;
            }
            ui.separator();
            let (lo, hi) = self.explorer.as_ref().map(|e| (e.m_start as f64, e.m_end as f64)).unwrap_or((0.0, 1.0));
            if ui.button("⏮").on_hover_text("rewind to the first prefix").clicked() {
                self.set_m(lo);
                self.playing = false;
            }
            let play = if self.playing { "⏸" } else { "▶" };
            if ui.button(play).on_hover_text("play / pause (space)").clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Space))
            {
                if !self.playing && self.s.mc >= hi {
                    self.set_m(lo);
                }
                self.playing = !self.playing;
            }
            let n = self.s.key.n as f64;
            // the slider works on whole clauses; playback moves mc continuously
            let shown = self.s.mc.floor();
            let mut mc = shown;
            let r = ui.add(
                egui::Slider::new(&mut mc, lo..=hi.max(lo + 1.0))
                    .step_by(1.0)
                    .custom_formatter(move |m, _| format!("m={:.0}  α={:.3}", m, m / n))
                    .custom_parser(move |s| s.trim().parse::<f64>().ok().map(|a| (a * n).round())),
            );
            if r.changed() && mc != shown {
                self.set_m(mc);
                self.playing = false;
            }
            ui.label("speed");
            ui.add(egui::DragValue::new(&mut self.s.speed).range(0.25..=40.0).speed(0.1).suffix(" cl/s"));
            ui.checkbox(&mut self.s.show_edges, "edges");
            ui.separator();
            ui.menu_button("view", |ui| {
                for (i, name) in PANEL_NAMES.iter().enumerate() {
                    ui.checkbox(&mut self.s.show[i], *name);
                }
                ui.separator();
                if ui.button("reset layout").clicked() {
                    ui.ctx().memory_mut(|m| *m = Default::default());
                    self.s.show = [true; 7];
                    self.s.camera = Default::default();
                }
            });
        });
    }

    // ------------------------------------------------- solution space ---
    pub(crate) fn space_panel(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        self.s.camera.handle(&resp, ui);
        let painter = ui.painter_at(rect);
        let Some(ex) = &self.explorer else {
            let msg = match (&self.explorer_err, &self.explorer_rx) {
                (Some(e), _) => e.clone(),
                (_, Some(_)) => "building solution space…".to_string(),
                _ => String::new(),
            };
            painter.text(rect.center(), Align2::CENTER_CENTER, msg, FontId::monospace(13.0), DIM);
            return;
        };
        let opts = SceneOpts { show_edges: self.s.show_edges, highlight_bar: self.selected_bar };
        let (sprites, lines) = render3d::build_scene(ex, self.s.mc, &opts);
        render3d::paint(ui, rect, &self.s.camera, sprites, lines);
        theme::scanlines(&painter, rect);
        let m = self.s.mc.floor() as usize;
        let bc = &ex.barcode;
        let b2 = if bc.max_exact_dim >= 2 { format!("{}", bc.betti_at(2, m)) } else { "—".into() };
        let lines = [
            (format!("{} n={} seed={}", ex.key.kind.as_str(), ex.key.n, ex.key.seed), TEXT),
            (format!("m={:<4} α={:.3}", m, m as f64 / ex.key.n as f64), PRIMARY),
            (format!("|S|={}", ex.size_at(m)), TEXT),
            (format!("β0={}  clusters", bc.betti_at(0, m)), PRIMARY),
            (format!("β1={}  cycles", bc.betti_at(1, m)), AMBER),
            (format!("β2={}", b2), GREEN),
        ];
        let mut y = rect.top() + 8.0;
        for (t, c) in lines {
            painter.text(pos2(rect.left() + 10.0, y), Align2::LEFT_TOP, t, FontId::monospace(12.0), c);
            y += 16.0;
        }
        let in_window = (HARD_WINDOW.0..=HARD_WINDOW.1).contains(&(m as f64 / ex.key.n as f64));
        if in_window {
            painter.text(pos2(rect.left() + 10.0, y + 4.0), Align2::LEFT_TOP, "▲ HARD WINDOW 3.5–4.5", FontId::monospace(11.0), AMBER);
        }
        let foot = format!(
            "K(m) ⊆ Q_{} · m={}..{} · build {:.0} ms · drag orbit, scroll zoom · colour: cluster · amber: H₁ basis · red: removed by next clause",
            ex.key.n, ex.m_start, ex.m_end, ex.build_ms
        );
        painter.text(pos2(rect.left() + 10.0, rect.bottom() - 8.0), Align2::LEFT_BOTTOM, foot, FontId::monospace(9.5), DIM);
        painter.rect_stroke(rect, 0.0, theme::border(), StrokeKind::Inside);
    }

    // ------------------------------------------------------- lifecycle ---
    pub(crate) fn lifecycle_panel(&mut self, ui: &mut egui::Ui) {
        theme::heading(ui, "Lifecycle · β vs α");
        let kind = self.s.key.kind;
        let ds = self.dataset();
        let (curve, null_curve, nfam) = match ds {
            Some(d) => {
                let g = if kind == Kind::Uniform { "uniform" } else { "planted" };
                let ng = if kind == Kind::Uniform { "null·uniform" } else { "null·planted" };
                (d.agg.curves.get(g).cloned(), d.agg.curves.get(ng).cloned(), d.agg.curves.get(g).map_or(0, |c| c.families))
            }
            None => (None, None, 0),
        };
        let mut fam: [Vec<(f64, f64)>; 3] = Default::default();
        let mut exact2 = false;
        if let Some(ex) = &self.explorer {
            exact2 = ex.barcode.max_exact_dim >= 2;
            for a in lifecycle_alphas() {
                let m = py_round(a * ex.key.n as f64) as usize;
                if m < ex.m_start || m > ex.m_end {
                    continue;
                }
                for (d, f) in fam.iter_mut().enumerate() {
                    f.push((a, ex.barcode.betti_at(d as u8, m) as f64));
                }
            }
        }
        let alpha_now = self.s.mc / self.s.key.n as f64;
        let mut clicked = None;
        let h = ((ui.available_height() - 40.0) / 3.0).clamp(70.0, 160.0);
        for d in 0..3 {
            let mut series = Vec::new();
            if let Some(c) = &null_curve {
                let ys = [&c.b0, &c.b1, &c.b2][d];
                series.push(Series {
                    name: "null".into(),
                    color: group_color("null·uniform"),
                    pts: c.alpha.iter().copied().zip(ys.iter().copied()).collect(),
                    dashed: true,
                    width: 1.0,
                });
            }
            if let Some(c) = &curve {
                let ys = [&c.b0, &c.b1, &c.b2][d];
                series.push(Series {
                    name: format!("mean·{}", nfam),
                    color: kind_color(kind),
                    pts: c.alpha.iter().copied().zip(ys.iter().copied()).collect(),
                    dashed: false,
                    width: 1.6,
                });
            }
            if d < 2 || exact2 {
                series.push(Series { name: format!("seed {}", self.s.key.seed), color: AMBER, pts: fam[d].clone(), dashed: false, width: 1.3 });
            }
            let title = ["β0  components", "β1  cycles (cubical)", "β2  voids"][d];
            let log = d == 0 || d == 1;
            if let Some(x) = chart(
                ui,
                h,
                (1.0, 5.0),
                &series,
                &ChartOpts { title, band: Some(HARD_WINDOW), vline: Some(alpha_now), x_ticks: alpha_ticks(), log_y: log, ..Default::default() },
            ) {
                clicked = Some(x);
            }
        }
        ui.label(
            RichText::new(match ds {
                Some(d) => format!("means over {} ({} families of this kind); y: log(1+β) for β0, β1", d.label, nfam),
                None => "no dataset for this n — queue a run in the Job Console".into(),
            })
            .size(9.5)
            .color(DIM),
        );
        if let Some(a) = clicked {
            self.set_m((a * self.s.key.n as f64).round());
            self.playing = false;
        }
    }

    // --------------------------------------------------------- barcode ---
    pub(crate) fn barcode_panel(&mut self, ui: &mut egui::Ui) {
        let Some(ex) = &self.explorer else {
            theme::heading(ui, "Barcode");
            return;
        };
        let bc = &ex.barcode;
        let mut order: Vec<usize> = (0..bc.bars.len()).collect();
        let len = |i: usize| bc.bars[i].death_m.unwrap_or(ex.m_end + 1) - bc.bars[i].birth_m;
        order.sort_by(|&a, &b| bc.bars[a].dim.cmp(&bc.bars[b].dim).then(len(b).cmp(&len(a))).then(a.cmp(&b)));
        // short dimension-0 bars are numerous; show the longest per dimension
        let mut shown = Vec::new();
        let mut hidden = 0usize;
        let mut per_dim = [0usize; 3];
        for &i in &order {
            let d = bc.bars[i].dim as usize;
            if per_dim[d] < 60 {
                per_dim[d] += 1;
                shown.push(i);
            } else {
                hidden += 1;
            }
        }
        let counts = [0u8, 1, 2].map(|d| bc.bars.iter().filter(|b| b.dim == d).count());
        ui.horizontal(|ui| {
            theme::heading(ui, "Barcode · persistence in α");
            ui.label(
                RichText::new(format!(
                    "H0 {} · H1 {} · H2 {}{}",
                    counts[0],
                    counts[1],
                    if bc.max_exact_dim >= 2 { counts[2].to_string() } else { "n/a".into() },
                    if hidden > 0 { format!(" · {} short bars hidden", hidden) } else { String::new() }
                ))
                .size(10.0)
                .color(DIM),
            );
        });
        let avail = ui.available_size();
        let (resp, painter) = ui.allocate_painter(vec2(avail.x, avail.y - 2.0), Sense::click());
        let rect = resp.rect;
        let plot = Rect::from_min_max(pos2(rect.left() + 26.0, rect.top() + 2.0), pos2(rect.right() - 4.0, rect.bottom() - 14.0));
        let (m0, m1) = (ex.m_start as f32, (ex.m_end + 1) as f32);
        let xm = |m: f32| plot.left() + (m - m0) / (m1 - m0) * plot.width();
        let row_h = (plot.height() / shown.len().max(1) as f32).clamp(1.5, 9.0);
        let small = FontId::monospace(9.5);
        let n = ex.key.n as f32;
        for a in 1..=5 {
            let m = a as f32 * n;
            if m >= m0 && m <= m1 {
                painter.vline(xm(m), plot.y_range(), Stroke::new(1.0, GRID));
                painter.text(pos2(xm(m), plot.bottom() + 2.0), Align2::CENTER_TOP, format!("α={}", a), small.clone(), DIM);
            }
        }
        let band = Rect::from_min_max(pos2(xm(HARD_WINDOW.0 as f32 * n), plot.top()), pos2(xm(HARD_WINDOW.1 as f32 * n), plot.bottom()));
        painter.rect_filled(band, 0.0, AMBER.gamma_multiply(0.06));
        let pointer = resp.hover_pos();
        let mut hovered = None;
        let mut last_dim = 255u8;
        for (row, &i) in shown.iter().enumerate() {
            let b = &bc.bars[i];
            let y = plot.top() + row as f32 * row_h + row_h * 0.5;
            if b.dim != last_dim {
                last_dim = b.dim;
                painter.text(pos2(rect.left() + 2.0, y), Align2::LEFT_CENTER, format!("H{}", b.dim), small.clone(), DIM);
            }
            let x0 = xm(b.birth_m as f32);
            let x1 = xm(b.death_m.map_or(m1, |d| d as f32));
            let c = [PRIMARY, AMBER, GREEN][b.dim as usize];
            let sel = self.selected_bar == Some(i);
            let w = (row_h * 0.7).max(1.0);
            let col = if sel { Color32::WHITE } else { c.gamma_multiply(0.85) };
            painter.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(w, col));
            if b.birth_censored {
                painter.text(pos2(x0 + 1.0, y), Align2::LEFT_CENTER, "‹", small.clone(), DIM);
            }
            if b.death_m.is_none() {
                painter.text(pos2(x1 - 1.0, y), Align2::RIGHT_CENTER, "›", small.clone(), DIM);
            }
            if let Some(p) = pointer {
                if (p.y - y).abs() <= row_h * 0.5 + 0.5 && p.x >= x0 - 2.0 && p.x <= x1 + 2.0 {
                    hovered = Some(i);
                }
            }
        }
        painter.vline(xm(self.s.mc as f32), plot.y_range(), Stroke::new(1.0, PRIMARY));
        if let Some(i) = hovered {
            let b = &bc.bars[i];
            let txt = format!(
                "H{} bar: born m={}{} (α={:.2}), dies {}{}",
                b.dim,
                b.birth_m,
                if b.birth_censored { " or earlier" } else { "" },
                b.birth_m as f32 / n,
                b.death_m.map_or("never (still alive at α=5)".to_string(), |d| format!("m={} (α={:.2})", d, d as f32 / n)),
                if b.dim == 1 { " · click: show its cycle" } else { "" }
            );
            painter.text(pos2(plot.right() - 4.0, plot.top() + 2.0), Align2::RIGHT_TOP, txt, small.clone(), TEXT);
        }
        if resp.clicked() {
            if let Some(i) = hovered {
                self.selected_bar = Some(i);
                let b = &self.explorer.as_ref().unwrap().barcode.bars[i];
                let m = b.birth_m as f64;
                self.set_m(m);
                self.playing = false;
            } else {
                self.selected_bar = None;
            }
        }
    }

    // ----------------------------------------------------- clause flow ---
    pub(crate) fn clause_flow_panel(&mut self, ui: &mut egui::Ui) {
        theme::heading(ui, "Clause Flow");
        let Some(ex) = &self.explorer else { return };
        let n = ex.key.n as f64;
        let m = self.s.mc.floor() as usize;
        let sizes: Vec<(f64, f64)> = (ex.m_start..=ex.m_end).map(|j| (j as f64, ex.size_at(j) as f64)).collect();
        let b0: Vec<(f64, f64)> = (ex.m_start..=ex.m_end).map(|j| (j as f64, ex.barcode.betti_at(0, j) as f64)).collect();
        let b1: Vec<(f64, f64)> = (ex.m_start..=ex.m_end).map(|j| (j as f64, ex.barcode.betti_at(1, j) as f64)).collect();
        let ticks = (1..=5).map(|a| (a as f64 * n, format!("α={}", a))).collect();
        let clicked = chart(
            ui,
            92.0,
            (ex.m_start as f64, ex.m_end as f64),
            &[
                Series { name: "|S|".into(), color: TEXT.gamma_multiply(0.7), pts: sizes, dashed: false, width: 1.0 },
                Series { name: "β0".into(), color: PRIMARY, pts: b0, dashed: false, width: 1.2 },
                Series { name: "β1".into(), color: AMBER, pts: b1, dashed: false, width: 1.2 },
            ],
            &ChartOpts { title: "per clause (log 1+y)", band: Some((HARD_WINDOW.0 * n, HARD_WINDOW.1 * n)), vline: Some(self.s.mc), x_ticks: ticks, log_y: true, ..Default::default() },
        );
        let mut jump = clicked.map(|x| x.round());
        let lo = m.saturating_sub(5).max(ex.m_start.saturating_sub(1));
        let hi = (m + 6).min(ex.m_end);
        egui::ScrollArea::vertical().id_salt("clauses").show(ui, |ui| {
            for j in lo..hi {
                // clause j is the (j+1)-th clause: it takes S(j) to S(j+1)
                let c = &ex.stream.clauses[j];
                let killed = ex.killed_by(j);
                let current = j + 1 == m;
                let future = j + 1 > m;
                let col = if current {
                    PRIMARY
                } else if future {
                    DIM
                } else {
                    TEXT
                };
                let kc = if killed > 0 { DANGER } else { DIM };
                let r = ui
                    .horizontal(|ui| {
                        ui.label(RichText::new(format!("{:>3}", j + 1)).color(DIM));
                        ui.label(RichText::new(format!("{:<26}", clause_text(c))).color(col));
                        ui.label(RichText::new(format!("−{:<5}", killed)).color(kc));
                        let frac = if ex.size_at(j) > 0 { killed as f32 / ex.size_at(j) as f32 } else { 0.0 };
                        let (r, p) = ui.allocate_painter(vec2(80.0, 8.0), Sense::hover());
                        p.rect_filled(Rect::from_min_size(r.rect.min, vec2(80.0 * frac, 8.0)), 0.0, kc.gamma_multiply(0.6));
                    })
                    .response
                    .interact(Sense::click());
                if r.clicked() {
                    jump = Some((j + 1) as f64);
                }
            }
        });
        if let Some(mm) = jump {
            self.set_m(mm);
            self.playing = false;
        }
    }

    // ----------------------------------------------------- job console ---
    pub(crate) fn console_panel(&mut self, ui: &mut egui::Ui) {
        theme::heading(ui, "Job Console");
        let sys = &self.sys;
        ui.label(
            RichText::new(format!(
                "CPU {:>5.1}% ({} cores)  RAM {:.1}/{:.1} GB  app {:.0} MB",
                sys.cpu,
                sys.cores,
                sys.mem_used as f64 / 1e9,
                sys.mem_total as f64 / 1e9,
                sys.proc_mem as f64 / 1e6
            ))
            .size(10.5),
        );
        ui.label(RichText::new(format!("ui {:.2} ms/frame · max {:.1} ms", self.ui_ms, self.ui_ms_max)).size(10.0).color(DIM));
        let (bar_cpu, p) = ui.allocate_painter(vec2(ui.available_width(), 4.0), Sense::hover());
        p.rect_filled(bar_cpu.rect, 0.0, GRID);
        p.rect_filled(Rect::from_min_size(bar_cpu.rect.min, vec2(bar_cpu.rect.width() * sys.cpu / 100.0, 4.0)), 0.0, PRIMARY.gamma_multiply(0.7));
        ui.add_space(4.0);
        egui::Grid::new("jobspec").num_columns(2).spacing([8.0, 3.0]).show(ui, |ui| {
            let j = &mut self.s.job;
            ui.label("n");
            ui.add(egui::DragValue::new(&mut j.n).range(6..=20));
            ui.end_row();
            ui.label("families/kind");
            ui.add(egui::DragValue::new(&mut j.families_per_kind).range(1..=1000));
            ui.end_row();
            ui.label("null reps");
            ui.add(egui::DragValue::new(&mut j.null_reps).range(0..=16));
            ui.end_row();
            ui.label("threads");
            ui.add(egui::DragValue::new(&mut j.threads).range(0..=64).custom_formatter(|v, _| if v == 0.0 { "auto".into() } else { format!("{}", v) }));
            ui.end_row();
            ui.label("extras");
            ui.checkbox(&mut j.extras, "WalkSAT · SP · overlaps");
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button("queue run").clicked() {
                let spec = self.s.job.clone();
                self.jobs.push_log(format!("queued {}", spec.label()));
                self.jobs.queue.push_back(spec);
            }
            if self.jobs.running.is_some() && ui.button(RichText::new("cancel").color(DANGER)).clicked() {
                self.jobs.running.as_ref().unwrap().cancel();
            }
            if ui.button("load saved").on_hover_text("results/rust/n{n}_f100.families.jsonl").clicked() {
                self.request_dataset(true);
            }
        });
        if let Some(job) = &self.jobs.running {
            ui.label(RichText::new(format!("▶ {}", job.spec.label())).color(PRIMARY));
            let eta = job.eta_secs().map_or("—".into(), |s| format!("{:.0}s", s));
            ui.add(
                egui::ProgressBar::new(job.progress())
                    .desired_height(10.0)
                    .fill(PRIMARY.gamma_multiply(0.6))
                    .text(RichText::new(format!("{}/{} fam · ETA {}", job.done, job.total, eta)).size(10.0)),
            );
            ui.label(
                RichText::new(format!(
                    "{} rows · {:.0}s · working: {}",
                    job.rows,
                    job.started.elapsed().as_secs_f64(),
                    job.current.iter().take(6).map(|c| format!("{}#{}", c.1.as_str().chars().next().unwrap(), c.2)).collect::<Vec<_>>().join(" ")
                ))
                .size(10.0)
                .color(DIM),
            );
        }
        if !self.jobs.queue.is_empty() {
            ui.label(RichText::new(format!("queue ({})", self.jobs.queue.len())).color(DIM));
            for q in &self.jobs.queue {
                ui.label(RichText::new(format!("  · {}", q.label())).size(10.0));
            }
        }
        for h in self.jobs.history.iter().rev().take(4) {
            ui.label(RichText::new(format!("✓ {}", h)).size(10.0).color(GREEN.gamma_multiply(0.8)));
        }
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("log").max_height(ui.available_height().max(40.0)).stick_to_bottom(true).show(ui, |ui| {
            for l in &self.jobs.log {
                let c = if l.starts_with("ERROR") || l.starts_with("WARNING") { DANGER } else { DIM };
                ui.label(RichText::new(l).size(10.0).color(c));
            }
        });
    }

    // ----------------------------------------------- certificate status ---
    pub(crate) fn cert_panel(&mut self, ui: &mut egui::Ui) {
        theme::heading(ui, "Certificate Status");
        let Some(ex) = &self.explorer else { return };
        let m = self.s.mc.floor() as usize;
        let id = cert_id(ex.key.n, ex.key.kind.as_str(), ex.key.seed, m);
        let batch = self.cert.batch_status(&id).cloned();
        let (badge, color, detail) = match (&self.cert.current, &batch) {
            (Status::Verified { id: cid, claim, source, ms }, _) if *cid == id => (
                "LEAN VERIFIED",
                GREEN,
                format!("|S|={} β0={} β1={} β2={} · {} · {:.0} ms", claim.n_solutions, claim.beta0, claim.beta1, claim.beta2, source, ms),
            ),
            (Status::Pending { id: cid, stage }, _) if *cid == id => ("PENDING", AMBER, format!("{} …", stage)),
            (Status::Failed { id: cid, reason }, _) if *cid == id => ("FAILED", DANGER, reason.clone()),
            (_, Some((st, dir))) if st == "verified" => ("LEAN VERIFIED", GREEN, format!("in batch results/certs/{}", dir)),
            (_, Some((st, dir))) => ("FAILED", DANGER, format!("{} (batch {})", st, dir)),
            (Status::Unavailable(r), _) => ("UNAVAILABLE", DANGER, r.clone()),
            _ => ("NOT CERTIFIED", DIM, "this prefix has no certificate yet".into()),
        };
        ui.horizontal(|ui| {
            let g = ui.painter().layout_no_wrap(format!(" {} ", badge), FontId::monospace(12.0), color);
            let (r, p) = ui.allocate_painter(g.size() + vec2(6.0, 4.0), Sense::hover());
            p.rect_filled(r.rect, 2.0, color.gamma_multiply(0.15));
            p.rect_stroke(r.rect, 2.0, Stroke::new(1.0, color), StrokeKind::Inside);
            p.galley(r.rect.min + vec2(3.0, 2.0), g, color);
            ui.label(RichText::new(&id).size(10.0).color(DIM));
        });
        ui.label(RichText::new(detail).size(10.0));
        let can = ex.key.n <= 16 && !self.cert.busy();
        if ui
            .add_enabled(can, egui::Button::new("certify this prefix"))
            .on_hover_text("Rust builds the certificate, Rust and Lean (tlabverify) both check it")
            .clicked()
        {
            let clauses = ex.stream.clauses[..m].to_vec();
            self.cert.certify(id, ex.key.n, clauses);
        }
        ui.add_space(4.0);
        for b in &self.cert.batches {
            let c = if b.total > 0 && b.verified == b.total { GREEN } else if b.failed > 0 { DANGER } else { AMBER };
            ui.label(RichText::new(format!("{:<12} {}/{} lean-verified, {} failed", b.dir, b.verified, b.total, b.failed)).size(10.5).color(c));
            if let Some(l) = &b.level_c {
                ui.label(RichText::new(format!("  level C: {}", l)).size(9.5).color(DIM));
            }
        }
        if self.cert.lean_bin.is_none() {
            ui.label(RichText::new("lean checker not built (lean/: lake build)").size(10.0).color(DANGER));
        }
    }

    // ------------------------------------------------------ comparison ---
    pub(crate) fn comparison_panel(&mut self, ui: &mut egui::Ui) {
        theme::heading(ui, "Comparison · uniform vs planted vs null");
        let Some(ds) = self.dataset() else {
            ui.label(RichText::new("no dataset for this n").color(DIM));
            return;
        };
        let alpha_now = self.s.mc / self.s.key.n as f64;
        let mut series = Vec::new();
        for g in GROUPS {
            if let Some(c) = ds.agg.curves.get(g) {
                if c.alpha.is_empty() {
                    continue;
                }
                series.push(Series {
                    name: g.into(),
                    color: group_color(g),
                    pts: c.alpha.iter().copied().zip(c.p_b1.iter().copied()).collect(),
                    dashed: g.starts_with("null"),
                    width: if g.starts_with("null") { 1.0 } else { 1.6 },
                });
            }
        }
        let h = (ui.available_height() - 110.0).clamp(80.0, 200.0);
        if let Some(a) = chart(
            ui,
            h,
            (1.0, 5.0),
            &series,
            &ChartOpts { title: "P(β1 > 0)", band: Some(HARD_WINDOW), vline: Some(alpha_now), x_ticks: alpha_ticks(), y_max: Some(1.0), ..Default::default() },
        ) {
            let n = self.s.key.n as f64;
            self.set_m((a * n).round());
            self.playing = false;
        }
        let ds = self.dataset().unwrap();
        let cols = ["success", "fail_order", "no_signal"];
        egui::Grid::new("verdicts").num_columns(6).spacing([10.0, 2.0]).show(ui, |ui| {
            ui.label(RichText::new("verdict").color(DIM).size(10.0));
            for c in cols {
                ui.label(RichText::new(c).color(theme::verdict_color(c)).size(10.0));
            }
            ui.label(RichText::new("other").color(DANGER).size(10.0));
            ui.label(RichText::new("N").color(DIM).size(10.0));
            ui.end_row();
            for g in GROUPS {
                let Some(v) = ds.agg.verdicts.get(g) else { continue };
                let total: usize = v.values().sum();
                ui.label(RichText::new(g).color(group_color(g)).size(10.5));
                for c in cols {
                    let k = v.get(c).copied().unwrap_or(0);
                    ui.label(RichText::new(format!("{:>4} {:>3.0}%", k, 100.0 * k as f64 / total.max(1) as f64)).size(10.5));
                }
                let other = total - cols.iter().map(|c| v.get(*c).copied().unwrap_or(0)).sum::<usize>();
                ui.label(RichText::new(format!("{:>3}", other)).size(10.5));
                ui.label(RichText::new(format!("{:>4}", total)).size(10.5));
                ui.end_row();
            }
        });
        ui.label(
            RichText::new("A pattern counts as a finding only if it separates real streams from the size-matched null (§7). No complexity-class claim is made.")
                .size(9.5)
                .color(DIM),
        );
    }
}

pub const PANEL_NAMES: [&str; 7] = ["solution space", "lifecycle", "barcode", "clause flow", "job console", "certificate", "comparison"];
