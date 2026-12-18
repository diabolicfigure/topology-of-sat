//! Persistent homology of a clause stream.
//!
//! Adding clauses only removes cells: K(m+1) ⊆ K(m), a *decreasing*
//! filtration in the prefix length m. Read backwards (m from the end of the
//! stream down to `m_start`) it is an ordinary increasing filtration, which
//! we reduce with the standard algorithm plus clearing.
//!
//! For a cell c of K(m_start), `last(c)` is the largest prefix length at
//! which c is still present: c ∈ K(m) ⇔ m ≤ last(c). For a vertex,
//! last(v) = index of the first clause it falsifies (or `m_end` if none);
//! for a cell, the minimum over its vertices.
//!
//! In the reversed filtration a cell enters at "time" last(c); cells are
//! ordered by decreasing last, then by dimension, then by index (a valid
//! filtration order: a face never comes after a cell containing it, since
//! last(face) ≥ last(cell)). A persistence pair (σ, τ) means a class created
//! by σ is killed by τ; the class exists in K(m) exactly for
//! last(τ) < m ≤ last(σ). In forward (clause) time that is the bar
//!
//!   birth = last(τ) + 1,  death = last(σ) + 1   (absent from K(death)),
//!
//! with death = ∞ if last(σ) = m_end (survives the whole stream). An
//! unpaired positive σ gives an essential class of K(m_start): birth is
//! censored at m_start. The β_k of K(m) equals the number of dim-k bars
//! with birth ≤ m < death; `tests` check this against direct computation.

