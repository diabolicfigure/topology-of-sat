//! Elementary collapses of the built skeleton of K(S).
//!
//! A k-cell σ with exactly one coface τ (a (k+1)-cell) is a *free face*.
//! τ is then maximal: in a cubical complex every k-face of a (k+2)-cube lies
//! in exactly two of that cube's facets, so a (k+2)-cell above τ would give σ
//! a second coface. Removing the pair (σ, τ) is an elementary collapse, a
//! homotopy equivalence, so every homology group of the built skeleton is
//! unchanged. For the 3-skeleton that gives exact H₀, H₁, H₂ of K(S); for
//! the 2-skeleton exact H₀, H₁.
//!
//! Collapsing shrinks the boundary matrices (often by orders of magnitude at
//! low clause density) before the GF(2) reduction runs.

use crate::betti::{sorted_cols, Betti};
use crate::sparse::{reduce, ReduceOptions, NONE};
use tlab_core::stats::UnionFind;
use tlab_core::CubicalComplex;

/// A complex given only by its cells' boundaries (indices into dim-1).
#[derive(Clone, Debug, Default)]
pub struct CellComplex {
    /// counts[k] = number of k-cells.
    pub counts: Vec<usize>,
    /// bd[k][c] = sorted boundary of k-cell c (bd[0] is empty).
    pub bd: Vec<Vec<Vec<u32>>>,
}

impl CellComplex {
    pub fn from_cubical(cx: &CubicalComplex) -> Self {
        let mut counts = vec![cx.n_vertices(), cx.n_edges()];
        let mut bd = vec![Vec::new(), sorted_cols(&cx.d1)];
        if cx.built_dim >= 2 {
            counts.push(cx.n_faces());
            bd.push(sorted_cols(&cx.d2));
        }
        if cx.built_dim >= 3 {
            counts.push(cx.n_cubes());
            bd.push(sorted_cols(&cx.d3));
        }
        CellComplex { counts, bd }
    }

    pub fn top_dim(&self) -> usize {
        self.counts.len() - 1
    }

    pub fn total_cells(&self) -> usize {
        self.counts.iter().sum()
    }
}

/// Collapse free faces until none is left; returns the reindexed complex.
pub fn collapse(cc: &CellComplex) -> CellComplex {
    let top = cc.top_dim();
    let mut alive: Vec<Vec<bool>> = cc.counts.iter().map(|&c| vec![true; c]).collect();
    // cofaces[k][c] = (k+1)-cells having c in their boundary
    let mut cofaces: Vec<Vec<Vec<u32>>> = cc.counts.iter().map(|&c| vec![Vec::new(); c]).collect();
    for k in 1..=top {
        for (t, b) in cc.bd[k].iter().enumerate() {
            for &s in b {
                cofaces[k - 1][s as usize].push(t as u32);
            }
        }
    }
    let mut live_cof: Vec<Vec<u32>> = cofaces.iter().map(|v| v.iter().map(|c| c.len() as u32).collect()).collect();
    let mut stack: Vec<(usize, u32)> = Vec::new();
    for k in 0..top {
        for c in 0..cc.counts[k] {
            if live_cof[k][c] == 1 {
                stack.push((k, c as u32));
            }
        }
    }
    while let Some((k, s)) = stack.pop() {
        if !alive[k][s as usize] || live_cof[k][s as usize] != 1 {
            continue;
        }
        let t = *cofaces[k][s as usize]
            .iter()
            .find(|&&t| alive[k + 1][t as usize])
            .expect("a live coface exists");
        alive[k][s as usize] = false;
        alive[k + 1][t as usize] = false;
        // τ disappears: its other facets lose a coface
        for &g in &cc.bd[k + 1][t as usize] {
            if g != s && alive[k][g as usize] {
                live_cof[k][g as usize] -= 1;
                if live_cof[k][g as usize] == 1 {
                    stack.push((k, g));
                }
            }
        }
        // σ disappears: its facets lose a coface
        if k >= 1 {
            for &g in &cc.bd[k][s as usize] {
                if alive[k - 1][g as usize] {
                    live_cof[k - 1][g as usize] -= 1;
                    if live_cof[k - 1][g as usize] == 1 {
                        stack.push((k - 1, g));
                    }
                }
            }
        }
        // cells of τ's dimension that had τ... none: τ is maximal, it has no live cofaces.
        debug_assert!(k + 1 == top || cofaces[k + 1][t as usize].iter().all(|&u| !alive[k + 2][u as usize]));
    }
    // reindex
    let mut new_index: Vec<Vec<u32>> = Vec::with_capacity(top + 1);
    let mut counts = Vec::with_capacity(top + 1);
    for k in 0..=top {
        let mut idx = vec![NONE; cc.counts[k]];
        let mut next = 0u32;
        for c in 0..cc.counts[k] {
            if alive[k][c] {
                idx[c] = next;
                next += 1;
            }
        }
        counts.push(next as usize);
        new_index.push(idx);
    }
    let mut bd = vec![Vec::new()];
    for k in 1..=top {
        let mut cols = Vec::with_capacity(counts[k]);
        for c in 0..cc.counts[k] {
            if alive[k][c] {
                let mut col: Vec<u32> = cc.bd[k][c]
                    .iter()
                    .map(|&g| {
                        let ni = new_index[k - 1][g as usize];
                        debug_assert!(ni != NONE, "a live cell's faces are live");
                        ni
                    })
                    .collect();
                col.sort_unstable();
                cols.push(col);
            }
        }
        bd.push(cols);
    }
    CellComplex { counts, bd }
}

