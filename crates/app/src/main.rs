//! TOPOLOGY LAB control room (update.md §3): egui + wgpu.
//!
//! Usage: `tlab-app [--n N] [--kind uniform|planted] [--seed S] [--alpha A]
//!                  [--play] [--queue] [--select-bar] [--certify] [--screenshot out.bmp]`
//! (`--queue`, `--select-bar`, `--certify` and `--screenshot` exist for
//! scripted checks: they queue a run, select the longest live H₁ bar, certify
//! the current prefix with Lean, and save a BMP screenshot then quit.)
//! Run from the repository root (or anywhere below it) so that
//! `results/` and `lean/` are found.

mod certify;
mod explorer;
mod jobs;
mod panels;
mod render3d;
mod theme;

use eframe::egui;
use explorer::{Explorer, Key};
use jobs::{Dataset, JobQueue, JobSpec, SysLoad};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use tlab_core::Kind;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Settings {
    key: Key,
    mc: f64,
    speed: f64,
    show_edges: bool,
    show: [bool; 7],
    camera: render3d::Camera,
    job: JobSpec,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            key: Key { n: 14, kind: Kind::Uniform, seed: 1000 },
            mc: 0.0,
            speed: 4.0,
            show_edges: true,
            show: [true; 7],
            camera: Default::default(),
            job: JobSpec::default(),
        }
    }
}

#[derive(Default)]
struct Cli {
    screenshot: Option<PathBuf>,
    alpha: Option<f64>,
    play: bool,
    queue: bool,
    bar: bool,
    certify: bool,
}

pub struct App {
    s: Settings,
    playing: bool,
    relax_frames: u32,
    explorer: Option<Explorer>,
    explorer_rx: Option<(Key, Receiver<Result<Explorer, String>>)>,
    explorer_err: Option<String>,
    pending_alpha: Option<f64>,
    selected_bar: Option<usize>,
    dataset: Option<Dataset>,
    dataset_rx: Option<(u32, Receiver<Result<Dataset, String>>)>,
    dataset_tried: Option<u32>,
    jobs: JobQueue,
    sys: SysLoad,
    cert: certify::Certifier,
    root: PathBuf,
    last_time: Option<f64>,
    cli: Cli,
    frames: u64,
    shot_sent: bool,
    /// CPU time of `ui()` per frame (ms): recent EMA, max, and samples while a run is live
    ui_ms: f64,
    ui_ms_max: f64,
    ui_ms_live: Vec<f64>,
    /// wall-clock frame intervals (ms) while a run is live
    dt_live: Vec<f64>,
}

impl App {
    fn new(s: Settings, cli: Cli) -> Self {
        let root = certify::find_root();
        let mut app = App {
            s,
            playing: cli.play,
            relax_frames: 240,
            explorer: None,
            explorer_rx: None,
            explorer_err: None,
            pending_alpha: cli.alpha,
            selected_bar: None,
            dataset: None,
            dataset_rx: None,
            dataset_tried: None,
            jobs: JobQueue::new(),
            sys: SysLoad::new(),
            cert: certify::Certifier::new(root.clone()),
            root,
            last_time: None,
            cli,
            frames: 0,
            shot_sent: false,
            ui_ms: 0.0,
            ui_ms_max: 0.0,
            ui_ms_live: Vec::new(),
            dt_live: Vec::new(),
        };
        if app.cli.queue {
            let spec = JobSpec { n: app.s.key.n, families_per_kind: 40, null_reps: 2, ..app.s.job.clone() };
            app.jobs.queue.push_back(spec);
        }
        app.jobs.push_log(format!("root: {}", app.root.display()));
        app
    }

