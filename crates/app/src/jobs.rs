//! Engine runs on worker threads, datasets (finished runs) and system load.
//!
//! The UI thread only drains channels, with a bounded amount of work per frame,
//! so a running experiment never blocks drawing.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Instant;
use tlab_core::Kind;
use tlab_engine::run::{read_checkpoint, AnalyzeOptsCfg};
use tlab_engine::{Event, FamilyRecord, RunConfig};

// ------------------------------------------------------------- dataset ---

#[derive(Clone, Default)]
pub struct Curve {
    pub alpha: Vec<f64>,
    pub b0: Vec<f64>,
    pub b1: Vec<f64>,
    pub b2: Vec<f64>,
    /// fraction of families with cubical β₁ > 0
    pub p_b1: Vec<f64>,
    pub families: usize,
}

#[derive(Default)]
struct Acc {
    n: f64,
    b0: f64,
    b1: f64,
    b2: f64,
    b2n: f64,
    pos: f64,
}

fn curve_from<'a>(points: impl Iterator<Item = (f64, usize, Option<usize>, Option<usize>)> + 'a, families: usize) -> Curve {
    let mut acc: BTreeMap<i64, (f64, Acc)> = BTreeMap::new();
    for (a, b0, b1, b2) in points {
        let e = acc.entry((a * 1000.0).round() as i64).or_insert((a, Acc::default()));
        let s = &mut e.1;
        s.n += 1.0;
        s.b0 += b0 as f64;
        let b1 = b1.unwrap_or(0);
        s.b1 += b1 as f64;
        if b1 > 0 {
            s.pos += 1.0;
        }
        if let Some(b2) = b2 {
            s.b2 += b2 as f64;
            s.b2n += 1.0;
        }
    }
    let mut c = Curve { families, ..Default::default() };
    for (_, (a, s)) in acc {
        c.alpha.push(a);
        c.b0.push(s.b0 / s.n);
        c.b1.push(s.b1 / s.n);
        c.b2.push(if s.b2n > 0.0 { s.b2 / s.b2n } else { f64::NAN });
        c.p_b1.push(s.pos / s.n);
    }
    c
}

/// The four populations compared in the UI.
pub const GROUPS: [&str; 4] = ["uniform", "planted", "null·uniform", "null·planted"];

#[derive(Clone, Default)]
pub struct Aggregates {
    pub curves: BTreeMap<&'static str, Curve>,
    pub verdicts: BTreeMap<&'static str, BTreeMap<String, usize>>,
}

pub struct Dataset {
    pub label: String,
    pub n: u32,
    pub records: BTreeMap<usize, FamilyRecord>,
    pub agg: Aggregates,
    dirty: bool,
}

impl Dataset {
    pub fn new(label: String, n: u32) -> Self {
        Dataset { label, n, records: BTreeMap::new(), agg: Aggregates::default(), dirty: true }
    }

    pub fn insert(&mut self, rec: FamilyRecord) {
        self.records.insert(rec.family_id, rec);
        self.dirty = true;
    }

    pub fn refresh(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let mut agg = Aggregates::default();
        for (gi, kind) in [Kind::Uniform, Kind::Planted].into_iter().enumerate() {
            let recs: Vec<&FamilyRecord> = self.records.values().filter(|r| r.kind == kind).collect();
            let real = curve_from(
                recs.iter().flat_map(|r| r.rows.iter().map(|w| (w.alpha_target, w.beta0, w.cubical_beta1, w.beta2))),
                recs.len(),
            );
            let nulls = recs.iter().map(|r| r.null_scores.len()).sum();
            let null = curve_from(
                recs.iter().flat_map(|r| r.null_rows.iter().map(|w| (w.alpha_target, w.beta0, w.cubical_beta1, w.beta2))),
                nulls,
            );
            agg.curves.insert(GROUPS[gi], real);
            agg.curves.insert(GROUPS[gi + 2], null);
            let mut v = BTreeMap::new();
            let mut vn = BTreeMap::new();
            for r in &recs {
                *v.entry(r.score.verdict.clone()).or_insert(0) += 1;
                for s in &r.null_scores {
                    *vn.entry(s.verdict.clone()).or_insert(0) += 1;
                }
            }
            agg.verdicts.insert(GROUPS[gi], v);
            agg.verdicts.insert(GROUPS[gi + 2], vn);
        }
        self.agg = agg;
    }
}