/// Betti numbers (β₀, β₁, β₂ where the skeleton allows) of a cell complex.
pub fn betti_cells(cc: &CellComplex) -> (usize, Option<usize>, Option<usize>) {
    let top = cc.top_dim();
    let v = cc.counts[0];
    let mut uf = UnionFind::new(v);
    for col in &cc.bd[1] {
        uf.union(col[0], col[1]);
    }
    let b0 = uf.components;
    let rank1 = v - b0;
    let rank = |k: usize| -> usize {
        if k > top {
            0
        } else {
            reduce(&cc.bd[k], cc.counts[k - 1], None, ReduceOptions::default()).rank
        }
    };
    let b1 = (top >= 2).then(|| cc.counts[1] - rank1 - rank(2));
    let b2 = (top >= 3).then(|| cc.counts[2] - rank(2) - rank(3));
    (b0, b1, b2)
}

/// Betti numbers via collapse; same fields as `betti::betti`, except the
/// skeleton β₁ and ranks, which refer to the original complex.
pub fn betti_collapsed(cx: &CubicalComplex) -> Betti {
    let original = CellComplex::from_cubical(cx);
    let reduced = collapse(&original);
    let (b0, b1, b2) = betti_cells(&reduced);
    let v = cx.n_vertices();
    let rank_d1 = v - b0;
    let skeleton_beta1 = cx.n_edges() - rank_d1;
    let beta1 = b1.unwrap_or(skeleton_beta1);
    let rank_d2 = b1.map(|b| skeleton_beta1 - b);
    let rank_d3 = match (b2, rank_d2) {
        (Some(b2), Some(r2)) => Some(cx.n_faces() - r2 - b2),
        _ => None,
    };
    Betti { beta0: b0, beta1, beta2: b2, skeleton_beta1, rank_d1, rank_d2, rank_d3 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::betti::betti;
    use tlab_core::{build_complex, clause_stream, Kind, SolutionSet};

    #[test]
    fn collapse_preserves_betti_random_sets() {
        let mut s = 5u64;
        let mut next = || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 33) as u32
        };
        for n in [3u32, 4, 5, 6, 7, 8] {
            for _ in 0..15 {
                let dens = 30 + next() % 70;
                let pts: Vec<u32> = (0..(1u32 << n)).filter(|_| next() % 100 < dens).collect();
                for dim in [2u8, 3] {
                    let cx = build_complex(&SolutionSet::from_points(n, &pts), dim);
                    assert_eq!(betti_collapsed(&cx), betti(&cx), "n={n} dim={dim}");
                }
            }
        }
    }

    #[test]
    fn collapse_preserves_betti_sat_streams() {
        for seed in 0..6 {
            let st = clause_stream(10, 3, 50, if seed % 2 == 0 { Kind::Uniform } else { Kind::Planted }, seed);
            let mut set = SolutionSet::full(10);
            for (m, c) in st.clauses.iter().enumerate() {
                set.add_clause(c);
                if m % 5 == 0 {
                    let cx = build_complex(&set, 3);
                    let cc = CellComplex::from_cubical(&cx);
                    let red = collapse(&cc);
                    assert!(red.total_cells() <= cc.total_cells());
                    assert_eq!(betti_collapsed(&cx), betti(&cx));
                }
            }
        }
    }

    #[test]
    fn full_cube_collapses_to_a_point() {
        let cx = build_complex(&SolutionSet::full(6), 3);
        let red = collapse(&CellComplex::from_cubical(&cx));
        // the 3-skeleton of Q6 is not collapsible to a point (it has H3),
        // but H0..H2 must be those of a point
        let (b0, b1, b2) = betti_cells(&red);
        assert_eq!((b0, b1, b2), (1, Some(0), Some(0)));
    }
}