    fn request_dataset(&mut self, force: bool) {
        let n = self.s.key.n;
        if !force && (self.dataset_tried == Some(n) || self.dataset_rx.is_some()) {
            return;
        }
        self.dataset_tried = Some(n);
        let path = jobs::dataset_path(&self.root, n);
        if path.exists() {
            self.jobs.push_log(format!("loading {}", path.display()));
            self.dataset_rx = Some((n, jobs::load_dataset(path, n)));
        } else {
            self.jobs.push_log(format!("no saved run for n={} ({})", n, path.display()));
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        // explorer
        if let Some((key, rx)) = &self.explorer_rx {
            if let Ok(r) = rx.try_recv() {
                let key = *key;
                self.explorer_rx = None;
                match r {
                    Ok(ex) => {
                        let alpha = self.pending_alpha.take();
                        self.s.mc = match alpha {
                            Some(a) => (a * key.n as f64).round(),
                            None => self.s.mc,
                        }
                        .clamp(ex.m_start as f64, ex.m_end as f64);
                        self.explorer = Some(ex);
                        self.explorer_err = None;
                        self.selected_bar = None;
                        self.relax_frames = 240;
                    }
                    Err(e) => {
                        self.explorer = None;
                        self.explorer_err = Some(e);
                    }
                }
            }
        }
        let want = self.s.key;
        let have = self.explorer.as_ref().map(|e| e.key);
        let building = self.explorer_rx.as_ref().map(|(k, _)| *k);
        if have != Some(want) && building != Some(want) {
            if building.is_none() {
                if self.pending_alpha.is_none() {
                    if let Some(ex) = &self.explorer {
                        self.pending_alpha = Some(self.s.mc / ex.key.n as f64);
                    } else if self.s.mc > 0.0 {
                        self.pending_alpha = Some(self.s.mc / want.n as f64);
                    }
                }
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    let _ = tx.send(Explorer::build(want));
                });
                self.explorer_rx = Some((want, rx));
            }
        }
        // dataset
        if let Some((n, rx)) = &self.dataset_rx {
            if let Ok(r) = rx.try_recv() {
                let n = *n;
                self.dataset_rx = None;
                match r {
                    Ok(d) => {
                        self.jobs.push_log(format!("loaded {} families for n={}", d.records.len(), n));
                        self.dataset = Some(d);
                    }
                    Err(e) => self.jobs.push_log(format!("ERROR loading dataset: {}", e)),
                }
            }
        }
        if self.dataset.as_ref().map(|d| d.n) != Some(self.s.key.n) {
            self.request_dataset(false);
        }
        if let Some(d) = self.jobs.tick(&self.root) {
            if !d.records.is_empty() {
                self.dataset = Some(d);
            }
        }
        self.cert.poll();
        self.sys.tick();
        // playback, in clauses per second
        let now = ctx.input(|i| i.time);
        let dt = self.last_time.map_or(0.0, |t| (now - t).min(0.1));
        self.last_time = Some(now);
        if let Some(ex) = &mut self.explorer {
            if self.playing {
                self.s.mc += self.s.speed * dt;
                if self.s.mc >= ex.m_end as f64 {
                    self.s.mc = ex.m_end as f64;
                    self.playing = false;
                }
                self.relax_frames = 240;
            }
            self.s.mc = self.s.mc.clamp(ex.m_start as f64, ex.m_end as f64);
            let m = self.s.mc.floor() as usize;
            ex.update_structure(m);
            if self.relax_frames > 0 {
                ex.relax(m, 2);
                self.relax_frames -= 1;
            }
        }
    }

    fn busy(&self) -> bool {
        self.playing
            || self.relax_frames > 0
            || self.explorer_rx.is_some()
            || self.dataset_rx.is_some()
            || self.jobs.running.is_some()
            || !self.jobs.queue.is_empty()
            || self.cert.busy()
    }

    fn screenshot(&mut self, ui: &mut egui::Ui) {
        let Some(path) = self.cli.screenshot.clone() else { return };
        let ready = self.explorer.is_some() && self.explorer_rx.is_none() && self.dataset_rx.is_none();
        if self.cli.certify && ready && matches!(self.cert.current, certify::Status::Idle) {
            let ex = self.explorer.as_ref().unwrap();
            let m = self.s.mc.floor() as usize;
            let id = certify::cert_id(ex.key.n, ex.key.kind.as_str(), ex.key.seed, m);
            self.cert.certify(id, ex.key.n, ex.stream.clauses[..m].to_vec());
        }
        let cert_ok = !self.cli.certify || !(self.cert.busy() || matches!(self.cert.current, certify::Status::Idle));
        let ready = ready && cert_ok;
        // with --queue, shoot after the run has finished so the frame-time
        // statistics cover the whole run
        let jobs_ok = !self.cli.queue || !self.jobs.history.is_empty();
        if !self.shot_sent && ready && jobs_ok && self.frames > 90 {
            if self.cli.bar {
                // select the longest H1 bar alive at the current prefix, for the screenshot
                if let Some(ex) = &self.explorer {
                    let m = self.s.mc.floor() as usize;
                    self.selected_bar = ex.bars_alive(1, m).max_by_key(|&i| ex.barcode.bars[i].death_m.unwrap_or(usize::MAX) - ex.barcode.bars[i].birth_m);
                }
            }
            self.shot_sent = true;
            let live = &mut self.ui_ms_live;
            if !live.is_empty() {
                live.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let p = |q: f64| live[((live.len() - 1) as f64 * q) as usize];
                eprintln!(
                    "ui() cpu time while a run was live: {} frames, median {:.2} ms, p99 {:.2} ms, max {:.2} ms",
                    live.len(),
                    p(0.5),
                    p(0.99),
                    live[live.len() - 1]
                );
            }
            let dt = &mut self.dt_live;
            if !dt.is_empty() {
                dt.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let slow = dt.iter().filter(|&&d| d > 25.0).count();
                eprintln!(
                    "frame interval while a run was live: median {:.2} ms, p99 {:.2} ms, max {:.2} ms, {} of {} frames > 25 ms",
                    dt[dt.len() / 2],
                    dt[((dt.len() - 1) as f64 * 0.99) as usize],
                    dt[dt.len() - 1],
                    slow,
                    dt.len()
                );
            }
            eprintln!("ui() cpu time overall: ema {:.2} ms, max {:.2} ms over {} frames", self.ui_ms, self.ui_ms_max, self.frames);
            let ctx = ui.ctx().clone();
            let cb = egui::ScreenshotCallback::new(move |img| {
                match write_bmp(&path, &img) {
                    Ok(()) => eprintln!("screenshot written to {}", path.display()),
                    Err(e) => eprintln!("screenshot failed: {}", e),
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                ctx.request_repaint();
            });
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
        }
    }
}

