//! Bulk certificate generation for a lifecycle configuration.
//!
//! One certificate per (family, grid density). `every` thins the set
//! deterministically (every `every`-th (family, alpha) pair in job order), so
//! "all of n ≤ 12, a sample at n ≥ 14" is reproducible.

use crate::run::RunConfig;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use tlab_cert::{check_certificate, make_certificate, Claim};
use tlab_core::{clause_stream, m_schedule};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub id: String,
    pub file: String,
    pub family_id: usize,
    pub kind: String,
    pub seed: i64,
    pub m: usize,
    pub alpha_target: f64,
    pub claim: Option<Claim>,
    /// Result of the Rust checker (independent of the Lean checker).
    pub rust_check: String,
    pub bytes: u64,
}

pub fn generate(cfg: &RunConfig, out_dir: &Path, every: usize, threads: usize) -> Result<Vec<ManifestEntry>, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let schedule = m_schedule(cfg.n, &cfg.alphas());
    let m_max = schedule.iter().map(|s| s.1).max().unwrap_or(0);
    let mut tasks = Vec::new();
    let mut counter = 0usize;
    for (id, kind, seed) in cfg.jobs() {
        for &(alpha, m) in &schedule {
            if counter % every.max(1) == 0 {
                tasks.push((id, kind, seed, alpha, m));
            }
            counter += 1;
        }
    }
    let next = AtomicUsize::new(0);
    let entries = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(fid, kind, seed, alpha, m)) = tasks.get(i) else { break };
                let stream = clause_stream(cfg.n, cfg.k, m_max, kind, seed);
                let id = format!("n{}_{}_s{}_m{}", cfg.n, kind.as_str(), seed, m);
                let file = format!("{id}.json");
                let (claim, rust_check, bytes) = match make_certificate(&id, cfg.n, &stream.clauses[..m]) {
                    None => (None, "skipped: H1 generators too large".to_string(), 0),
                    Some(cert) => {
                        let check = match check_certificate(&cert) {
                            Ok(_) => "ok".to_string(),
                            Err(e) => format!("FAIL: {e}"),
                        };
                        let text = serde_json::to_string(&cert).unwrap();
                        let path = out_dir.join(&file);
                        std::fs::write(&path, &text).expect("write certificate");
                        (Some(cert.claim.clone()), check, text.len() as u64)
                    }
                };
                entries.lock().unwrap().push(ManifestEntry {
                    id,
                    file,
                    family_id: fid,
                    kind: kind.as_str().into(),
                    seed,
                    m,
                    alpha_target: alpha,
                    claim,
                    rust_check,
                    bytes,
                });
            });
        }
    });
    let mut entries = entries.into_inner().unwrap();
    entries.sort_by_key(|e| (e.family_id, e.m));
    let manifest = serde_json::json!({
        "n": cfg.n,
        "k": cfg.k,
        "families_per_kind": cfg.families_per_kind,
        "kinds": cfg.kinds,
        "seed0": cfg.seed0,
        "every": every,
        "certificates": entries,
    });
    std::fs::write(out_dir.join("manifest.json"), serde_json::to_string_pretty(&manifest).unwrap()).map_err(|e| e.to_string())?;
    Ok(entries)
}
