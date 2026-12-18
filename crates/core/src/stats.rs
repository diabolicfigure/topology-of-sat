//! Solution-space statistics beyond Betti numbers (plan §2.5).
//!
//! * clusters: connected components of the 1-skeleton (β₀ and their sizes);
//! * backbone: fraction of variables frozen over all of S, and over the
//!   largest cluster;
//! * Hamming geometry: mean pairwise distance (exact, O(n|S|)), Hamming
//!   diameter of S and mean cluster diameter (exact, via multi-source BFS on
//!   Q_n: max_{x,y∈C} d(x,y) = n − d(C, ¬C) where ¬C = {complement(y)});
//! * overlap histogram of solution pairs (exact for |S| ≤ 4096, otherwise a
//!   seeded sample of 2·10⁶ pairs) and its largest empty gap (an
//!   Overlap-Gap-Property indicator);
//! * girth of the 1-skeleton (same algorithm and cap as `satlab.cycles`).

use crate::bitset::SolutionSet;
use crate::complex::CubicalComplex;
use serde::{Deserialize, Serialize};

pub struct UnionFind {
    parent: Vec<u32>,
    rank: Vec<u8>,
    pub components: usize,
}

impl UnionFind {
    pub fn new(n: usize) -> Self {
        UnionFind { parent: (0..n as u32).collect(), rank: vec![0; n], components: n }
    }

    pub fn find(&mut self, mut x: u32) -> u32 {
        while self.parent[x as usize] != x {
            let p = self.parent[x as usize];
            self.parent[x as usize] = self.parent[p as usize];
            x = p;
        }
        x
    }

    /// Returns true if a and b were in different components.
    pub fn union(&mut self, a: u32, b: u32) -> bool {
        let (mut ra, mut rb) = (self.find(a), self.find(b));
        if ra == rb {
            return false;
        }
        if self.rank[ra as usize] < self.rank[rb as usize] {
            std::mem::swap(&mut ra, &mut rb);
        }
        self.parent[rb as usize] = ra;
        if self.rank[ra as usize] == self.rank[rb as usize] {
            self.rank[ra as usize] += 1;
        }
        self.components -= 1;
        true
    }
}

/// Component label (0..β₀, ordered by smallest vertex) for every vertex.
pub fn component_labels(cx: &CubicalComplex) -> (Vec<u32>, usize) {
    let mut uf = UnionFind::new(cx.n_vertices());
    for &[a, b] in &cx.d1 {
        uf.union(a, b);
    }
    let mut label_of_root = vec![u32::MAX; cx.n_vertices()];
    let mut labels = vec![0u32; cx.n_vertices()];
    let mut next = 0u32;
    for v in 0..cx.n_vertices() as u32 {
        let r = uf.find(v) as usize;
        if label_of_root[r] == u32::MAX {
            label_of_root[r] = next;
            next += 1;
        }
        labels[v as usize] = label_of_root[r];
    }
    (labels, next as usize)
}

pub const GIRTH_VERTEX_CAP: usize = 800;

/// Shortest cycle of the 1-skeleton; `None` if acyclic or above the cap.
/// Same algorithm as `satlab.cycles.skeleton_girth` (BFS from every vertex).
pub fn skeleton_girth(cx: &CubicalComplex, max_vertices: usize) -> Option<u32> {
    let nv = cx.n_vertices();
    if nv > max_vertices || cx.n_edges() == 0 {
        return None;
    }
    let mut adj = vec![Vec::new(); nv];
    for &[a, b] in &cx.d1 {
        adj[a as usize].push(b);
        adj[b as usize].push(a);
    }
    let mut best: Option<u32> = None;
    let mut dist = vec![u32::MAX; nv];
    let mut parent = vec![u32::MAX; nv];
    let mut queue = std::collections::VecDeque::new();
    for start in 0..nv as u32 {
        dist.iter_mut().for_each(|d| *d = u32::MAX);
        dist[start as usize] = 0;
        parent[start as usize] = u32::MAX;
        queue.clear();
        queue.push_back(start);
        while let Some(u) = queue.pop_front() {
            let du = dist[u as usize];
            if let Some(b) = best {
                if 2 * du >= b {
                    continue;
                }
            }
            for &v in &adj[u as usize] {
                if v == parent[u as usize] {
                    continue;
                }
                if dist[v as usize] == u32::MAX {
                    dist[v as usize] = du + 1;
                    parent[v as usize] = u;
                    queue.push_back(v);
                    continue;
                }
                let cycle = du + dist[v as usize] + 1;
                if best.map_or(true, |b| cycle < b) {
                    best = Some(cycle);
                    if cycle == 4 {
                        return Some(4);
                    }
                }
            }
        }
    }
    best
}

