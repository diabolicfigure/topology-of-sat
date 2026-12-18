//! CSV / JSON writers. The main CSV uses the Python column order and value
//! formatting (None → empty, bools as True/False, floats as Python repr) so
//! `tlab crossval` and the Python tooling read both outputs the same way.

use crate::analysis::Row;
use crate::run::FamilyRecord;
use crate::score::py_float;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

pub const FIELDNAMES: [&str; 23] = [
    "family_id",
    "n",
    "k",
    "family",
    "seed",
    "planted_mask",
    "alpha_target",
    "alpha",
    "m",
    "n_solutions",
    "beta0",
    "beta1",
    "beta2",
    "skeleton_beta1",
    "cubical_beta1",
    "fill_gap",
    "girth",
    "truncated",
    "n_edges",
    "n_faces",
    "n_cubes",
    "built_dim",
    "total_ms",
];

pub const EXTRA_FIELDS: [&str; 19] = [
    "collapsed",
    "cluster_sizes",
    "largest_cluster_frac",
    "frozen_frac",
    "frozen_frac_largest_cluster",
    "mean_hamming",
    "hamming_diameter",
    "mean_cluster_diameter",
    "overlap_exact",
    "overlap_gap",
    "overlap_hist",
    "walksat_solved",
    "walksat_median_flips",
    "walksat_mean_flips",
    "sp_converged",
    "sp_nontrivial",
    "sp_iterations",
    "sp_decimated",
    "sp_solved",
];

fn opt<T: ToString>(v: Option<T>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}
fn optf(v: Option<f64>) -> String {
    v.map(py_float).unwrap_or_default()
}
fn pyb(b: bool) -> String {
    if b { "True" } else { "False" }.to_string()
}
fn optb(v: Option<bool>) -> String {
    v.map(pyb).unwrap_or_default()
}
fn join<T: ToString>(v: &[T]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(";")
}

pub fn row_fields(r: &Row) -> Vec<String> {
    vec![
        r.family_id.to_string(),
        r.n.to_string(),
        r.k.to_string(),
        r.family.clone(),
        r.seed.to_string(),
        opt(r.planted_mask),
        py_float(r.alpha_target),
        py_float(r.alpha),
        r.m.to_string(),
        r.n_solutions.to_string(),
        r.beta0.to_string(),
        r.beta1.to_string(),
        opt(r.beta2),
        r.skeleton_beta1.to_string(),
        opt(r.cubical_beta1),
        opt(r.fill_gap),
        opt(r.girth),
        pyb(r.truncated),
        r.n_edges.to_string(),
        r.n_faces.to_string(),
        r.n_cubes.to_string(),
        r.built_dim.to_string(),
        py_float(r.total_ms),
    ]
}

pub fn extra_fields(r: &Row) -> Vec<String> {
    let mut out = vec![pyb(r.collapsed)];
    match &r.extras {
        None => out.extend(std::iter::repeat_n(String::new(), EXTRA_FIELDS.len() - 1)),
        Some(e) => {
            let s = &e.space;
            out.extend([
                join(&s.cluster_sizes),
                optf(s.largest_cluster_frac),
                optf(s.frozen_frac),
                optf(s.frozen_frac_largest_cluster),
                optf(s.mean_hamming),
                opt(s.hamming_diameter),
                optf(s.mean_cluster_diameter),
                pyb(s.overlap_exact),
                opt(s.overlap_gap),
                join(&s.overlap_hist),
                opt(e.walksat_solved),
                opt(e.walksat_median_flips),
                optf(e.walksat_mean_flips),
                optb(e.sp_converged),
                optb(e.sp_nontrivial),
                opt(e.sp_iterations),
                opt(e.sp_decimated),
                optb(e.sp_solved),
            ]);
        }
    }
    out
}

pub fn write_rows_csv(path: &Path, records: &[&FamilyRecord]) -> std::io::Result<()> {
    let mut w = BufWriter::new(File::create(path)?);
    let header: Vec<&str> = FIELDNAMES.iter().chain(EXTRA_FIELDS.iter()).copied().collect();
    writeln!(w, "{}", header.join(","))?;
    for rec in records {
        for r in &rec.rows {
            let mut f = row_fields(r);
            f.extend(extra_fields(r));
            writeln!(w, "{}", f.join(","))?;
        }
    }
    w.flush()
}

pub const NULL_FIELDNAMES: [&str; 10] =
    ["family_id", "family", "seed", "rep", "alpha_target", "m", "n_solutions", "beta0", "cubical_beta1", "beta2"];

pub fn write_null_csv(path: &Path, records: &[&FamilyRecord]) -> std::io::Result<()> {
    let mut w = BufWriter::new(File::create(path)?);
    writeln!(w, "{}", NULL_FIELDNAMES.join(","))?;
    for rec in records {
        for r in &rec.null_rows {
            writeln!(
                w,
                "{},{},{},{},{},{},{},{},{},{}",
                r.family_id,
                r.family,
                r.seed,
                r.rep,
                py_float(r.alpha_target),
                r.m,
                r.n_solutions,
                r.beta0,
                opt(r.cubical_beta1),
                opt(r.beta2)
            )?;
        }
    }
    w.flush()
}

pub fn write_barcodes(path: &Path, records: &[&FamilyRecord]) -> std::io::Result<()> {
    let list: Vec<serde_json::Value> = records
        .iter()
        .map(|r| {
            serde_json::json!({
                "family_id": r.family_id,
                "family": r.kind.as_str(),
                "seed": r.seed,
                "consistent": r.barcode_consistent,
                "barcode": r.barcode,
            })
        })
        .collect();
    std::fs::write(path, serde_json::to_string(&list).unwrap())
}
