//! Lifecycle runs: job scheduler, event stream, checkpoint/resume.
//!
//! * Jobs are families (one clause stream each). `threads` workers pull
//!   job indices from an atomic counter.
//! * Every finished `(family, alpha)` row is sent as `Event::Row` the moment
//!   it is computed, so a UI can draw it live.
//! * A finished family is appended as one JSON line to the checkpoint file
//!   `<out>.families.jsonl`. A crash can at worst truncate the last line,
//!   which is ignored on resume; with `resume` every family already in the
//!   file is skipped. The first line records the configuration and a resume
//!   with a different configuration is refused.
//! * When all families are done the CSV, the null CSV, the barcodes and the
//!   summary are (re)written from the checkpoint, sorted by family id, so a
//!   resumed run produces byte-identical outputs to an uninterrupted one
//!   (apart from timing columns).

use crate::analysis::{analyze, AnalyzeOpts, PrefixInfo, Row};
use crate::output;
use crate::score::{mean_curve, score_family, FamilyScore, ScoreRow};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Instant;
use tlab_core::pyrandom::PyRandom;
use tlab_core::{clause_stream, lifecycle_alphas, m_schedule, Kind, SolutionSet};
use tlab_homology::{betti, stream_barcode, Barcode};

pub const NULL_SEED_STRIDE: i64 = 1_000_003;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunConfig {
    pub n: u32,
    pub k: u32,
    pub families_per_kind: usize,
    pub kinds: Vec<Kind>,
    pub seed0: i64,
    pub analyze: AnalyzeOptsCfg,
    pub null_reps: usize,
    pub barcodes: bool,
    /// Custom alpha grid; None = `lifecycle_alphas()`.
    pub alphas: Option<Vec<f64>>,
}

/// `AnalyzeOpts` with PartialEq for config comparison.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnalyzeOptsCfg {
    pub max_vertices_dim3: usize,
    pub above_cap_dim: u8,
    pub girth: bool,
    pub extras: bool,
    pub collapse_threshold: usize,
}

impl From<AnalyzeOptsCfg> for AnalyzeOpts {
    fn from(c: AnalyzeOptsCfg) -> Self {
        AnalyzeOpts {
            max_vertices_dim3: c.max_vertices_dim3,
            above_cap_dim: c.above_cap_dim,
            girth: c.girth,
            extras: c.extras,
            collapse_threshold: c.collapse_threshold,
        }
    }
}

impl Default for AnalyzeOptsCfg {
    fn default() -> Self {
        let a = AnalyzeOpts::default();
        AnalyzeOptsCfg {
            max_vertices_dim3: a.max_vertices_dim3,
            above_cap_dim: a.above_cap_dim,
            girth: a.girth,
            extras: a.extras,
            collapse_threshold: a.collapse_threshold,
        }
    }
}

impl RunConfig {
    pub fn alphas(&self) -> Vec<f64> {
        self.alphas.clone().unwrap_or_else(lifecycle_alphas)
    }