/// Multi-source BFS distance in Q_n from `sources` to the nearest member of `targets`.
fn hypercube_distance(n: u32, sources: &[u32], targets: &SolutionSet) -> u32 {
    let size = 1usize << n;
    let mut seen = vec![false; size];
    let mut frontier: Vec<u32> = Vec::new();
    for &s in sources {
        if targets.contains(s) {
            return 0;
        }
        if !seen[s as usize] {
            seen[s as usize] = true;
            frontier.push(s);
        }
    }
    let mut d = 0;
    while !frontier.is_empty() {
        d += 1;
        let mut next = Vec::new();
        for &x in &frontier {
            for i in 0..n {
                let y = x ^ (1 << i);
                if seen[y as usize] {
                    continue;
                }
                if targets.contains(y) {
                    return d;
                }
                seen[y as usize] = true;
                next.push(y);
            }
        }
        frontier = next;
    }
    u32::MAX
}

/// Hamming diameter max_{x,y∈C} d(x,y) = n − d(C, ¬C).
pub fn hamming_diameter(n: u32, points: &[u32]) -> Option<u32> {
    if points.is_empty() {
        return None;
    }
    let full = if n == 32 { u32::MAX } else { (1u32 << n) - 1 };
    let complements: Vec<u32> = points.iter().map(|&p| p ^ full).collect();
    let target = SolutionSet::from_points(n, &complements);
    Some(n - hypercube_distance(n, points, &target))
}

/// Mean Hamming distance over unordered pairs of distinct points, exact.
pub fn mean_pairwise_distance(n: u32, points: &[u32]) -> Option<f64> {
    let s = points.len() as f64;
    if points.len() < 2 {
        return None;
    }
    let mut total = 0f64;
    for i in 0..n {
        let ones = points.iter().filter(|&&p| (p >> i) & 1 == 1).count() as f64;
        total += ones * (s - ones);
    }
    Some(total / (s * (s - 1.0) / 2.0))
}

