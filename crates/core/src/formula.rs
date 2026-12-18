//! k-SAT clause streams, identical to `satlab.generators.clause_stream`.

use crate::pyrandom::PyRandom;
use serde::{Deserialize, Serialize};

/// A clause as DIMACS literals (±1..±n), sorted by `(|lit|, lit)`.
pub type Clause = Vec<i32>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Uniform,
    Planted,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Uniform => "uniform",
            Kind::Planted => "planted",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        match s.trim() {
            "uniform" => Some(Kind::Uniform),
            "planted" => Some(Kind::Planted),
            _ => None,
        }
    }
}

/// An ordered clause list: its prefixes form a growing (monotone) family.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClauseStream {
    pub n: u32,
    pub k: u32,
    pub kind: Kind,
    pub seed: i64,
    pub clauses: Vec<Clause>,
    pub planted_mask: Option<u32>,
}

/// `True` iff the assignment `mask` (variable i is bit i-1) satisfies `clause`.
pub fn clause_satisfied(mask: u32, clause: &[i32]) -> bool {
    clause.iter().any(|&lit| {
        let bit = (mask >> (lit.unsigned_abs() - 1)) & 1;
        (lit > 0) == (bit == 1)
    })
}

pub fn satisfies(mask: u32, clauses: &[Clause]) -> bool {
    clauses.iter().all(|c| clause_satisfied(mask, c))
}

/// Mirror of `satlab.generators._random_clause`.
fn random_clause(n: u32, k: u32, rng: &mut PyRandom, variables: &[i32]) -> Clause {
    let chosen = rng.sample(variables, k as usize);
    let mut lits: Vec<i32> = chosen
        .into_iter()
        .map(|v| if rng.randrange(2) == 1 { v } else { -v })
        .collect();
    lits.sort_by_key(|&lit| (lit.abs(), lit));
    debug_assert!(n >= k);
    lits
}

/// Mirror of `satlab.generators.clause_stream(n, k, m, random.Random(seed), family=kind)`.
pub fn clause_stream(n: u32, k: u32, m: usize, kind: Kind, seed: i64) -> ClauseStream {
    assert!(n >= 1 && n <= 30, "n must be in 1..=30");
    assert!(k >= 1 && k <= n, "need 1 <= k <= n");
    let mut rng = PyRandom::new(seed as i128);
    let plant = match kind {
        Kind::Planted => Some(rng.randrange(1u64 << n) as u32),
        Kind::Uniform => None,
    };
    let variables: Vec<i32> = (1..=n as i32).collect();
    let mut clauses = Vec::with_capacity(m);
    while clauses.len() < m {
        let clause = random_clause(n, k, &mut rng, &variables);
        if let Some(p) = plant {
            if !clause_satisfied(p, &clause) {
                continue;
            }
        }
        clauses.push(clause);
    }
    ClauseStream { n, k, kind, seed, clauses, planted_mask: plant }
}

/// The lifecycle density grid of `satlab.lifecycle.lifecycle_alphas`.
pub fn lifecycle_alphas() -> Vec<f64> {
    let mut out = vec![1.00, 1.25];
    for i in 0..21 {
        out.push(((1.5 + i as f64 * 0.1) * 10.0).round() / 10.0);
    }
    out.extend([3.75, 4.00, 4.25, 4.50, 4.75, 5.00]);
    out
}

/// Python's `round()` (banker's rounding on exact halves) of `alpha * n`.
pub fn py_round(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 {
        let f = x.floor();
        if (f as i64) % 2 == 0 {
            f as i64
        } else {
            f as i64 + 1
        }
    } else {
        r as i64
    }
}

/// `satlab.lifecycle.m_schedule`: distinct clause counts, first alpha wins.
pub fn m_schedule(n: u32, alphas: &[f64]) -> Vec<(f64, usize)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for &a in alphas {
        let m = py_round(a * n as f64) as usize;
        if seen.insert(m) {
            out.push((a, m));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planted_prefixes_stay_sat() {
        let s = clause_stream(10, 3, 60, Kind::Planted, 5);
        let p = s.planted_mask.unwrap();
        assert!(satisfies(p, &s.clauses));
    }

    #[test]
    fn py_round_is_bankers() {
        assert_eq!(py_round(0.5), 0);
        assert_eq!(py_round(1.5), 2);
        assert_eq!(py_round(2.5), 2);
        assert_eq!(py_round(17.5), 18);
        assert_eq!(py_round(17.4999), 17);
    }
}
