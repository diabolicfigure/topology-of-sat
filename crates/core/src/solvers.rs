//! Algorithmic-hardness probes (plan §2.5): WalkSAT and survey propagation.
//!
//! Both are seeded and deterministic. The hardness measure is a *count*
//! (flips, iterations), not wall time, so it is reproducible across machines.

use crate::formula::{clause_satisfied, Clause};
use serde::{Deserialize, Serialize};

/// SplitMix64: small, seedable, good enough for local search.
#[derive(Clone)]
pub struct SplitMix(u64);

impl SplitMix {
    pub fn new(seed: u64) -> Self {
        SplitMix(seed ^ 0x2545_f491_4f6c_dd1d)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WalkSatResult {
    pub tries: u32,
    pub solved: u32,
    /// Median flips over tries; an unsolved try counts as `max_flips`.
    pub median_flips: Option<u64>,
    pub mean_flips: Option<f64>,
}

/// WalkSAT/SKC with noise `p`.
pub fn walksat_once(n: u32, clauses: &[Clause], p: f64, max_flips: u64, rng: &mut SplitMix) -> Option<u64> {
    if clauses.is_empty() {
        return Some(0);
    }
    let nv = n as usize;
    let mut occurs: Vec<Vec<usize>> = vec![Vec::new(); nv];
    for (ci, c) in clauses.iter().enumerate() {
        for &lit in c {
            occurs[lit.unsigned_abs() as usize - 1].push(ci);
        }
    }
    let mut assign = (rng.next_u64() as u32) & if n == 32 { u32::MAX } else { (1 << n) - 1 };
    let lit_true = |a: u32, lit: i32| ((a >> (lit.unsigned_abs() - 1)) & 1 == 1) == (lit > 0);
    let mut true_count: Vec<u32> =
        clauses.iter().map(|c| c.iter().filter(|&&l| lit_true(assign, l)).count() as u32).collect();
    let mut unsat: Vec<usize> = Vec::new();
    let mut pos = vec![usize::MAX; clauses.len()];
    for (ci, &t) in true_count.iter().enumerate() {
        if t == 0 {
            pos[ci] = unsat.len();
            unsat.push(ci);
        }
    }
    for flips in 0..max_flips {
        if unsat.is_empty() {
            return Some(flips);
        }
        let ci = unsat[rng.below(unsat.len())];
        let clause = &clauses[ci];
        // break count of flipping v: clauses where v's literal is the only true one
        let breaks: Vec<u32> = clause
            .iter()
            .map(|&lit| {
                let v = lit.unsigned_abs() as usize - 1;
                occurs[v]
                    .iter()
                    .filter(|&&cj| {
                        true_count[cj] == 1
                            && clauses[cj].iter().any(|&l| l.unsigned_abs() as usize - 1 == v && lit_true(assign, l))
                    })
                    .count() as u32
            })
            .collect();
        let min_break = *breaks.iter().min().unwrap();
        let pick = if min_break == 0 || rng.unit() >= p {
            let best: Vec<usize> = (0..clause.len()).filter(|&k| breaks[k] == min_break).collect();
            best[rng.below(best.len())]
        } else {
            rng.below(clause.len())
        };
        let v = clause[pick].unsigned_abs() as usize - 1;
        assign ^= 1 << v;
        for &cj in &occurs[v] {
            let was = true_count[cj];
            let now = clauses[cj].iter().filter(|&&l| lit_true(assign, l)).count() as u32;
            true_count[cj] = now;
            if was == 0 && now > 0 {
                let k = pos[cj];
                let last = *unsat.last().unwrap();
                unsat.swap_remove(k);
                if k < unsat.len() {
                    pos[last] = k;
                }
                pos[cj] = usize::MAX;
            } else if was > 0 && now == 0 {
                pos[cj] = unsat.len();
                unsat.push(cj);
            }
        }
    }
    if unsat.is_empty() {
        Some(max_flips)
    } else {
        None
    }
}

pub fn walksat(n: u32, clauses: &[Clause], tries: u32, max_flips: u64, seed: u64) -> WalkSatResult {
    let mut rng = SplitMix::new(seed);
    let mut flips: Vec<u64> = Vec::new();
    let mut solved = 0;
    for _ in 0..tries {
        match walksat_once(n, clauses, 0.5, max_flips, &mut rng) {
            Some(f) => {
                solved += 1;
                flips.push(f);
            }
            None => flips.push(max_flips),
        }
    }
    flips.sort_unstable();
    WalkSatResult {
        tries,
        solved,
        median_flips: flips.get(flips.len() / 2).copied(),
        mean_flips: if flips.is_empty() { None } else { Some(flips.iter().sum::<u64>() as f64 / flips.len() as f64) },
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SpResult {
    /// First SP run on the full formula converged.
    pub converged: bool,
    /// Max survey after first convergence exceeds 1e-2 (non-paramagnetic).
    pub nontrivial: bool,
    pub iterations: u32,
    /// Variables fixed by SP decimation before handing over to WalkSAT.
    pub decimated: u32,
    /// SP-guided decimation (+ WalkSAT on the trivial remainder) found a solution.
    pub solved: bool,
}

struct SpRun {
    converged: bool,
    iterations: u32,
    eta: Vec<Vec<f64>>, // eta[a][slot]
}

fn sp_iterate(n: usize, clauses: &[Clause], rng: &mut SplitMix, max_iter: u32, eps: f64) -> SpRun {
    // occurrences: var -> (clause, slot, sign)
    let mut occ: Vec<Vec<(usize, usize, bool)>> = vec![Vec::new(); n];
    for (a, c) in clauses.iter().enumerate() {
        for (s, &lit) in c.iter().enumerate() {
            occ[lit.unsigned_abs() as usize - 1].push((a, s, lit > 0));
        }
    }
    let mut eta: Vec<Vec<f64>> = clauses.iter().map(|c| c.iter().map(|_| rng.unit()).collect()).collect();
    for it in 1..=max_iter {
        let mut max_change: f64 = 0.0;
        for a in 0..clauses.len() {
            for s in 0..clauses[a].len() {
                let mut prod = 1.0;
                for (t, &lit_j) in clauses[a].iter().enumerate() {
                    if t == s {
                        continue;
                    }
                    let j = lit_j.unsigned_abs() as usize - 1;
                    let sign_a = lit_j > 0;
                    let (mut p_same, mut p_opp) = (1.0, 1.0);
                    for &(b, sb, sign_b) in &occ[j] {
                        if b == a {
                            continue;
                        }
                        let f = 1.0 - eta[b][sb];
                        if sign_b == sign_a {
                            p_same *= f;
                        } else {
                            p_opp *= f;
                        }
                    }
                    let pu = (1.0 - p_opp) * p_same;
                    let ps = (1.0 - p_same) * p_opp;
                    let p0 = p_same * p_opp;
                    let denom = pu + ps + p0;
                    prod *= if denom > 0.0 { pu / denom } else { 0.0 };
                }
                max_change = max_change.max((prod - eta[a][s]).abs());
                eta[a][s] = prod;
            }
        }
        if max_change < eps {
            return SpRun { converged: true, iterations: it, eta };
        }
    }
    SpRun { converged: false, iterations: max_iter, eta }
}

/// Simplify `clauses` under `var := value` (variable index 0-based). None on contradiction.
fn assign_var(clauses: &[Clause], var: usize, value: bool) -> Option<Vec<Clause>> {
    let mut out = Vec::with_capacity(clauses.len());
    for c in clauses {
        if c.iter().any(|&l| l.unsigned_abs() as usize - 1 == var && (l > 0) == value) {
            continue;
        }
        let rest: Clause = c.iter().copied().filter(|&l| l.unsigned_abs() as usize - 1 != var).collect();
        if rest.is_empty() {
            return None;
        }
        out.push(rest);
    }
    Some(out)
}

/// Survey-propagation-guided decimation (Braunstein–Mézard–Zecchina), one variable per step.
pub fn survey_propagation(n: u32, clauses: &[Clause], seed: u64) -> SpResult {
    const MAX_ITER: u32 = 1000;
    const EPS: f64 = 1e-3;
    const TRIVIAL: f64 = 1e-2;
    let nv = n as usize;
    let mut rng = SplitMix::new(seed);
    let mut res = SpResult::default();
    let mut current: Vec<Clause> = clauses.to_vec();
    let mut fixed: Vec<Option<bool>> = vec![None; nv];
    let mut first = true;
    loop {
        if current.is_empty() {
            res.solved = true;
            break;
        }
        let run = sp_iterate(nv, &current, &mut rng, MAX_ITER, EPS);
        let max_eta = run.eta.iter().flatten().fold(0.0f64, |m, &e| m.max(e));
        if first {
            res.converged = run.converged;
            res.iterations = run.iterations;
            res.nontrivial = run.converged && max_eta > TRIVIAL;
            first = false;
        }
        if !run.converged || max_eta <= TRIVIAL {
            // Trivial (or failed) surveys: hand the remainder to WalkSAT. The
            // remaining clauses mention only unfixed variables.
            res.solved = walksat_once(n, &current, 0.5, 100_000, &mut rng).is_some();
            break;
        }
        // biases
        let mut best: Option<(f64, usize, bool)> = None;
        for v in 0..nv {
            if fixed[v].is_some() {
                continue;
            }
            let (mut pp, mut pm) = (1.0, 1.0);
            let mut seen = false;
            for (a, c) in current.iter().enumerate() {
                for (s, &lit) in c.iter().enumerate() {
                    if lit.unsigned_abs() as usize - 1 == v {
                        seen = true;
                        let f = 1.0 - run.eta[a][s];
                        if lit > 0 {
                            pp *= f;
                        } else {
                            pm *= f;
                        }
                    }
                }
            }
            if !seen {
                continue;
            }
            let w_plus = (1.0 - pp) * pm;
            let w_minus = (1.0 - pm) * pp;
            let w0 = pp * pm;
            let z = w_plus + w_minus + w0;
            if z <= 0.0 {
                continue;
            }
            let bias = (w_plus - w_minus).abs() / z;
            if best.map_or(true, |(b, _, _)| bias > b) {
                best = Some((bias, v, w_plus > w_minus));
            }
        }
        let Some((_, v, value)) = best else {
            res.solved = current.is_empty();
            break;
        };
        fixed[v] = Some(value);
        res.decimated += 1;
        match assign_var(&current, v, value) {
            Some(next) => current = next,
            None => {
                res.solved = false;
                break;
            }
        }
    }
    res
}

/// Check helper used by tests: does `assign` satisfy all clauses?
pub fn check_assignment(assign: u32, clauses: &[Clause]) -> bool {
    clauses.iter().all(|c| clause_satisfied(assign, c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::{clause_stream, Kind};

    #[test]
    fn walksat_solves_planted() {
        let s = clause_stream(14, 3, 56, Kind::Planted, 3);
        let r = walksat(14, &s.clauses, 5, 100_000, 1);
        assert_eq!(r.solved, 5);
    }

    #[test]
    fn walksat_fails_on_unsat() {
        let clauses = vec![vec![1], vec![-1]];
        assert!(walksat_once(1, &clauses, 0.5, 1000, &mut SplitMix::new(1)).is_none());
    }

    #[test]
    fn sp_runs_and_is_deterministic() {
        let s = clause_stream(14, 3, 56, Kind::Planted, 9);
        let a = survey_propagation(14, &s.clauses, 5);
        let b = survey_propagation(14, &s.clauses, 5);
        assert_eq!((a.converged, a.iterations, a.solved, a.decimated), (b.converged, b.iterations, b.solved, b.decimated));
    }
}
