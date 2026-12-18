//! Certificate Status: Lean verified / pending / failed.
//!
//! * Batch status comes from the `lean_verification.json` reports written by
//!   `lake exe tlabverify <dir>` next to each certificate directory.
//! * The current prefix can be certified on demand: the Rust engine writes a
//!   certificate, the Rust checker checks it, then the compiled Lean checker
//!   (`lean/.lake/build/bin/tlabverify`) checks it again. The badge shows the
//!   Lean result; nothing is marked verified unless that process exits 0.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;
use tlab_cert::{check_certificate, make_certificate, Claim};
use tlab_core::Clause;

#[derive(Clone, Debug)]
pub enum Status {
    Idle,
    Pending { id: String, stage: &'static str },
    Verified { id: String, claim: Claim, source: String, ms: f64 },
    Failed { id: String, reason: String },
    Unavailable(String),
}

pub struct BatchReport {
    pub dir: String,
    pub verified: usize,
    pub total: usize,
    pub failed: usize,
    pub level_c: Option<String>,
}

pub struct Certifier {
    pub root: PathBuf,
    pub lean_bin: Option<PathBuf>,
    pub batches: Vec<BatchReport>,
    /// id → (status, batch dir) for every certificate in a batch report
    pub known: HashMap<String, (String, String)>,
    pub current: Status,
    rx: Option<Receiver<Status>>,
}

/// Directory holding `lean/lakefile.toml`, searched upwards from the working
/// directory and from the executable.
pub fn find_root() -> PathBuf {
    let mut starts = vec![];
    if let Ok(d) = std::env::current_dir() {
        starts.push(d);
    }
    if let Ok(e) = std::env::current_exe() {
        starts.push(e);
    }
    for s in starts {
        let mut p: Option<&Path> = Some(&s);
        while let Some(d) = p {
            if d.join("lean/lakefile.toml").exists() {
                return d.to_path_buf();
            }
            p = d.parent();
        }
    }
    std::env::current_dir().unwrap_or_default()
}

impl Certifier {
    pub fn new(root: PathBuf) -> Self {
        let bin = root.join("lean/.lake/build/bin/tlabverify");
        let mut c = Certifier {
            lean_bin: bin.exists().then_some(bin),
            root,
            batches: Vec::new(),
            known: HashMap::new(),
            current: Status::Idle,
            rx: None,
        };
        c.reload_batches();
        c
    }

    pub fn reload_batches(&mut self) {
        self.batches.clear();
        self.known.clear();
        let Ok(rd) = std::fs::read_dir(self.root.join("results/certs")) else { return };
        let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for d in dirs {
            let name = d.file_name().unwrap().to_string_lossy().into_owned();
            let Ok(text) = std::fs::read_to_string(d.join("lean_verification.json")) else {
                let total = std::fs::read_to_string(d.join("manifest.json"))
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .and_then(|v| v["certificates"].as_array().map(|a| a.len()))
                    .unwrap_or(0);
                self.batches.push(BatchReport { dir: name, verified: 0, total, failed: 0, level_c: None });
                continue;
            };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
            let get = |k: &str| v[k].as_u64().unwrap_or(0) as usize;
            if let Some(rs) = v["results"].as_array() {
                for r in rs {
                    if let (Some(id), Some(st)) = (r["id"].as_str(), r["status"].as_str()) {
                        self.known.insert(id.to_string(), (st.to_string(), name.clone()));
                    }
                }
            }
            self.batches.push(BatchReport {
                dir: name,
                verified: get("verified"),
                total: get("total"),
                failed: get("failed"),
                level_c: v["level_c_beta1_death_upper_bound"]["statement"].as_str().map(str::to_string),
            });
        }
    }

    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    pub fn poll(&mut self) {
        if let Some(rx) = &self.rx {
            while let Ok(s) = rx.try_recv() {
                let done = !matches!(s, Status::Pending { .. });
                self.current = s;
                if done {
                    self.rx = None;
                    break;
                }
            }
        }
    }

    /// Status of an id from the batch reports, if any.
    pub fn batch_status(&self, id: &str) -> Option<&(String, String)> {
        self.known.get(id)
    }

    /// Certify `clauses` (one prefix) in the background.
    pub fn certify(&mut self, id: String, n: u32, clauses: Vec<Clause>) {
        let Some(bin) = self.lean_bin.clone() else {
            self.current = Status::Unavailable("lean checker not built: run `lake build` in lean/".into());
            return;
        };
        let dir = self.root.join("results/app/certs");
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.current = Status::Pending { id: id.clone(), stage: "building" };
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let fail = |reason: String| Status::Failed { id: id.clone(), reason };
            let Some(cert) = make_certificate(&id, n, &clauses) else {
                let _ = tx.send(fail("H₁ basis too large for a certificate".into()));
                return;
            };
            let _ = tx.send(Status::Pending { id: id.clone(), stage: "rust check" });
            if let Err(e) = check_certificate(&cert) {
                let _ = tx.send(fail(format!("rust checker: {}", e)));
                return;
            }
            if let Err(e) = std::fs::create_dir_all(&dir) {
                let _ = tx.send(fail(e.to_string()));
                return;
            }
            let path = dir.join(format!("{}.json", id));
            if let Err(e) = std::fs::write(&path, serde_json::to_string(&cert).unwrap()) {
                let _ = tx.send(fail(e.to_string()));
                return;
            }
            let _ = tx.send(Status::Pending { id: id.clone(), stage: "lean check" });
            match Command::new(&bin).arg(&path).output() {
                Ok(out) if out.status.success() => {
                    let _ = tx.send(Status::Verified {
                        id: id.clone(),
                        claim: cert.claim.clone(),
                        source: "lean tlabverify (this session)".into(),
                        ms: t0.elapsed().as_secs_f64() * 1e3,
                    });
                }
                Ok(out) => {
                    let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    let _ = tx.send(fail(format!("lean: {}", msg)));
                }
                Err(e) => {
                    let _ = tx.send(fail(format!("could not run {}: {}", bin.display(), e)));
                }
            }
        });
    }
}

pub fn cert_id(n: u32, kind: &str, seed: i64, m: usize) -> String {
    format!("n{}_{}_s{}_m{}", n, kind, seed, m)
}
