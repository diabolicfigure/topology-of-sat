//! Cross-validation of the Rust engine against the Python reference CSVs.
//!
//! Every column except timing (and Rust-only extras) must be equal as text.

use std::collections::HashMap;
use std::path::Path;

pub struct CsvTable {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

pub fn read_csv(path: &Path) -> Result<CsvTable, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut lines = text.lines();
    let header: Vec<String> = lines.next().ok_or("empty csv")?.split(',').map(|s| s.trim().to_string()).collect();
    let rows = lines.filter(|l| !l.trim().is_empty()).map(|l| l.split(',').map(|s| s.trim().to_string()).collect()).collect();
    Ok(CsvTable { header, rows })
}

#[derive(Debug, Default)]
pub struct CrossvalReport {
    pub rows_compared: usize,
    pub columns_compared: Vec<String>,
    pub mismatches: Vec<String>,
}

impl CrossvalReport {
    pub fn ok(&self) -> bool {
        self.mismatches.is_empty() && self.rows_compared > 0
    }
}

const IGNORED: [&str; 4] = ["total_ms", "enumerate_ms", "complex_ms", "homology_ms"];

/// Compare two tables on their shared columns, keyed by `key_cols`.
pub fn compare(reference: &CsvTable, candidate: &CsvTable, key_cols: &[&str]) -> CrossvalReport {
    let mut report = CrossvalReport::default();
    let cols: Vec<String> = reference
        .header
        .iter()
        .filter(|c| candidate.header.contains(c) && !IGNORED.contains(&c.as_str()))
        .cloned()
        .collect();
    let idx = |t: &CsvTable, c: &str| t.header.iter().position(|h| h == c).unwrap();
    let key = |t: &CsvTable, r: &Vec<String>| key_cols.iter().map(|c| r[idx(t, c)].clone()).collect::<Vec<_>>().join("|");
    let cand: HashMap<String, &Vec<String>> = candidate.rows.iter().map(|r| (key(candidate, r), r)).collect();
    if reference.rows.len() != candidate.rows.len() {
        report.mismatches.push(format!("row count: reference {} vs candidate {}", reference.rows.len(), candidate.rows.len()));
    }
    for r in &reference.rows {
        let k = key(reference, r);
        let Some(c) = cand.get(&k) else {
            report.mismatches.push(format!("missing row {k}"));
            continue;
        };
        report.rows_compared += 1;
        for col in &cols {
            let (a, b) = (&r[idx(reference, col)], &c[idx(candidate, col)]);
            if a != b {
                report.mismatches.push(format!("{k}: {col}: python={a} rust={b}"));
            }
        }
    }
    report.columns_compared = cols;
    report
}