fn frozen_fraction(n: u32, points: &[u32]) -> Option<f64> {
    if points.is_empty() {
        return None;
    }
    let and = points.iter().fold(u32::MAX, |acc, &p| acc & p);
    let or = points.iter().fold(0u32, |acc, &p| acc | p);
    let mask = if n == 32 { u32::MAX } else { (1u32 << n) - 1 };
    let frozen = (and & mask) | (!or & mask);
    Some(frozen.count_ones() as f64 / n as f64)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SpaceStats {
    pub cluster_sizes: Vec<u32>,
    pub largest_cluster_frac: Option<f64>,
    pub frozen_frac: Option<f64>,
    pub frozen_frac_largest_cluster: Option<f64>,
    pub mean_hamming: Option<f64>,
    pub hamming_diameter: Option<u32>,
    pub mean_cluster_diameter: Option<f64>,
    /// counts[d] = number of unordered solution pairs at Hamming distance d (d = 0..=n).
    pub overlap_hist: Vec<u64>,
    pub overlap_exact: bool,
    /// Length of the longest run of empty distances strictly inside [d_min, d_max].
    pub overlap_gap: Option<u32>,
}

/// Maximum number of BFS sweeps over Q_n for per-cluster diameters.
const MAX_CLUSTER_BFS: usize = 64;
const EXACT_PAIRS_MAX_S: usize = 4096;
const SAMPLED_PAIRS: usize = 2_000_000;

pub fn space_stats(cx: &CubicalComplex, rng_seed: u64) -> SpaceStats {
    let n = cx.n;
    let pts = &cx.vertices;
    let mut out = SpaceStats::default();
    if pts.is_empty() {
        return out;
    }
    let (labels, b0) = component_labels(cx);
    let mut clusters: Vec<Vec<u32>> = vec![Vec::new(); b0];
    for (v, &l) in labels.iter().enumerate() {
        clusters[l as usize].push(pts[v]);
    }
    clusters.sort_by_key(|c| std::cmp::Reverse(c.len()));
    out.cluster_sizes = clusters.iter().map(|c| c.len() as u32).collect();
    out.largest_cluster_frac = Some(clusters[0].len() as f64 / pts.len() as f64);
    out.frozen_frac = frozen_fraction(n, pts);
    out.frozen_frac_largest_cluster = frozen_fraction(n, &clusters[0]);
    out.mean_hamming = mean_pairwise_distance(n, pts);
    out.hamming_diameter = hamming_diameter(n, pts);
    if b0 <= MAX_CLUSTER_BFS {
        let total: f64 = clusters.iter().map(|c| hamming_diameter(n, c).unwrap() as f64).sum();
        out.mean_cluster_diameter = Some(total / b0 as f64);
    }

    let mut hist = vec![0u64; n as usize + 1];
    if pts.len() <= EXACT_PAIRS_MAX_S {
        for i in 0..pts.len() {
            for j in (i + 1)..pts.len() {
                hist[(pts[i] ^ pts[j]).count_ones() as usize] += 1;
            }
        }
        out.overlap_exact = true;
    } else {
        let mut state = rng_seed ^ 0x9e37_79b9_7f4a_7c15;
        let mut next = || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        let len = pts.len() as u64;
        let mut drawn = 0;
        while drawn < SAMPLED_PAIRS {
            let (i, j) = ((next() % len) as usize, (next() % len) as usize);
            if i == j {
                continue;
            }
            hist[(pts[i] ^ pts[j]).count_ones() as usize] += 1;
            drawn += 1;
        }
        out.overlap_exact = false;
    }
    out.overlap_gap = largest_gap(&hist);
    out.overlap_hist = hist;
    out
}

/// Longest run of zero counts strictly between the first and last nonzero
/// distance ≥ 1 (None if fewer than two distinct solutions).
pub fn largest_gap(hist: &[u64]) -> Option<u32> {
    let nz: Vec<usize> = (1..hist.len()).filter(|&d| hist[d] > 0).collect();
    let (&lo, &hi) = (nz.first()?, nz.last()?);
    let mut best = 0u32;
    let mut run = 0u32;
    for &h in &hist[lo..=hi] {
        if h == 0 {
            run += 1;
            best = best.max(run);
        } else {
            run = 0;
        }
    }
    Some(best)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::complex::build_complex;

    #[test]
    fn diameter_matches_brute_force() {
        let pts = vec![0b0000_0011u32, 0b0000_0110, 0b1111_0000, 0b0101_0101, 0b1000_0001];
        let brute = pts
            .iter()
            .flat_map(|a| pts.iter().map(move |b| (a ^ b).count_ones()))
            .max()
            .unwrap();
        assert_eq!(hamming_diameter(8, &pts), Some(brute));
        let pairs: Vec<u32> = (0..pts.len())
            .flat_map(|i| ((i + 1)..pts.len()).map(move |j| (i, j)))
            .map(|(i, j)| (pts[i] ^ pts[j]).count_ones())
            .collect();
        let mean = pairs.iter().sum::<u32>() as f64 / pairs.len() as f64;
        assert!((mean_pairwise_distance(8, &pts).unwrap() - mean).abs() < 1e-12);
    }

    #[test]
    fn six_cycle_girth_and_clusters() {
        let pts = [0b000u32, 0b001, 0b011, 0b111, 0b110, 0b100];
        let cx = build_complex(&SolutionSet::from_points(3, &pts), 3);
        assert_eq!(skeleton_girth(&cx, GIRTH_VERTEX_CAP), Some(6));
        let st = space_stats(&cx, 1);
        assert_eq!(st.cluster_sizes, vec![6]);
        assert_eq!(st.frozen_frac, Some(0.0));
        assert_eq!(st.hamming_diameter, Some(3));
    }

    #[test]
    fn gap_detection() {
        assert_eq!(largest_gap(&[0, 3, 0, 0, 2, 1]), Some(2));
        assert_eq!(largest_gap(&[5, 0, 0]), None);
    }
}