pub fn dataset_path(root: &Path, n: u32) -> PathBuf {
    root.join(format!("results/rust/n{}_f100.families.jsonl", n))
}

/// Load a finished (or partial) run from its checkpoint file on a thread.
pub fn load_dataset(path: PathBuf, n: u32) -> Receiver<Result<Dataset, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = read_checkpoint(&path).map(|(_, done)| {
            let mut d = Dataset::new(path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), n);
            for (_, rec) in done {
                d.insert(rec);
            }
            d.refresh();
            d
        });
        let _ = tx.send(r);
    });
    rx
}

// ----------------------------------------------------------------- jobs ---

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct JobSpec {
    pub n: u32,
    pub families_per_kind: usize,
    pub null_reps: usize,
    pub threads: usize,
    pub extras: bool,
    pub seed0: i64,
}

impl Default for JobSpec {
    fn default() -> Self {
        JobSpec { n: 14, families_per_kind: 100, null_reps: 4, threads: 0, extras: false, seed0: 1000 }
    }
}

impl JobSpec {
    pub fn config(&self) -> RunConfig {
        RunConfig {
            n: self.n,
            k: 3,
            families_per_kind: self.families_per_kind,
            kinds: vec![Kind::Uniform, Kind::Planted],
            seed0: self.seed0,
            analyze: AnalyzeOptsCfg { extras: self.extras, ..AnalyzeOptsCfg::default() },
            null_reps: self.null_reps,
            barcodes: true,
            alphas: None,
        }
    }

    pub fn label(&self) -> String {
        format!("n={} fam={}×2 null={} {}", self.n, self.families_per_kind, self.null_reps, if self.extras { "+extras" } else { "" })
    }
}

pub struct RunningJob {
    pub spec: JobSpec,
    pub out: PathBuf,
    rx: Receiver<Event>,
    pub cancel: Arc<AtomicBool>,
    pub started: Instant,
    pub total: usize,
    pub done: usize,
    pub already: usize,
    pub rows: usize,
    pub rows_per_family: usize,
    pub current: Vec<(usize, Kind, i64)>,
    pub finished: Option<Result<f64, String>>,
    pub dataset: Dataset,
}

impl RunningJob {
    pub fn start(spec: JobSpec, root: &Path) -> RunningJob {
        let cfg = spec.config();
        let out = root.join(format!("results/app/live_n{}_f{}.csv", spec.n, spec.families_per_kind));
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let threads = if spec.threads == 0 {
            // leave two cores for the UI, the GPU driver and the compositor
            std::thread::available_parallelism().map(|n| n.get().saturating_sub(2).max(1)).unwrap_or(4)
        } else {
            spec.threads
        };
        {
            let (cfg, out, cancel, tx) = (cfg.clone(), out.clone(), cancel.clone(), tx.clone());
            std::thread::Builder::new()
                .name("tlab-run".into())
                .spawn(move || {
                    if let Err(e) = tlab_engine::run(&cfg, &out, threads, false, Some(tx.clone()), cancel) {
                        let _ = tx.send(Event::Error(e));
                    }
                })
                .expect("spawn run thread");
        }
        let label = format!("live: {}", spec.label());
        RunningJob {
            dataset: Dataset::new(label, spec.n),
            spec,
            out,
            rx,
            cancel,
            started: Instant::now(),
            total: 0,
            done: 0,
            already: 0,
            rows: 0,
            rows_per_family: 0,
            current: Vec::new(),
            finished: None,
        }
    }

