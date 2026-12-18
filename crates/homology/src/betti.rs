//! Cubical Betti numbers over GF(2).
//!
//! β_k = dim ker ∂_k − rank ∂_{k+1} = (#k-cells − rank ∂_k) − rank ∂_{k+1}.
//! rank ∂₁ = v − β₀ (β₀ by union–find). H₁ needs only ∂₁, ∂₂ (2-skeleton);
//! H₂ needs ∂₂, ∂₃ (3-skeleton). The induced complex may contain 4-cubes,
//! but they never enter H₀, H₁, H₂.
//!
//! Clearing (twist). ∂₃ is reduced first. If the reduced column R₃[c] has
//! low f, then R₃[c] = e_f + Σ_{g<f} a_g e_g is a 2-chain in im ∂₃ ⊆ ker ∂₂,
//! so ∂₂ e_f = Σ_{g<f} a_g ∂₂ e_g: column f of ∂₂ lies in the span of the
//! earlier columns and reduces to zero. Skipping it leaves rank ∂₂ unchanged.

use crate::sparse::{reduce, ReduceOptions, NONE};
use serde::{Deserialize, Serialize};
use tlab_core::stats::UnionFind;
use tlab_core::CubicalComplex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Betti {
    pub beta0: usize,
    /// Cubical β₁ if the 2-skeleton was built, else the 1-skeleton β₁.
    pub beta1: usize,
    pub beta2: Option<usize>,
    pub skeleton_beta1: usize,
    pub rank_d1: usize,
    pub rank_d2: Option<usize>,
    pub rank_d3: Option<usize>,
}

impl Betti {
    pub fn cubical_beta1(&self, built_dim: u8) -> Option<usize> {
        (built_dim >= 2).then_some(self.beta1)
    }
}

pub fn sorted_cols<const K: usize>(bd: &[[u32; K]]) -> Vec<Vec<u32>> {
    bd.iter()
        .map(|c| {
            let mut v = c.to_vec();
            v.sort_unstable();
            v
        })
        .collect()
}

pub fn beta0(cx: &CubicalComplex) -> usize {
    let mut uf = UnionFind::new(cx.n_vertices());
    for &[a, b] in &cx.d1 {
        uf.union(a, b);
    }
    uf.components
}

pub fn betti(cx: &CubicalComplex) -> Betti {
    let v = cx.n_vertices();
    let e = cx.n_edges();
    let f = cx.n_faces();
    if v == 0 {
        let d3 = (cx.built_dim >= 3).then_some(0);
        return Betti { beta0: 0, beta1: 0, beta2: d3, skeleton_beta1: 0, rank_d1: 0, rank_d2: Some(0), rank_d3: d3 };
    }
    let b0 = beta0(cx);
    let rank_d1 = v - b0;
    let skeleton_beta1 = e - rank_d1;
    if cx.built_dim < 2 {
        return Betti { beta0: b0, beta1: skeleton_beta1, beta2: None, skeleton_beta1, rank_d1, rank_d2: None, rank_d3: None };
    }
    let mut cleared = vec![false; f];
    let mut rank_d3 = None;
    if cx.built_dim >= 3 {
        let red3 = reduce(&sorted_cols(&cx.d3), f, None, ReduceOptions::default());
        for &l in &red3.low {
            if l != NONE {
                cleared[l as usize] = true;
            }
        }
        rank_d3 = Some(red3.rank);
    }
    let red2 = reduce(&sorted_cols(&cx.d2), e, Some(&cleared), ReduceOptions::default());
    let rank_d2 = red2.rank;
    let beta1 = skeleton_beta1 - rank_d2;
    let beta2 = rank_d3.map(|r3| f - rank_d2 - r3);
    Betti { beta0: b0, beta1, beta2, skeleton_beta1, rank_d1, rank_d2: Some(rank_d2), rank_d3 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tlab_core::{build_complex, SolutionSet};

    fn betti_of(n: u32, pts: &[u32]) -> Betti {
        betti(&build_complex(&SolutionSet::from_points(n, pts), 3))
    }

    #[test]
    fn classic_examples() {
        // two isolated solutions (2-SAT counterexample)
        let b = betti_of(2, &[0b01, 0b10]);
        assert_eq!((b.beta0, b.beta1, b.beta2), (2, 0, Some(0)));
        // full 3-cube is contractible
        let b = betti_of(3, &(0..8).collect::<Vec<_>>());
        assert_eq!((b.beta0, b.beta1, b.beta2), (1, 0, Some(0)));
        // induced 6-cycle
        let b = betti_of(3, &[0b000, 0b001, 0b011, 0b111, 0b110, 0b100]);
        assert_eq!((b.beta0, b.beta1, b.beta2), (1, 1, Some(0)));
        // Q4 minus two antipodal vertices: the 2- and 3-skeleton paths agree on β0, β1.
        let pts: Vec<u32> = (0..16u32).filter(|&x| x != 0b0000 && x != 0b1111).collect();
        let b = betti_of(4, &pts);
        let b2 = betti(&build_complex(&SolutionSet::from_points(4, &pts), 2));
        assert_eq!((b.beta0, b.beta1), (b2.beta0, b2.beta1));
        // Euler characteristic: v - e + f - c = β0 - β1 + β2 - β3 and β3 = c - rank ∂3
        let cx = build_complex(&SolutionSet::from_points(4, &pts), 3);
        let chi = cx.n_vertices() as i64 - cx.n_edges() as i64 + cx.n_faces() as i64 - cx.n_cubes() as i64;
        let beta3 = cx.n_cubes() as i64 - b.rank_d3.unwrap() as i64;
        assert_eq!(chi, b.beta0 as i64 - b.beta1 as i64 + b.beta2.unwrap() as i64 - beta3);
    }

    #[test]
    fn clearing_does_not_change_rank_d2() {
        let mut s = 99u64;
        let mut next = || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 33) as u32
        };
        for n in [4u32, 5, 6, 7] {
            for _ in 0..10 {
                let dens = 40 + next() % 60;
                let pts: Vec<u32> = (0..(1u32 << n)).filter(|_| next() % 100 < dens).collect();
                let cx = build_complex(&SolutionSet::from_points(n, &pts), 3);
                let with = betti(&cx);
                let plain = crate::sparse::rank(&sorted_cols(&cx.d2), cx.n_edges());
                assert_eq!(with.rank_d2, Some(plain));
                let b2 = betti(&build_complex(&SolutionSet::from_points(n, &pts), 2));
                assert_eq!(b2.beta1, with.beta1);
            }
        }
    }
}
