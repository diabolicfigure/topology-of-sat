//! Golden tests: values produced by the Python reference (`python_ref/tools/export_golden.py`).

use serde_json::Value;
use std::path::PathBuf;
use tlab_core::pyrandom::PyRandom;
use tlab_core::{clause_stream, Kind, SolutionSet};
use tlab_engine::analysis::{analyze, AnalyzeOpts, PrefixInfo};

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn load(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(golden_dir().join(name)).unwrap()).unwrap()
}

fn u64s(v: &Value) -> Vec<u64> {
    v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect()
}

#[test]
fn pyrandom_matches_cpython() {
    let g = load("pyrandom.json");
    let mut r = PyRandom::new(g["seed"].as_i64().unwrap() as i128);
    assert_eq!((0..5).map(|_| r.getrandbits(32)).collect::<Vec<_>>(), u64s(&g["getrandbits32"]));
    assert_eq!((0..5).map(|_| r.getrandbits(45)).collect::<Vec<_>>(), u64s(&g["getrandbits45"]));
    assert_eq!((0..5).map(|_| r.randrange(1_000_000)).collect::<Vec<_>>(), u64s(&g["randrange_1e6"]));
    let pop14: Vec<u64> = (1..=14).collect();
    assert_eq!(r.sample(&pop14, 3), u64s(&g["sample_pool_14_3"]));
    let pop24: Vec<u64> = (1..=24).collect();
    assert_eq!(r.sample(&pop24, 3), u64s(&g["sample_set_24_3"]));
    let pop200: Vec<u64> = (0..200).collect();
    assert_eq!(r.sample(&pop200, 10), u64s(&g["sample_set_200_10"]));
    let mut perm: Vec<u64> = (0..50).collect();
    r.shuffle(&mut perm);
    assert_eq!(perm, u64s(&g["shuffle_50"]));
    let mut big = PyRandom::new(g["bigseed"].as_u64().unwrap() as i128);
    assert_eq!((0..3).map(|_| big.getrandbits(32)).collect::<Vec<_>>(), u64s(&g["bigseed_getrandbits32"]));
}

#[test]
fn golden_examples_match_python() {
    let mut count = 0;
    for entry in std::fs::read_dir(golden_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if name == "pyrandom.json" {
            continue;
        }
        count += 1;
        let g = load(&name);
        let n = g["n"].as_u64().unwrap() as u32;
        let k = g["k"].as_u64().unwrap() as u32;
        let m = g["m"].as_u64().unwrap() as usize;
        let kind = Kind::parse(g["kind"].as_str().unwrap()).unwrap();
        let st = clause_stream(n, k, m, kind, g["seed"].as_i64().unwrap());
        let want: Vec<Vec<i32>> = g["clauses"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_array().unwrap().iter().map(|l| l.as_i64().unwrap() as i32).collect())
            .collect();
        assert_eq!(st.clauses, want, "{name}: clause stream");
        assert_eq!(st.planted_mask.map(u64::from), g["planted_mask"].as_u64(), "{name}: plant");
        if g.get("solutions").is_none() {
            continue; // n > 16: stream only (exercises sample's set branch)
        }
        let mut set = SolutionSet::full(n);
        set.add_clauses(&st.clauses);
        let sols: Vec<u64> = set.to_vec().into_iter().map(u64::from).collect();
        assert_eq!(sols, u64s(&g["solutions"]), "{name}: solutions");
        let info = PrefixInfo { n, k, m, clauses: &st.clauses, extras_seed: 0 };
        let row = analyze(&set, &info, &AnalyzeOpts::default());
        let opt = |v: &Value| v.as_u64().map(|x| x as usize);
        assert_eq!(row.n_edges, g["n_edges"].as_u64().unwrap() as usize, "{name}");
        assert_eq!(row.n_faces, g["n_faces"].as_u64().unwrap() as usize, "{name}");
        assert_eq!(row.n_cubes, g["n_cubes"].as_u64().unwrap() as usize, "{name}");
        assert_eq!(row.built_dim as u64, g["built_dim"].as_u64().unwrap(), "{name}");
        assert_eq!(row.beta0, g["beta0"].as_u64().unwrap() as usize, "{name}");
        assert_eq!(row.beta1, g["beta1"].as_u64().unwrap() as usize, "{name}");
        assert_eq!(row.beta2, opt(&g["beta2"]), "{name}");
        assert_eq!(row.skeleton_beta1, g["skeleton_beta1"].as_u64().unwrap() as usize, "{name}");
        assert_eq!(row.cubical_beta1, opt(&g["cubical_beta1"]), "{name}");
        assert_eq!(row.girth.map(|g| g as usize), opt(&g["girth"]), "{name}");
    }
    assert_eq!(count, 5, "five golden examples");
}