/// Uncompressed 24-bit BMP (no image crate needed).
fn write_bmp(path: &std::path::Path, img: &egui::ColorImage) -> std::io::Result<()> {
    let [w, h] = img.resolution();
    let pixels = img.pixels();
    let row = (w * 3).div_ceil(4) * 4;
    let size = 54 + row * h;
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(w as i32).to_le_bytes());
    b.extend_from_slice(&(h as i32).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&24u16.to_le_bytes());
    b.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let c = pixels[y * w + x];
            b.extend_from_slice(&[c.b(), c.g(), c.r()]);
        }
        b.resize(b.len() + row - w * 3, 0);
    }
    std::fs::write(path, b)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let t0 = std::time::Instant::now();
        self.frames += 1;
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        let show = self.s.show;
        egui::Panel::top("controls").frame(theme::panel_frame()).show(ui, |ui| self.controls(ui));
        if show[4] || show[5] {
            egui::Panel::left("left").resizable(true).default_size(340.0).frame(theme::panel_frame()).show(ui, |ui| {
                if show[5] {
                    self.cert_panel(ui);
                    ui.separator();
                }
                if show[4] {
                    self.console_panel(ui);
                }
            });
        }
        if show[1] || show[6] {
            egui::Panel::right("right").resizable(true).default_size(420.0).frame(theme::panel_frame()).show(ui, |ui| {
                let total = ui.available_height();
                let w = ui.available_width();
                if show[1] {
                    let h = if show[6] { total * 0.6 } else { total };
                    ui.allocate_ui(egui::vec2(w, h), |ui| self.lifecycle_panel(ui));
                }
                if show[6] {
                    ui.separator();
                    self.comparison_panel(ui);
                }
            });
        }
        if show[2] || show[3] {
            egui::Panel::bottom("bottom").resizable(true).default_size(250.0).frame(theme::panel_frame()).show(ui, |ui| {
                if show[2] && show[3] {
                    ui.columns(2, |cols| {
                        self.barcode_panel(&mut cols[0]);
                        self.clause_flow_panel(&mut cols[1]);
                    });
                } else if show[2] {
                    self.barcode_panel(ui);
                } else {
                    self.clause_flow_panel(ui);
                }
            });
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            if show[0] {
                self.space_panel(ui);
            }
        });
        self.screenshot(ui);
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        if self.frames > 5 {
            // the first frames include font atlas and pipeline setup
            self.ui_ms = if self.ui_ms == 0.0 { ms } else { 0.95 * self.ui_ms + 0.05 * ms };
            self.ui_ms_max = self.ui_ms_max.max(ms);
            if self.jobs.running.is_some() && self.ui_ms_live.len() < 100_000 {
                self.ui_ms_live.push(ms);
                let dt = ctx.input(|i| i.unstable_dt) as f64 * 1e3;
                if dt > 25.0 {
                    let done = self.jobs.running.as_ref().map_or(0, |j| j.done);
                    eprintln!("slow frame {}: interval {:.1} ms, ui {:.2} ms, families done {}", self.frames, dt, ms, done);
                }
                self.dt_live.push(dt);
            }
        }
        if self.busy() || self.cli.screenshot.is_some() {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.s);
    }
}