    /// (family_id, kind, seed) for every family, in Python's order.
    pub fn jobs(&self) -> Vec<(usize, Kind, i64)> {
        let mut out = Vec::new();
        let mut id = 0usize;
        for &kind in &self.kinds {
            for _ in 0..self.families_per_kind {
                let seed = self.seed0 + id as i64;
                id += 1;
                out.push((id, kind, seed));
            }
        }
        out
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NullRow {
    pub family_id: usize,
    pub family: String,
    pub seed: i64,
    pub rep: usize,
    pub alpha_target: f64,
    pub m: usize,
    pub n_solutions: usize,
    pub beta0: usize,
    pub cubical_beta1: Option<usize>,
    pub beta2: Option<usize>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FamilyRecord {
    pub family_id: usize,
    pub kind: Kind,
    pub seed: i64,
    pub planted_mask: Option<u32>,
    pub rows: Vec<Row>,
    pub null_rows: Vec<NullRow>,
    pub score: FamilyScore,
    pub null_scores: Vec<FamilyScore>,
    pub barcode: Option<Barcode>,
    /// Barcode-derived Betti numbers equal the directly computed ones at every grid point.
    pub barcode_consistent: Option<bool>,
    pub elapsed_ms: f64,
}

#[derive(Clone, Debug)]
pub enum Event {
    RunStarted { total_families: usize, already_done: usize, rows_per_family: usize },
    FamilyStarted { family_id: usize, kind: Kind, seed: i64, clauses: Vec<tlab_core::Clause>, planted_mask: Option<u32> },
    Row(Box<Row>),
    NullRow(Box<NullRow>),
    FamilyDone(Box<FamilyRecord>),
    Log(String),
    RunFinished { summary: Box<serde_json::Value>, elapsed_ms: f64 },
    Error(String),
}

pub fn to_score_row(r: &Row) -> ScoreRow {
    ScoreRow {
        family: r.family.clone(),
        seed: r.seed,
        alpha_target: r.alpha_target,
        m: r.m,
        n_solutions: r.n_solutions,
        beta0: r.beta0,
        cubical_beta1: r.cubical_beta1,
        beta2: r.beta2,
        truncated: r.truncated,
        fill_gap: r.fill_gap,
        girth: r.girth,
    }
}

pub fn null_to_score_row(r: &NullRow) -> ScoreRow {
    ScoreRow {
        family: r.family.clone(),
        seed: r.seed,
        alpha_target: r.alpha_target,
        m: r.m,
        n_solutions: r.n_solutions,
        beta0: r.beta0,
        cubical_beta1: r.cubical_beta1,
        beta2: r.beta2,
        truncated: r.truncated,
        fill_gap: None,
        girth: None,
    }
}

/// Seeded permutation of {0..2^n} identical to `satlab.null_model.null_permutation`.
pub fn null_permutation(n: u32, seed: i64, rep: usize) -> Vec<u32> {
    let mut perm: Vec<u32> = (0..(1u32 << n)).collect();
    let s = seed as i128 * NULL_SEED_STRIDE as i128 + rep as i128 + 1;
    PyRandom::new(s).shuffle(&mut perm);
    perm
}

/// Run one family: rows, null replicates, score, barcode.
pub fn run_family(cfg: &RunConfig, family_id: usize, kind: Kind, seed: i64, sink: &dyn Fn(Event)) -> FamilyRecord {
    let t0 = Instant::now();
    let opts: AnalyzeOpts = cfg.analyze.into();
    let schedule = m_schedule(cfg.n, &cfg.alphas());
    let m_max = schedule.iter().map(|&(_, m)| m).max().unwrap_or(0);
    let stream = clause_stream(cfg.n, cfg.k, m_max, kind, seed);
    sink(Event::FamilyStarted {
        family_id,
        kind,
        seed,
        clauses: stream.clauses.clone(),
        planted_mask: stream.planted_mask,
    });
    let mut set = SolutionSet::full(cfg.n);
    let mut applied = 0usize;
    let mut rows = Vec::with_capacity(schedule.len());
    for &(alpha_target, m) in &schedule {
        assert!(m >= applied, "schedule must be increasing");
        set.add_clauses(&stream.clauses[applied..m]);
        applied = m;
        let info = PrefixInfo {
            n: cfg.n,
            k: cfg.k,
            m,
            clauses: &stream.clauses[..m],
            extras_seed: (seed as u64).wrapping_mul(0x9e37_79b9).wrapping_add(m as u64),
        };
        let mut row = analyze(&set, &info, &opts);
        row.family_id = family_id;
        row.family = kind.as_str().to_string();
        row.seed = seed;
        row.planted_mask = stream.planted_mask;
        row.alpha_target = alpha_target;
        sink(Event::Row(Box::new(row.clone())));
        rows.push(row);
    }

    let mut null_rows = Vec::new();
    let mut null_scores = Vec::new();
    for rep in 0..cfg.null_reps {
        let perm = null_permutation(cfg.n, seed, rep);
        let mut rep_rows = Vec::new();
        for row in &rows {
            let size = row.n_solutions;
            let set = SolutionSet::from_points(cfg.n, &perm[..size]);
            let max_dim = if size <= opts.max_vertices_dim3 { 3 } else { opts.above_cap_dim };
            let cx = tlab_core::build_complex(&set, max_dim);
            let b = betti(&cx);
            let nr = NullRow {
                family_id,
                family: format!("null_{}", kind.as_str()),
                seed,
                rep,
                alpha_target: row.alpha_target,
                m: row.m,
                n_solutions: size,
                beta0: b.beta0,
                cubical_beta1: b.cubical_beta1(cx.built_dim),
                beta2: b.beta2,
                truncated: size > opts.max_vertices_dim3,
            };
            sink(Event::NullRow(Box::new(nr.clone())));
            rep_rows.push(nr);
        }
        null_scores.push(score_family(&rep_rows.iter().map(null_to_score_row).collect::<Vec<_>>()));
        null_rows.extend(rep_rows);
    }

    let score = score_family(&rows.iter().map(to_score_row).collect::<Vec<_>>());

    let (barcode, barcode_consistent) = if cfg.barcodes && !schedule.is_empty() {
        let m_start = schedule[0].1;
        let first = &rows[0];
        let dim = if first.n_solutions <= opts.max_vertices_dim3 { 3 } else { 2 };
        let bc = stream_barcode(&stream, m_start, m_max, dim);
        let consistent = rows.iter().all(|r| {
            bc.betti_at(0, r.m) == r.beta0
                && r.cubical_beta1.map_or(true, |b1| bc.betti_at(1, r.m) == b1)
                && (dim < 3 || r.beta2.map_or(true, |b2| bc.betti_at(2, r.m) == b2))
        });
        (Some(bc), Some(consistent))
    } else {
        (None, None)
    };

    FamilyRecord {
        family_id,
        kind,
        seed,
        planted_mask: stream.planted_mask,
        rows,
        null_rows,
        score,
        null_scores,
        barcode,
        barcode_consistent,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    }
}

#[derive(Serialize, Deserialize)]
struct CheckpointHeader {
    config: RunConfig,
}

pub fn checkpoint_path(out_csv: &Path) -> PathBuf {
    out_csv.with_extension("families.jsonl")
}

/// Read finished families from a checkpoint (ignores a truncated last line).
pub fn read_checkpoint(path: &Path) -> Result<(Option<RunConfig>, BTreeMap<usize, FamilyRecord>), String> {
    let mut done = BTreeMap::new();
    let Ok(f) = File::open(path) else {
        return Ok((None, done));
    };
    let mut config = None;
    for (i, line) in BufReader::new(f).lines().enumerate() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        if i == 0 {
            if let Ok(h) = serde_json::from_str::<CheckpointHeader>(&line) {
                config = Some(h.config);
                continue;
            }
        }
        if let Ok(rec) = serde_json::from_str::<FamilyRecord>(&line) {
            done.insert(rec.family_id, rec);
        }
    }
    Ok((config, done))
}

/// Run (or resume) a lifecycle experiment. Blocks until done or cancelled.
pub fn run(
    cfg: &RunConfig,
    out_csv: &Path,
    threads: usize,
    resume: bool,
    events: Option<Sender<Event>>,
    cancel: Arc<AtomicBool>,
) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if let Some(dir) = out_csv.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let ckpt = checkpoint_path(out_csv);
    let (old_cfg, mut done) = if resume { read_checkpoint(&ckpt)? } else { (None, BTreeMap::new()) };
    if let Some(old) = &old_cfg {
        if old != cfg {
            return Err(format!("checkpoint {} was written with a different configuration", ckpt.display()));
        }
    }
    let fresh = !resume || old_cfg.is_none();
    if fresh {
        done.clear();
        let mut f = File::create(&ckpt).map_err(|e| e.to_string())?;
        writeln!(f, "{}", serde_json::to_string(&CheckpointHeader { config: cfg.clone() }).unwrap()).map_err(|e| e.to_string())?;
    } else {
        // drop a possibly truncated last line by rewriting the valid content
        let mut f = File::create(&ckpt).map_err(|e| e.to_string())?;
        writeln!(f, "{}", serde_json::to_string(&CheckpointHeader { config: cfg.clone() }).unwrap()).map_err(|e| e.to_string())?;
        for rec in done.values() {
            writeln!(f, "{}", serde_json::to_string(rec).unwrap()).map_err(|e| e.to_string())?;
        }
    }

    let jobs: Vec<(usize, Kind, i64)> = cfg.jobs().into_iter().filter(|(id, _, _)| !done.contains_key(id)).collect();
    let rows_per_family = m_schedule(cfg.n, &cfg.alphas()).len();
    let send = |e: Event| {
        if let Some(tx) = &events {
            let _ = tx.send(e);
        }
    };
    send(Event::RunStarted { total_families: cfg.jobs().len(), already_done: done.len(), rows_per_family });

    let (tx, rx) = channel::<Event>();
    let next = AtomicUsize::new(0);
    let threads = threads.max(1);
    let mut ckpt_file = OpenOptions::new().append(true).open(&ckpt).map_err(|e| e.to_string())?;
    std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..threads {
            let tx = tx.clone();
            let jobs = &jobs;
            let next = &next;
            let cancel = cancel.clone();
            scope.spawn(move || loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(id, kind, seed)) = jobs.get(i) else { break };
                let sink = |e: Event| {
                    let _ = tx.send(e);
                };
                let rec = run_family(cfg, id, kind, seed, &sink);
                let _ = tx.send(Event::FamilyDone(Box::new(rec)));
            });
        }
        drop(tx);
        for ev in rx {
            if let Event::FamilyDone(rec) = &ev {
                writeln!(ckpt_file, "{}", serde_json::to_string(rec.as_ref()).unwrap()).map_err(|e| e.to_string())?;
                ckpt_file.flush().map_err(|e| e.to_string())?;
                done.insert(rec.family_id, (**rec).clone());
            }
            send(ev);
        }
        Ok(())
    })?;

    if cancel.load(Ordering::Relaxed) {
        send(Event::Log(format!("cancelled; {} families checkpointed in {}", done.len(), ckpt.display())));
        return Err("cancelled".into());
    }
    let summary = finalize(cfg, out_csv, &done)?;
    send(Event::RunFinished { summary: Box::new(summary.clone()), elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0 });
    Ok(summary)
}