use crate::sparse::{reduce, ReduceOptions, NONE};
use serde::{Deserialize, Serialize};
use tlab_core::{build_complex, ClauseStream, SolutionSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bar {
    pub dim: u8,
    /// first prefix length m at which the class exists
    pub birth_m: usize,
    /// first prefix length m at which it no longer exists (None: never, within the stream)
    pub death_m: Option<usize>,
    /// true if the class already existed at m_start (birth is a lower bound)
    pub birth_censored: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Barcode {
    pub n: u32,
    pub m_start: usize,
    pub m_end: usize,
    /// highest homological dimension whose bars are exact (1 or 2)
    pub max_exact_dim: u8,
    pub bars: Vec<Bar>,
}

impl Barcode {
    pub fn betti_at(&self, dim: u8, m: usize) -> usize {
        self.bars
            .iter()
            .filter(|b| b.dim == dim && b.birth_m <= m && b.death_m.map_or(true, |d| m < d))
            .count()
    }

    pub fn alpha(&self, m: usize) -> f64 {
        m as f64 / self.n as f64
    }
}

/// Barcode of the stream prefixes m_start..=m_end (m_end ≤ stream length).
/// `max_dim` = 3 gives exact bars in dims 0..2, 2 gives dims 0..1.
pub fn stream_barcode(stream: &ClauseStream, m_start: usize, m_end: usize, max_dim: u8) -> Barcode {
    stream_barcode_impl(stream, m_start, m_end, max_dim, false).0
}

/// As `stream_barcode`, plus a representative cycle (list of edges) for each
/// dimension-1 bar, parallel to `bars` (None for other dimensions).
///
/// The representative of a bar created by the positive edge σ is the V-column
/// of σ in the (uncleared) reduction of ∂₁: a cycle made of σ and edges that
/// come earlier in the reversed filtration, i.e. edges present whenever σ is.
/// It therefore lies in K(m) for every m in the bar and represents the class
/// born at σ.
pub fn stream_barcode_with_reps(
    stream: &ClauseStream,
    m_start: usize,
    m_end: usize,
    max_dim: u8,
) -> (Barcode, Vec<Option<Vec<tlab_core::Cell>>>) {
    let (bc, reps) = stream_barcode_impl(stream, m_start, m_end, max_dim, true);
    (bc, reps.unwrap())
}

#[allow(clippy::type_complexity)]
fn stream_barcode_impl(
    stream: &ClauseStream,
    m_start: usize,
    m_end: usize,
    max_dim: u8,
    want_reps: bool,
) -> (Barcode, Option<Vec<Option<Vec<tlab_core::Cell>>>>) {
    assert!(m_start <= m_end && m_end <= stream.clauses.len());
    assert!(max_dim == 2 || max_dim == 3);
    let mut set = SolutionSet::full(stream.n);
    set.add_clauses(&stream.clauses[..m_start]);
    let cx = build_complex(&set, max_dim);

    // last(v)
    let last_v: Vec<usize> = cx
        .vertices
        .iter()
        .map(|&x| {
            (m_start..m_end)
                .find(|&j| !tlab_core::formula::clause_satisfied(x, &stream.clauses[j]))
                .unwrap_or(m_end)
        })
        .collect();
    let last_e: Vec<usize> = cx.d1.iter().map(|&[a, b]| last_v[a as usize].min(last_v[b as usize])).collect();
    let last_f: Vec<usize> = cx.d2.iter().map(|bd| bd.iter().map(|&e| last_e[e as usize]).min().unwrap()).collect();
    let last_c: Vec<usize> = cx.d3.iter().map(|bd| bd.iter().map(|&f| last_f[f as usize]).min().unwrap()).collect();

    // global order: decreasing last, then dim, then index
    let mut cells: Vec<(usize, u8, u32)> = Vec::new();
    for (k, lasts) in [&last_v, &last_e, &last_f, &last_c].iter().enumerate() {
        for (i, &l) in lasts.iter().enumerate() {
            cells.push((l, k as u8, i as u32));
        }
    }
    cells.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let total = cells.len();
    // position of each (dim, index)
    let mut pos: [Vec<u32>; 4] = [
        vec![0; last_v.len()],
        vec![0; last_e.len()],
        vec![0; last_f.len()],
        vec![0; last_c.len()],
    ];
    for (p, &(_, k, i)) in cells.iter().enumerate() {
        pos[k as usize][i as usize] = p as u32;
    }
    let boundary = |k: u8, i: u32| -> Vec<u32> {
        let mut col: Vec<u32> = match k {
            0 => vec![],
            1 => cx.d1[i as usize].iter().map(|&v| pos[0][v as usize]).collect(),
            2 => cx.d2[i as usize].iter().map(|&e| pos[1][e as usize]).collect(),
            _ => cx.d3[i as usize].iter().map(|&f| pos[2][f as usize]).collect(),
        };
        col.sort_unstable();
        col
    };

    // Reduce dimension by dimension, highest first (twist), each over the
    // global order restricted to that dimension; clearing skips columns of
    // cells that are lows (they are positive => their column reduces to 0).
    let mut paired_with: Vec<u32> = vec![NONE; total]; // σ -> τ
    let mut is_negative = vec![false; total];
    for k in (1..=max_dim).rev() {
        let idx: Vec<usize> = (0..total).filter(|&p| cells[p].1 == k).collect();
        let cols: Vec<Vec<u32>> = idx.iter().map(|&p| boundary(k, cells[p].2)).collect();
        let skip: Vec<bool> = idx.iter().map(|&p| paired_with[p] != NONE).collect();
        let red = reduce(&cols, total, Some(&skip), ReduceOptions::default());
        for (j, &p) in idx.iter().enumerate() {
            let l = red.low[j];
            if l != NONE {
                paired_with[l as usize] = p as u32;
                is_negative[p] = true;
            }
        }
    }

    // Optional cycle representatives for dimension-1 bars.
    let mut rep_of_pos: Vec<Option<Vec<tlab_core::Cell>>> = Vec::new();
    if want_reps {
        rep_of_pos = vec![None; total];
        let idx1: Vec<usize> = (0..total).filter(|&p| cells[p].1 == 1).collect();
        let cols: Vec<Vec<u32>> = idx1.iter().map(|&p| boundary(1, cells[p].2)).collect();
        let red = reduce(&cols, total, None, ReduceOptions { keep_reduced: false, keep_v: true });
        let v = red.v.unwrap();
        for (j, &p) in idx1.iter().enumerate() {
            if red.low[j] == NONE {
                rep_of_pos[p] = Some(v[j].iter().map(|&i| cx.edges[cells[idx1[i as usize]].2 as usize]).collect());
            }
        }
    }

    let max_exact_dim = max_dim - 1;
    let mut bars: Vec<(Bar, Option<Vec<tlab_core::Cell>>)> = Vec::new();
    for (p, &(last_sigma, k, _)) in cells.iter().enumerate() {
        if k > max_exact_dim || is_negative[p] {
            continue;
        }
        let death_m = if last_sigma >= m_end { None } else { Some(last_sigma + 1) };
        let tau = paired_with[p];
        let rep = if want_reps && k == 1 { rep_of_pos[p].take() } else { None };
        if tau != NONE {
            let last_tau = cells[tau as usize].0;
            if last_tau == last_sigma {
                continue; // zero-length
            }
            bars.push((Bar { dim: k, birth_m: last_tau + 1, death_m, birth_censored: false }, rep));
        } else {
            bars.push((Bar { dim: k, birth_m: m_start, death_m, birth_censored: true }, rep));
        }
    }
    bars.sort_by_key(|(b, _)| (b.dim, b.birth_m, b.death_m.unwrap_or(usize::MAX)));
    let reps = want_reps.then(|| bars.iter().map(|(_, r)| r.clone()).collect());
    let bars = bars.into_iter().map(|(b, _)| b).collect();
    (Barcode { n: stream.n, m_start, m_end, max_exact_dim, bars }, reps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::betti::betti;
    use tlab_core::{clause_stream, Kind};

    #[test]
    fn representatives_are_cycles_present_throughout_their_bar() {
        for (seed, kind) in [(1001, Kind::Uniform), (1018, Kind::Planted), (21, Kind::Uniform)] {
            let st = clause_stream(10, 3, 50, kind, seed);
            let (bc, reps) = stream_barcode_with_reps(&st, 10, 50, 3);
            assert_eq!(bc, stream_barcode(&st, 10, 50, 3));
            for (bar, rep) in bc.bars.iter().zip(&reps) {
                if bar.dim != 1 {
                    assert!(rep.is_none());
                    continue;
                }
                let rep = rep.as_ref().expect("dim-1 bars have a representative");
                // a cycle: every vertex has even degree
                let mut deg = std::collections::HashMap::new();
                for e in rep {
                    for v in e.vertices() {
                        *deg.entry(v).or_insert(0) += 1;
                    }
                }
                assert!(deg.values().all(|d| d % 2 == 0));
                // present at every prefix of the bar
                let end = bar.death_m.unwrap_or(50 + 1).min(50 + 1);
                for m in bar.birth_m..end {
                    let mut set = SolutionSet::full(10);
                    set.add_clauses(&st.clauses[..m]);
                    assert!(rep.iter().all(|e| e.vertices().iter().all(|&v| set.contains(v))));
                }
            }
        }
    }

    #[test]
    fn barcode_reproduces_betti_at_every_prefix() {
        for (seed, kind) in [(1001, Kind::Uniform), (1018, Kind::Planted), (7, Kind::Uniform), (8, Kind::Planted)] {
            for n in [8u32, 10, 11] {
                let m_end = 5 * n as usize;
                let st = clause_stream(n, 3, m_end, kind, seed);
                let m_start = n as usize; // alpha = 1
                for max_dim in [2u8, 3] {
                    let bc = stream_barcode(&st, m_start, m_end, max_dim);
                    let mut set = SolutionSet::full(n);
                    set.add_clauses(&st.clauses[..m_start]);
                    for m in m_start..=m_end {
                        if m > m_start {
                            set.add_clause(&st.clauses[m - 1]);
                        }
                        let b = betti(&build_complex(&set, max_dim));
                        assert_eq!(bc.betti_at(0, m), b.beta0, "β0 n={n} seed={seed} m={m}");
                        assert_eq!(bc.betti_at(1, m), b.beta1, "β1 n={n} seed={seed} m={m}");
                        if max_dim == 3 {
                            assert_eq!(bc.betti_at(2, m), b.beta2.unwrap(), "β2 n={n} seed={seed} m={m}");
                        }
                    }
                }
            }
        }
    }
}
