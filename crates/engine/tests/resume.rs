//! Checkpoint/resume: an interrupted run, resumed, gives the same outputs as
//! an uninterrupted one (timing columns excluded).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use tlab_core::Kind;
use tlab_engine::crossval::{compare, read_csv};
use tlab_engine::run::{AnalyzeOptsCfg, Event, RunConfig};

fn cfg() -> RunConfig {
    RunConfig {
        n: 10,
        k: 3,
        families_per_kind: 6,
        kinds: vec![Kind::Uniform, Kind::Planted],
        seed0: 500,
        analyze: AnalyzeOptsCfg::default(),
        null_reps: 1,
        barcodes: true,
        alphas: None,
    }
}

#[test]
fn interrupted_then_resumed_equals_uninterrupted() {
    let dir = std::env::temp_dir().join(format!("tlab-resume-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let full = dir.join("full.csv");
    let part = dir.join("part.csv");

    tlab_engine::run(&cfg(), &full, 2, false, None, Arc::new(AtomicBool::new(false))).unwrap();

    // interrupt after 3 finished families
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = channel();
    let c2 = cancel.clone();
    let watcher = std::thread::spawn(move || {
        let mut done = 0;
        for ev in rx {
            if let Event::FamilyDone(_) = ev {
                done += 1;
                if done == 3 {
                    c2.store(true, Ordering::Relaxed);
                }
            }
        }
    });
    let r = tlab_engine::run(&cfg(), &part, 1, false, Some(tx), cancel);
    watcher.join().unwrap();
    assert!(r.is_err(), "first run was cancelled");
    // simulate a crash mid-write: append a truncated line
    use std::io::Write;
    let ck = tlab_engine::run::checkpoint_path(&part);
    let mut f = std::fs::OpenOptions::new().append(true).open(&ck).unwrap();
    write!(f, "{{\"family_id\": 99, \"kind\": \"unif").unwrap();
    drop(f);

    let (_, done) = tlab_engine::run::read_checkpoint(&ck).unwrap();
    assert!(done.len() >= 3 && done.len() < 12, "partial checkpoint has {} families", done.len());

    tlab_engine::run(&cfg(), &part, 3, true, None, Arc::new(AtomicBool::new(false))).unwrap();
    let rep = compare(&read_csv(&full).unwrap(), &read_csv(&part).unwrap(), &["family_id", "m"]);
    assert!(rep.ok(), "{:?}", rep.mismatches);
    assert_eq!(rep.rows_compared, 12 * tlab_core::m_schedule(10, &tlab_core::lifecycle_alphas()).len());
    let a: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(full.with_extension("summary.json")).unwrap()).unwrap();
    let b: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(part.with_extension("summary.json")).unwrap()).unwrap();
    assert_eq!(a["families"], b["families"]);
    assert_eq!(a["null_model"], b["null_model"]);
    assert_eq!(b["barcodes_consistent_with_direct_betti"], serde_json::json!(true));

    // a resume with a different configuration is refused
    let mut other = cfg();
    other.null_reps = 2;
    assert!(tlab_engine::run(&other, &part, 1, true, None, Arc::new(AtomicBool::new(false))).is_err());
    std::fs::remove_dir_all(&dir).ok();
}