/// Write CSV / null CSV / barcodes / summary from the finished families.
pub fn finalize(cfg: &RunConfig, out_csv: &Path, done: &BTreeMap<usize, FamilyRecord>) -> Result<serde_json::Value, String> {
    let records: Vec<&FamilyRecord> = done.values().collect();
    output::write_rows_csv(out_csv, &records).map_err(|e| e.to_string())?;
    if cfg.null_reps > 0 {
        output::write_null_csv(&out_csv.with_extension("null.csv"), &records).map_err(|e| e.to_string())?;
    }
    if cfg.barcodes {
        output::write_barcodes(&out_csv.with_extension("barcodes.json"), &records).map_err(|e| e.to_string())?;
    }
    let summary = summarize(cfg, &records);
    std::fs::write(out_csv.with_extension("summary.json"), serde_json::to_string_pretty(&summary).unwrap())
        .map_err(|e| e.to_string())?;
    Ok(summary)
}

fn count(scores: &[&FamilyScore], lenient: bool) -> BTreeMap<String, usize> {
    let mut c = BTreeMap::new();
    for s in scores {
        let v = if lenient { &s.verdict_if_last_beta0_peak } else { &s.verdict };
        *c.entry(v.clone()).or_insert(0) += 1;
    }
    c
}

pub fn summarize(cfg: &RunConfig, records: &[&FamilyRecord]) -> serde_json::Value {
    let rows: Vec<ScoreRow> = records.iter().flat_map(|r| r.rows.iter().map(to_score_row)).collect();
    let scores: Vec<&FamilyScore> = records.iter().map(|r| &r.score).collect();
    let mut by_kind = BTreeMap::new();
    for kind in &cfg.kinds {
        let s: Vec<&FamilyScore> = records.iter().filter(|r| r.kind == *kind).map(|r| &r.score).collect();
        by_kind.insert(kind.as_str().to_string(), count(&s, false));
    }
    let mut summary = serde_json::json!({
        "n": cfg.n,
        "k": cfg.k,
        "n_families_per_kind": cfg.families_per_kind,
        "kinds": cfg.kinds,
        "n_rows": rows.len(),
        "max_vertices_dim3": cfg.analyze.max_vertices_dim3,
        "above_cap_dim": cfg.analyze.above_cap_dim,
        "criterion": "README §2.2: onset < death <= first beta0 peak; no beta1/beta2 rise in [3.5, 4.5]",
        "engine": "rust",
        "verdict_counts": count(&scores, false),
        "verdict_counts_if_last_beta0_peak": count(&scores, true),
        "verdict_counts_by_kind": by_kind,
        "families": scores,
        "mean_curve": mean_curve(&rows),
    });
    if cfg.null_reps > 0 {
        let null_rows: Vec<ScoreRow> = records.iter().flat_map(|r| r.null_rows.iter().map(null_to_score_row)).collect();
        let ns: Vec<&FamilyScore> = records.iter().flat_map(|r| r.null_scores.iter()).collect();
        summary["null_model"] = serde_json::json!({
            "construction": "nested size-matched uniform subsets (first |S(alpha)| points of a seeded random permutation of {0,1}^n)",
            "reps_per_family": cfg.null_reps,
            "verdict_counts": count(&ns, false),
            "verdict_counts_if_last_beta0_peak": count(&ns, true),
            "mean_curve": mean_curve(&null_rows),
        });
    }
    if cfg.barcodes {
        let consistent = records.iter().all(|r| r.barcode_consistent != Some(false));
        summary["barcodes_consistent_with_direct_betti"] = serde_json::json!(consistent);
    }
    summary
}
