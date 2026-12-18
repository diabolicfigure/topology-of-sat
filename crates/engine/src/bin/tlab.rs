//! `tlab`: command-line front end of the topology lab engine.

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::channel;
use std::sync::Arc;
use tlab_core::Kind;
use tlab_engine::crossval::{compare, read_csv};
use tlab_engine::run::{AnalyzeOptsCfg, Event, RunConfig};

#[derive(Parser)]
#[command(name = "tlab", about = "Topology of SAT solution spaces. Measures structure; makes no P vs NP claim.")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Growing-family lifecycle experiment (same protocol as `python -m satlab.lifecycle`).
    Lifecycle(LifecycleArgs),
    /// Compare a Rust CSV against the Python reference CSV (all non-timing columns).
    Crossval {
        #[arg(long)]
        python: PathBuf,
        #[arg(long)]
        rust: PathBuf,
        /// Null-model CSVs (optional).
        #[arg(long)]
        python_null: Option<PathBuf>,
        #[arg(long)]
        rust_null: Option<PathBuf>,
    },
    /// Write Betti certificates (for `lake exe tlabverify`) for every grid point of a lifecycle config.
    Cert {
        #[arg(long, default_value_t = 12)]
        n: u32,
        #[arg(long, default_value_t = 3)]
        k: u32,
        #[arg(long, default_value_t = 100)]
        families: usize,
        #[arg(long, default_value = "uniform,planted")]
        kind: String,
        #[arg(long, default_value_t = 1000)]
        seed0: i64,
        /// Keep every N-th (family, alpha) pair (1 = all).
        #[arg(long, default_value_t = 1)]
        every: usize,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 0)]
        threads: usize,
    },
    /// Write the certificate of one explicit formula (clauses as "1,-2,3;-1,2,-3").
    CertFormula {
        #[arg(long)]
        n: u32,
        #[arg(long)]
        clauses: String,
        #[arg(long)]
        id: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Analyse one prefix of one clause stream and print it as JSON.
    Analyze {
        #[arg(long, default_value_t = 14)]
        n: u32,
        #[arg(long, default_value_t = 3)]
        k: u32,
        #[arg(long, default_value = "uniform")]
        kind: String,
        #[arg(long)]
        seed: i64,
        #[arg(long)]
        alpha: f64,
        #[arg(long)]
        extras: bool,
    },
}

#[derive(clap::Args)]
struct LifecycleArgs {
    #[arg(long, default_value_t = 14)]
    n: u32,
    #[arg(long, default_value_t = 3)]
    k: u32,
    /// Families per kind.
    #[arg(long, default_value_t = 12)]
    families: usize,
    #[arg(long, default_value = "uniform,planted")]
    kind: String,
    #[arg(long, default_value_t = 1000)]
    seed0: i64,
    #[arg(long, default_value = "results/rust/path_c_n14.csv")]
    out: PathBuf,
    #[arg(long, default_value_t = 2500)]
    max_vertices_dim3: usize,
    /// Skeleton above the dim-3 cap: 2 keeps cubical beta1 exact, 1 = legacy.
    #[arg(long, default_value_t = 2)]
    above_cap_dim: u8,
    #[arg(long, default_value_t = 0)]
    null_reps: usize,
    /// Cluster/backbone/Hamming/overlap statistics and WalkSAT/SP probes.
    #[arg(long)]
    extras: bool,
    /// Persistent-homology barcode of every stream.
    #[arg(long)]
    barcodes: bool,
    #[arg(long)]
    no_girth: bool,
    #[arg(long, default_value_t = 200_000)]
    collapse_threshold: usize,
    /// Comma-separated alpha grid (default: the lifecycle grid).
    #[arg(long)]
    alphas: Option<String>,
    #[arg(long, default_value_t = 0)]
    threads: usize,
    /// Continue from the checkpoint next to --out.
    #[arg(long)]
    resume: bool,
    #[arg(long)]
    quiet: bool,
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.cmd {
        Cmd::Lifecycle(a) => lifecycle(a),
        Cmd::Crossval { python, rust, python_null, rust_null } => crossval(python, rust, python_null, rust_null),
        Cmd::Analyze { n, k, kind, seed, alpha, extras } => analyze(n, k, &kind, seed, alpha, extras),
        Cmd::Cert { n, k, families, kind, seed0, every, out, threads } => cert(n, k, families, &kind, seed0, every, out, threads),
        Cmd::CertFormula { n, clauses, id, out } => cert_formula(n, &clauses, &id, out),
    };
    std::process::exit(code);
}