    /// Drain at most `budget` events. Returns log lines.
    pub fn poll(&mut self, budget: usize) -> Vec<String> {
        let mut log = Vec::new();
        for _ in 0..budget {
            let Ok(ev) = self.rx.try_recv() else { break };
            match ev {
                Event::RunStarted { total_families, already_done, rows_per_family } => {
                    self.total = total_families;
                    self.already = already_done;
                    self.done = already_done;
                    self.rows_per_family = rows_per_family;
                    log.push(format!("run started: {} families, {} rows each", total_families, rows_per_family));
                }
                Event::FamilyStarted { family_id, kind, seed, .. } => self.current.push((family_id, kind, seed)),
                Event::Row(_) => self.rows += 1,
                Event::NullRow(_) => {}
                Event::FamilyDone(rec) => {
                    self.done += 1;
                    self.current.retain(|c| c.0 != rec.family_id);
                    if rec.barcode_consistent == Some(false) {
                        log.push(format!("WARNING family {}: barcode disagrees with direct Betti numbers", rec.family_id));
                    }
                    self.dataset.insert(*rec);
                }
                Event::Log(s) => log.push(s),
                Event::RunFinished { elapsed_ms, .. } => {
                    self.finished = Some(Ok(elapsed_ms));
                    log.push(format!("run finished in {:.1} s → {}", elapsed_ms / 1e3, self.out.display()));
                }
                Event::Error(e) => {
                    log.push(format!("ERROR {}", e));
                    self.finished = Some(Err(e));
                }
            }
        }
        if !log.is_empty() || self.done > 0 {
            self.dataset.refresh();
        }
        log
    }

    pub fn progress(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            self.done as f32 / self.total as f32
        }
    }

    /// Remaining time from the rate of families finished in this session.
    pub fn eta_secs(&self) -> Option<f64> {
        let fresh = self.done.saturating_sub(self.already);
        if fresh == 0 || self.total == 0 {
            return None;
        }
        let el = self.started.elapsed().as_secs_f64();
        Some(el / fresh as f64 * (self.total - self.done) as f64)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub struct JobQueue {
    pub queue: VecDeque<JobSpec>,
    pub running: Option<RunningJob>,
    pub history: Vec<String>,
    pub log: VecDeque<String>,
}

impl JobQueue {
    pub fn new() -> Self {
        JobQueue { queue: VecDeque::new(), running: None, history: Vec::new(), log: VecDeque::new() }
    }

    pub fn push_log(&mut self, s: String) {
        self.log.push_back(s);
        while self.log.len() > 200 {
            self.log.pop_front();
        }
    }

    /// Advance: drain events, start the next queued job. Returns a dataset
    /// when a job has just finished.
    pub fn tick(&mut self, root: &Path) -> Option<Dataset> {
        let mut finished_ds = None;
        if let Some(job) = &mut self.running {
            for l in job.poll(4096) {
                self.log.push_back(l);
            }
            while self.log.len() > 200 {
                self.log.pop_front();
            }
            if job.finished.is_some() {
                let job = self.running.take().unwrap();
                let status = match &job.finished {
                    Some(Ok(ms)) => format!("done {:.1}s", ms / 1e3),
                    Some(Err(e)) => format!("error: {}", e),
                    None => unreachable!(),
                };
                self.history.push(format!("{} · {}", job.spec.label(), status));
                finished_ds = Some(job.dataset);
            }
        }
        if self.running.is_none() {
            if let Some(spec) = self.queue.pop_front() {
                self.push_log(format!("starting {}", spec.label()));
                self.running = Some(RunningJob::start(spec, root));
            }
        }
        finished_ds
    }
}

// --------------------------------------------------------------- system ---

pub struct SysLoad {
    sys: Option<sysinfo::System>,
    pid: Option<sysinfo::Pid>,
    last: Option<Instant>,
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub proc_mem: u64,
    pub proc_cpu: f32,
    pub cores: usize,
}

impl SysLoad {
    pub fn new() -> Self {
        SysLoad {
            sys: sysinfo::System::new().ok(),
            pid: sysinfo::get_current_pid().ok(),
            last: None,
            cpu: 0.0,
            mem_used: 0,
            mem_total: 0,
            proc_mem: 0,
            proc_cpu: 0.0,
            cores: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        }
    }

    /// Refresh at most once per second.
    pub fn tick(&mut self) {
        if self.last.is_some_and(|t| t.elapsed().as_secs_f32() < 1.0) {
            return;
        }
        self.last = Some(Instant::now());
        let Some(sys) = &mut self.sys else { return };
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        self.cpu = sys.global_cpu_usage();
        self.mem_used = sys.used_memory();
        self.mem_total = sys.total_memory();
        if let Some(pid) = self.pid {
            sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
            if let Some(p) = sys.process(pid) {
                self.proc_mem = p.memory();
                self.proc_cpu = p.cpu_usage();
            }
        }
    }
}