fn parse_cli() -> (Cli, Option<Key>) {
    let mut cli = Cli::default();
    let mut key: Option<Key> = None;
    let mut k = Key { n: 14, kind: Kind::Uniform, seed: 1000 };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--n" => {
                k.n = args.next().and_then(|v| v.parse().ok()).expect("--n N");
                key = Some(k);
            }
            "--kind" => {
                k.kind = args.next().and_then(|v| Kind::parse(&v)).expect("--kind uniform|planted");
                key = Some(k);
            }
            "--seed" => {
                k.seed = args.next().and_then(|v| v.parse().ok()).expect("--seed S");
                key = Some(k);
            }
            "--alpha" => cli.alpha = args.next().and_then(|v| v.parse().ok()),
            "--play" => cli.play = true,
            "--queue" => cli.queue = true,
            "--select-bar" => cli.bar = true,
            "--certify" => cli.certify = true,
            "--screenshot" => cli.screenshot = args.next().map(PathBuf::from),
            "-h" | "--help" => {
                println!("tlab-app [--n N] [--kind uniform|planted] [--seed S] [--alpha A] [--play] [--queue] [--select-bar] [--certify] [--screenshot out.bmp]");
                std::process::exit(0);
            }
            other => {
                eprintln!("unknown argument {}", other);
                std::process::exit(2);
            }
        }
    }
    (cli, key)
}

fn main() -> eframe::Result {
    let (cli, key) = parse_cli();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TOPOLOGY LAB")
            .with_inner_size([1680.0, 1020.0])
            .with_min_inner_size([1100.0, 700.0]),
        ..Default::default()
    };
    eframe::run_native(
        "topology-lab",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            if let Some(rs) = cc.wgpu_render_state.as_ref() {
                render3d::init(rs);
            }
            let mut s: Settings = cc.storage.and_then(|st| eframe::get_value(st, eframe::APP_KEY)).unwrap_or_default();
            if let Some(k) = key {
                s.key = k;
            }
            if cli.screenshot.is_some() {
                // reproducible screenshots: default camera and panels
                s.camera = Default::default();
                s.show = [true; 7];
            }
            Ok(Box::new(App::new(s, cli)))
        }),
    )
}
