//! Induced cubical complex K(S) ⊆ Q_n.
//!
//! A cell is a subcube `(base, free)`: `free` is the set of free directions
//! and `base & free == 0`. The cell lies in K(S) iff all `2^|free|` vertices
//! `base | t` (t ⊆ free) lie in S. Faces of an induced cell are induced
//! cells, so K(S) is closed under taking faces.
//!
//! Edges and squares are found with word-parallel bitset operations
//! (E_i = S ∩ (S − e_i) on bit-i-zero positions, F_ij = E_i ∩ (E_i − e_j) on
//! bit-j-zero positions), so the 2-skeleton scales to millions of vertices.
//! 3-cubes are only built under the dim-3 vertex cap and use a hash map.

use crate::bitset::{Ranked, SolutionSet};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Cell {
    pub base: u32,
    pub free: u32,
}

impl Cell {
    pub fn dim(&self) -> u32 {
        self.free.count_ones()
    }

    /// All vertices of the subcube.
    pub fn vertices(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(1 << self.dim());
        let mut sub = self.free;
        loop {
            out.push(self.base | sub);
            if sub == 0 {
                break;
            }
            sub = (sub - 1) & self.free;
        }
        out.sort_unstable();
        out
    }

    /// The 2·dim codimension-1 faces: for each free direction d, the
    /// lower face (bit d = 0) and the upper face (bit d = 1).
    pub fn facets(&self) -> Vec<Cell> {
        let mut out = Vec::with_capacity(2 * self.dim() as usize);
        let mut f = self.free;
        while f != 0 {
            let d = f & f.wrapping_neg();
            f &= f - 1;
            let free = self.free & !d;
            out.push(Cell { base: self.base, free });
            out.push(Cell { base: self.base | d, free });
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct CubicalComplex {
    pub n: u32,
    /// Vertices in ascending order.
    pub vertices: Vec<u32>,
    pub edges: Vec<Cell>,
    pub faces: Vec<Cell>,
    pub cubes: Vec<Cell>,
    /// ∂₁: vertex indices of each edge.
    pub d1: Vec<[u32; 2]>,
    /// ∂₂: edge indices of each square.
    pub d2: Vec<[u32; 4]>,
    /// ∂₃: face indices of each 3-cube.
    pub d3: Vec<[u32; 6]>,
    pub built_dim: u8,
}

impl CubicalComplex {
    pub fn n_vertices(&self) -> usize {
        self.vertices.len()
    }
    pub fn n_edges(&self) -> usize {
        self.edges.len()
    }
    pub fn n_faces(&self) -> usize {
        self.faces.len()
    }
    pub fn n_cubes(&self) -> usize {
        self.cubes.len()
    }
}

// ---- word-parallel helpers -------------------------------------------------

const ZERO_BIT: [u64; 6] = [
    0x5555_5555_5555_5555,
    0x3333_3333_3333_3333,
    0x0f0f_0f0f_0f0f_0f0f,
    0x00ff_00ff_00ff_00ff,
    0x0000_ffff_0000_ffff,
    0x0000_0000_ffff_ffff,
];

/// Words of { x : bit d of x is 0, x ∈ A, x + e_d ∈ B }.
fn pair_words(a: &[u64], b: &[u64], d: u32) -> Vec<u64> {
    let mut out = vec![0u64; a.len()];
    if d < 6 {
        let sh = 1u32 << d;
        for (w, o) in out.iter_mut().enumerate() {
            *o = a[w] & (b[w] >> sh) & ZERO_BIT[d as usize];
        }
    } else {
        let step = 1usize << (d - 6);
        for w in 0..a.len() {
            if w & step == 0 {
                out[w] = a[w] & b[w | step];
            }
        }
    }
    out
}

fn ranks_of(words: &[u64]) -> (Vec<u32>, u32) {
    let mut prefix = Vec::with_capacity(words.len());
    let mut acc = 0u32;
    for &w in words {
        prefix.push(acc);
        acc += w.count_ones();
    }
    (prefix, acc)
}

#[inline]
fn rank_in(words: &[u64], prefix: &[u32], x: u32) -> u32 {
    let wi = (x >> 6) as usize;
    prefix[wi] + (words[wi] & ((1u64 << (x & 63)) - 1)).count_ones()
}

fn members(words: &[u64]) -> impl Iterator<Item = u32> + '_ {
    words.iter().enumerate().flat_map(|(wi, &w)| {
        let mut bits = w;
        std::iter::from_fn(move || {
            if bits == 0 {
                return None;
            }
            let t = bits.trailing_zeros();
            bits &= bits - 1;
            Some(((wi as u32) << 6) | t)
        })
    })
}

/// Build K(S) up to dimension `max_dim` ∈ {1, 2, 3}.
pub fn build_complex(set: &SolutionSet, max_dim: u8) -> CubicalComplex {
    assert!((1..=3).contains(&max_dim), "max_dim must be 1, 2 or 3");
    let n = set.n;
    let ranked = Ranked::new(set);
    let mut cx = CubicalComplex { n, vertices: set.to_vec(), built_dim: 1, ..Default::default() };
    let s = set.words();

    // edges, grouped by direction
    let mut edge_words: Vec<Vec<u64>> = Vec::with_capacity(n as usize);
    let mut edge_prefix: Vec<Vec<u32>> = Vec::with_capacity(n as usize);
    let mut edge_offset: Vec<u32> = Vec::with_capacity(n as usize);
    for i in 0..n {
        let e = pair_words(s, s, i);
        let (prefix, count) = ranks_of(&e);
        edge_offset.push(cx.edges.len() as u32);
        let bit = 1u32 << i;
        for x in members(&e) {
            cx.edges.push(Cell { base: x, free: bit });
            cx.d1.push([ranked.rank(x).unwrap(), ranked.rank(x | bit).unwrap()]);
        }
        debug_assert_eq!(cx.edges.len() as u32 - edge_offset[i as usize], count);
        edge_words.push(e);
        edge_prefix.push(prefix);
    }
    if max_dim < 2 {
        return cx;
    }
    let eid = |dir: u32, x: u32| -> u32 {
        edge_offset[dir as usize] + rank_in(&edge_words[dir as usize], &edge_prefix[dir as usize], x)
    };

    // squares, grouped by direction pair (i < j)
    for i in 0..n {
        for j in (i + 1)..n {
            let f = pair_words(&edge_words[i as usize], &edge_words[i as usize], j);
            let (bi, bj) = (1u32 << i, 1u32 << j);
            for x in members(&f) {
                cx.faces.push(Cell { base: x, free: bi | bj });
                cx.d2.push([eid(i, x), eid(i, x | bj), eid(j, x), eid(j, x | bi)]);
            }
        }
    }
    cx.built_dim = 2;
    if max_dim < 3 {
        return cx;
    }

    let face_index: HashMap<Cell, u32> =
        cx.faces.iter().enumerate().map(|(k, &c)| (c, k as u32)).collect();
    for &face in cx.faces.iter() {
        let hi = 31 - face.free.leading_zeros();
        for l in (hi + 1)..n {
            let bl = 1u32 << l;
            if face.base & bl != 0 {
                continue;
            }
            let top = Cell { base: face.base | bl, free: face.free };
            if !face_index.contains_key(&top) {
                continue;
            }
            let cube = Cell { base: face.base, free: face.free | bl };
            let mut bd = [0u32; 6];
            for (slot, facet) in cube.facets().into_iter().enumerate() {
                bd[slot] = *face_index
                    .get(&facet)
                    .expect("facets of an induced cube are induced squares");
            }
            cx.cubes.push(cube);
            cx.d3.push(bd);
        }
    }
    cx.built_dim = 3;
    cx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brute_cells(n: u32, pts: &[u32], dim: u32) -> Vec<Cell> {
        let set: std::collections::HashSet<u32> = pts.iter().copied().collect();
        let mut out = vec![];
        for free in 0..(1u32 << n) {
            if free.count_ones() != dim {
                continue;
            }
            for base in 0..(1u32 << n) {
                if base & free != 0 {
                    continue;
                }
                let c = Cell { base, free };
                if c.vertices().iter().all(|v| set.contains(v)) {
                    out.push(c);
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn cells_match_brute_force() {
        let mut state = 12345u64;
        let mut next = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as u32
        };
        for n in [2u32, 3, 4, 6, 7, 8] {
            for _ in 0..8 {
                let density = next() % 100;
                let pts: Vec<u32> = (0..(1u32 << n)).filter(|_| next() % 100 < density).collect();
                let set = SolutionSet::from_points(n, &pts);
                let cx = build_complex(&set, 3);
                for (dim, cells) in [(1, &cx.edges), (2, &cx.faces), (3, &cx.cubes)] {
                    let mut got = cells.clone();
                    got.sort();
                    assert_eq!(got, brute_cells(n, &pts, dim), "n={n} dim={dim}");
                }
                // boundary indices point at the right cells
                for (k, e) in cx.edges.iter().enumerate() {
                    let [a, b] = cx.d1[k];
                    assert_eq!(vec![cx.vertices[a as usize], cx.vertices[b as usize]], e.vertices());
                }
                for (k, f) in cx.faces.iter().enumerate() {
                    let mut got: Vec<Cell> = cx.d2[k].iter().map(|&i| cx.edges[i as usize]).collect();
                    let mut want = f.facets();
                    got.sort();
                    want.sort();
                    assert_eq!(got, want);
                }
                for (k, c) in cx.cubes.iter().enumerate() {
                    let mut got: Vec<Cell> = cx.d3[k].iter().map(|&i| cx.faces[i as usize]).collect();
                    let mut want = c.facets();
                    got.sort();
                    want.sort();
                    assert_eq!(got, want);
                }
            }
        }
    }
}