fn parse_kinds(s: &str) -> Result<Vec<Kind>, String> {
    s.split(',').filter(|p| !p.trim().is_empty()).map(|p| Kind::parse(p).ok_or(format!("unknown kind {p}"))).collect()
}

fn lifecycle(a: LifecycleArgs) -> i32 {
    if a.n > 24 {
        eprintln!("full enumeration is limited to n <= 24");
        return 2;
    }
    let kinds = match parse_kinds(&a.kind) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let alphas = a.alphas.as_ref().map(|s| s.split(',').map(|x| x.trim().parse::<f64>().expect("alpha")).collect());
    let cfg = RunConfig {
        n: a.n,
        k: a.k,
        families_per_kind: a.families,
        kinds,
        seed0: a.seed0,
        analyze: AnalyzeOptsCfg {
            max_vertices_dim3: a.max_vertices_dim3,
            above_cap_dim: a.above_cap_dim,
            girth: !a.no_girth,
            extras: a.extras,
            collapse_threshold: a.collapse_threshold,
        },
        null_reps: a.null_reps,
        barcodes: a.barcodes,
        alphas,
    };
    let threads = if a.threads == 0 { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) } else { a.threads };
    let (tx, rx) = channel();
    let quiet = a.quiet;
    let printer = std::thread::spawn(move || {
        let (mut total, mut finished) = (0usize, 0usize);
        for ev in rx {
            match ev {
                Event::RunStarted { total_families, already_done, .. } => {
                    total = total_families;
                    finished = already_done;
                    eprintln!("run: {total_families} families ({already_done} already checkpointed)");
                }
                Event::Row(r) if !quiet => eprintln!(
                    "id={} {} seed={} a={:.2} m={} |S|={} b0={} b1c={} b2={} girth={} {:.1}ms",
                    r.family_id,
                    r.family,
                    r.seed,
                    r.alpha_target,
                    r.m,
                    r.n_solutions,
                    r.beta0,
                    r.cubical_beta1.map_or("na".into(), |v| v.to_string()),
                    r.beta2.map_or("None".into(), |v| v.to_string()),
                    r.girth.map_or("None".into(), |v| v.to_string()),
                    r.total_ms
                ),
                Event::FamilyDone(rec) => {
                    finished += 1;
                    eprintln!(
                        "[{finished}/{total}] family {} {} seed={} -> {} ({:.0} ms){}",
                        rec.family_id,
                        rec.kind.as_str(),
                        rec.seed,
                        rec.score.verdict,
                        rec.elapsed_ms,
                        match rec.barcode_consistent {
                            Some(false) => "  BARCODE MISMATCH",
                            _ => "",
                        }
                    );
                }
                Event::RunFinished { elapsed_ms, .. } => eprintln!("finished in {:.2} s", elapsed_ms / 1000.0),
                Event::Log(s) | Event::Error(s) => eprintln!("{s}"),
                _ => {}
            }
        }
    });
    let result = tlab_engine::run(&cfg, &a.out, threads, a.resume, Some(tx), Arc::new(AtomicBool::new(false)));
    printer.join().ok();
    match result {
        Ok(summary) => {
            let brief = serde_json::json!({
                "verdict_counts": summary["verdict_counts"],
                "verdict_counts_if_last_beta0_peak": summary["verdict_counts_if_last_beta0_peak"],
                "verdict_counts_by_kind": summary["verdict_counts_by_kind"],
                "null_verdict_counts": summary.get("null_model").map(|m| m["verdict_counts"].clone()),
                "barcodes_consistent_with_direct_betti": summary.get("barcodes_consistent_with_direct_betti"),
            });
            println!("{}", serde_json::to_string_pretty(&brief).unwrap());
            println!("wrote {} (+ .summary.json, checkpoint .families.jsonl)", a.out.display());
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

fn crossval(python: PathBuf, rust: PathBuf, python_null: Option<PathBuf>, rust_null: Option<PathBuf>) -> i32 {
    let mut ok = true;
    let mut check = |p: &PathBuf, r: &PathBuf, keys: &[&str]| -> Result<(), String> {
        let rep = compare(&read_csv(p)?, &read_csv(r)?, keys);
        println!(
            "{} vs {}: {} rows x {} columns compared, {} mismatches",
            p.display(),
            r.display(),
            rep.rows_compared,
            rep.columns_compared.len(),
            rep.mismatches.len()
        );
        println!("  columns: {}", rep.columns_compared.join(","));
        for m in rep.mismatches.iter().take(20) {
            println!("  MISMATCH {m}");
        }
        ok &= rep.ok();
        Ok(())
    };
    if let Err(e) = check(&python, &rust, &["family_id", "m"]) {
        eprintln!("{e}");
        return 2;
    }
    if let (Some(p), Some(r)) = (python_null, rust_null) {
        if let Err(e) = check(&p, &r, &["family_id", "rep", "m"]) {
            eprintln!("{e}");
            return 2;
        }
    }
    println!("{}", if ok { "CROSSVAL OK: identical" } else { "CROSSVAL FAILED" });
    if ok {
        0
    } else {
        1
    }
}

#[allow(clippy::too_many_arguments)]
fn cert(n: u32, k: u32, families: usize, kind: &str, seed0: i64, every: usize, out: PathBuf, threads: usize) -> i32 {
    if n > 16 {
        eprintln!("certificates are generated for n <= 16 (the checker enumerates 2^n assignments)");
        return 2;
    }
    let kinds = match parse_kinds(kind) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let cfg = RunConfig {
        n,
        k,
        families_per_kind: families,
        kinds,
        seed0,
        analyze: AnalyzeOptsCfg::default(),
        null_reps: 0,
        barcodes: false,
        alphas: None,
    };
    let threads = if threads == 0 { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) } else { threads };
    match tlab_engine::certs::generate(&cfg, &out, every, threads) {
        Ok(entries) => {
            let ok = entries.iter().filter(|e| e.rust_check == "ok").count();
            let bytes: u64 = entries.iter().map(|e| e.bytes).sum();
            println!(
                "{} certificates ({} pass the Rust checker, {} not ok), {:.1} MB in {}",
                entries.len(),
                ok,
                entries.len() - ok,
                bytes as f64 / 1e6,
                out.display()
            );
            i32::from(ok != entries.len())
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

fn cert_formula(n: u32, clauses: &str, id: &str, out: PathBuf) -> i32 {
    let parsed: Result<Vec<Vec<i32>>, _> = clauses
        .split(';')
        .filter(|c| !c.trim().is_empty())
        .map(|c| c.split(',').map(|l| l.trim().parse::<i32>()).collect())
        .collect();
    let Ok(parsed) = parsed else {
        eprintln!("cannot parse clauses");
        return 2;
    };
    if parsed.iter().flatten().any(|&l| l == 0 || l.unsigned_abs() > n) {
        eprintln!("literals must be ±1..±n");
        return 2;
    }
    let Some(cert) = tlab_cert::make_certificate(id, n, &parsed) else {
        eprintln!("H1 generators too large");
        return 1;
    };
    match tlab_cert::check_certificate(&cert) {
        Ok(c) => println!("|S|={} β0={} β1={} β2={}", c.n_solutions, c.beta0, c.beta1, c.beta2),
        Err(e) => {
            eprintln!("internal error: {e}");
            return 1;
        }
    }
    std::fs::write(&out, serde_json::to_string(&cert).unwrap()).map(|_| 0).unwrap_or_else(|e| {
        eprintln!("{e}");
        1
    })
}

fn analyze(n: u32, k: u32, kind: &str, seed: i64, alpha: f64, extras: bool) -> i32 {
    let Some(kind) = Kind::parse(kind) else {
        eprintln!("unknown kind");
        return 2;
    };
    let m = tlab_core::formula::py_round(alpha * n as f64) as usize;
    let st = tlab_core::clause_stream(n, k, m, kind, seed);
    let mut set = tlab_core::SolutionSet::full(n);
    set.add_clauses(&st.clauses);
    let opts = tlab_engine::AnalyzeOpts { extras, ..Default::default() };
    let info = tlab_engine::analysis::PrefixInfo { n, k, m, clauses: &st.clauses, extras_seed: seed as u64 };
    let mut row = tlab_engine::analyze(&set, &info, &opts);
    row.family = kind.as_str().into();
    row.seed = seed;
    row.alpha_target = alpha;
    row.planted_mask = st.planted_mask;
    println!("{}", serde_json::to_string_pretty(&row).unwrap());
    0
}
