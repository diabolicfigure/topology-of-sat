//! Betti-number certificates for the Lean checker (plan §4, level B).
//!
//! A certificate lets a small, independent program confirm β₀, β₁, β₂ of
//! K(φ) **without trusting this engine**. The checker recomputes S(φ) by
//! brute force from the clauses and rebuilds every cell in a canonical
//! order; the certificate only supplies the hard-to-find witnesses:
//!
//! * `rank ∂_k = r`: for every column j a list V_j of column indices,
//!   strictly increasing and ending in j (V is unitriangular, so invertible),
//!   such that the columns R_j = Σ_{i∈V_j} D_i that are nonzero have pairwise
//!   distinct "low" (largest row index). Then rank D = rank R = number of
//!   nonzero R_j.
//! * β₀: a spanning forest (parent, depth) of the 1-skeleton; every edge must
//!   join vertices with the same root, every parent must be adjacent and one
//!   level higher. Then components = roots.
//! * β₁ ≥ b: cycles z_1..z_b (∂₁ z_i = 0) and cocycles w_1..w_b (δw_j = 0,
//!   i.e. every square meets w_j in an even number of edges) with
//!   ⟨w_j, z_i⟩ = δ_ij. A cocycle vanishes on boundaries, so no nonzero
//!   combination of the z_i is a boundary: they are independent in H₁.
//!
//! The Betti numbers are then β_k = (#k-cells − rank ∂_k) − rank ∂_{k+1}.
//!
//! Canonical order (shared with `lean/TopologyLab/Checker.lean`):
//! cells are (base, free) with base & free = 0; vertices ascending; for
//! dimension k ≥ 1 the cells are ordered by base ascending, then by the
//! free mask ascending as an integer.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tlab_core::{Clause, SolutionSet};
use tlab_homology::sparse::{reduce, xor_sorted, ReduceOptions, NONE};

pub const CERT_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Claim {
    pub n_solutions: usize,
    pub beta0: usize,
    pub beta1: usize,
    pub beta2: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RankCert {
    pub rank: usize,
    /// v[j]: strictly increasing column indices, last element j.
    pub v: Vec<Vec<u32>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Beta0Cert {
    /// parent[i] = i for a root
    pub parent: Vec<u32>,
    pub depth: Vec<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct H1Basis {
    pub cycles: Vec<Vec<u32>>,
    pub cocycles: Vec<Vec<u32>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Certificate {
    pub version: u32,
    pub id: String,
    pub n: u32,
    pub clauses: Vec<Clause>,
    pub claim: Claim,
    pub beta0: Beta0Cert,
    pub rank_d1: RankCert,
    pub rank_d2: RankCert,
    pub rank_d3: RankCert,
    pub h1: H1Basis,
}

/// Cells of K(S) in canonical order with sorted boundary columns.
pub struct CanonicalComplex {
    pub vertices: Vec<u32>,
    /// cells[k] for k = 1, 2, 3 as (base, free)
    pub cells: [Vec<(u32, u32)>; 4],
    /// bd[k][j] sorted row indices into cells of dim k-1 (bd[0] unused)
    pub bd: [Vec<Vec<u32>>; 4],
}

fn masks_of_popcount(n: u32, k: u32) -> Vec<u32> {
    (0..(1u32 << n)).filter(|m| m.count_ones() == k).collect()
}

pub fn canonical_complex(n: u32, set: &SolutionSet) -> CanonicalComplex {
    let vertices = set.to_vec();
    let mut cells: [Vec<(u32, u32)>; 4] = Default::default();
    let mut index: [HashMap<(u32, u32), u32>; 4] = Default::default();
    for (i, &v) in vertices.iter().enumerate() {
        index[0].insert((v, 0), i as u32);
        cells[0].push((v, 0));
    }
    for k in 1..=3u32 {
        let masks = masks_of_popcount(n, k);
        for &x in &vertices {
            for &f in &masks {
                if x & f != 0 {
                    continue;
                }
                let mut sub = f;
                let mut ok = true;
                loop {
                    if !set.contains(x | sub) {
                        ok = false;
                        break;
                    }
                    if sub == 0 {
                        break;
                    }
                    sub = (sub - 1) & f;
                }
                if ok {
                    index[k as usize].insert((x, f), cells[k as usize].len() as u32);
                    cells[k as usize].push((x, f));
                }
            }
        }
    }
    let mut bd: [Vec<Vec<u32>>; 4] = Default::default();
    for k in 1..=3usize {
        bd[k] = cells[k]
            .iter()
            .map(|&(x, f)| {
                let mut col = Vec::new();
                let mut rest = f;
                while rest != 0 {
                    let d = rest & rest.wrapping_neg();
                    rest &= rest - 1;
                    for base in [x, x | d] {
                        let key = (base, f & !d);
                        col.push(*index[k - 1].get(&key).expect("faces of induced cells are induced"));
                    }
                }
                col.sort_unstable();
                col
            })
            .collect();
    }
    CanonicalComplex { vertices, cells, bd }
}

fn rank_cert(cols: &[Vec<u32>], n_rows: usize) -> RankCert {
    let red = reduce(cols, n_rows, None, ReduceOptions { keep_reduced: false, keep_v: true });
    RankCert { rank: red.rank, v: red.v.unwrap() }
}

fn beta0_cert(cx: &CanonicalComplex) -> Beta0Cert {
    let nv = cx.vertices.len();
    let mut adj = vec![Vec::new(); nv];
    for col in &cx.bd[1] {
        adj[col[0] as usize].push(col[1]);
        adj[col[1] as usize].push(col[0]);
    }
    let mut parent = vec![NONE; nv];
    let mut depth = vec![0u32; nv];
    for root in 0..nv {
        if parent[root] != NONE {
            continue;
        }
        parent[root] = root as u32;
        let mut queue = std::collections::VecDeque::from([root as u32]);
        while let Some(u) = queue.pop_front() {
            for &w in &adj[u as usize] {
                if parent[w as usize] == NONE {
                    parent[w as usize] = u;
                    depth[w as usize] = depth[u as usize] + 1;
                    queue.push_back(w);
                }
            }
        }
    }
    Beta0Cert { parent, depth }
}

/// Dense GF(2) row vectors as u64 words.
#[derive(Clone)]
struct BitRow(Vec<u64>);

impl BitRow {
    fn zeros(len: usize) -> Self {
        BitRow(vec![0; len.div_ceil(64)])
    }
    fn get(&self, i: usize) -> bool {
        (self.0[i / 64] >> (i % 64)) & 1 == 1
    }
    fn flip(&mut self, i: usize) {
        self.0[i / 64] ^= 1 << (i % 64);
    }
    fn xor(&mut self, o: &BitRow) {
        for (a, b) in self.0.iter_mut().zip(&o.0) {
            *a ^= b;
        }
    }
}

/// H₁ generators: cycles independent modulo boundaries plus dual cocycles.
fn h1_basis(cx: &CanonicalComplex, beta1: usize) -> Option<H1Basis> {
    if beta1 == 0 {
        return Some(H1Basis { cycles: vec![], cocycles: vec![] });
    }
    let e = cx.cells[1].len();
    if e > 30_000 {
        return None;
    }
    // boundaries: reduced ∂₂ columns (distinct lows), cycles: V-columns of ∂₁ zero columns
    let red2 = reduce(&cx.bd[2], e, None, ReduceOptions { keep_reduced: true, keep_v: false });
    let red1 = reduce(&cx.bd[1], cx.vertices.len(), None, ReduceOptions { keep_reduced: true, keep_v: true });
    let mut pivots: HashMap<u32, Vec<u32>> = HashMap::new();
    for col in red2.reduced.unwrap() {
        if let Some(&l) = col.last() {
            pivots.insert(l, col);
        }
    }
    let r1 = red1.reduced.unwrap();
    let v1 = red1.v.unwrap();
    let mut cycles = Vec::new();
    for j in 0..e {
        if !r1[j].is_empty() {
            continue;
        }
        let mut z = v1[j].clone(); // a cycle
        while let Some(&l) = z.last() {
            match pivots.get(&l) {
                Some(p) => z = xor_sorted(&z, p),
                None => break,
            }
        }
        if let Some(&l) = z.last() {
            pivots.insert(l, z.clone());
            cycles.push(z);
            if cycles.len() == beta1 {
                break;
            }
        }
    }
    assert_eq!(cycles.len(), beta1, "cycle classes found = β₁");
    // cocycles: solve [∂₂ᵀ ; Zᵀ] w = (0, e_i) for i = 1..b by Gauss–Jordan.
    let n_faces = cx.cells[2].len();
    let rows_n = n_faces + beta1;
    let mut rows: Vec<BitRow> = Vec::with_capacity(rows_n);
    let mut rhs: Vec<BitRow> = Vec::with_capacity(rows_n);
    for col in &cx.bd[2] {
        let mut r = BitRow::zeros(e);
        for &x in col {
            r.flip(x as usize);
        }
        rows.push(r);
        rhs.push(BitRow::zeros(beta1));
    }
    for (i, z) in cycles.iter().enumerate() {
        let mut r = BitRow::zeros(e);
        for &x in z {
            r.flip(x as usize);
        }
        rows.push(r);
        let mut b = BitRow::zeros(beta1);
        b.flip(i);
        rhs.push(b);
    }
    let mut pivot_of_col = vec![usize::MAX; e];
    let mut rank = 0;
    for col in 0..e {
        let Some(p) = (rank..rows_n).find(|&r| rows[r].get(col)) else { continue };
        rows.swap(rank, p);
        rhs.swap(rank, p);
        let (pr, pb) = (rows[rank].clone(), rhs[rank].clone());
        for r in 0..rows_n {
            if r != rank && rows[r].get(col) {
                rows[r].xor(&pr);
                rhs[r].xor(&pb);
            }
        }
        pivot_of_col[col] = rank;
        rank += 1;
    }
    // consistency: zero rows must have zero rhs
    for r in rank..rows_n {
        assert!(rhs[r].0.iter().all(|&w| w == 0), "pairing system is solvable by duality");
    }
    let mut cocycles = vec![Vec::new(); beta1];
    for col in 0..e {
        let p = pivot_of_col[col];
        if p == usize::MAX {
            continue; // free variable = 0
        }
        for (i, w) in cocycles.iter_mut().enumerate() {
            if rhs[p].get(i) {
                w.push(col as u32);
            }
        }
    }
    Some(H1Basis { cycles, cocycles })
}

/// Build a certificate for the formula `clauses` on n variables.
pub fn make_certificate(id: &str, n: u32, clauses: &[Clause]) -> Option<Certificate> {
    let mut set = SolutionSet::full(n);
    set.add_clauses(clauses);
    let cx = canonical_complex(n, &set);
    let v = cx.vertices.len();
    let (e, f) = (cx.cells[1].len(), cx.cells[2].len());
    let rank_d1 = rank_cert(&cx.bd[1], v);
    let rank_d2 = rank_cert(&cx.bd[2], e);
    let rank_d3 = rank_cert(&cx.bd[3], f);
    let beta0 = v - rank_d1.rank;
    let beta1 = e - rank_d1.rank - rank_d2.rank;
    let beta2 = f - rank_d2.rank - rank_d3.rank;
    let h1 = h1_basis(&cx, beta1)?;
    Some(Certificate {
        version: CERT_VERSION,
        id: id.to_string(),
        n,
        clauses: clauses.to_vec(),
        claim: Claim { n_solutions: v, beta0, beta1, beta2 },
        beta0: beta0_cert(&cx),
        rank_d1,
        rank_d2,
        rank_d3,
        h1,
    })
}

/// Independent Rust checker with the same rules as the Lean checker.
pub fn check_certificate(cert: &Certificate) -> Result<Claim, String> {
    let n = cert.n;
    if n > 20 {
        return Err("n too large for brute force".into());
    }
    let sols: Vec<u32> = (0..(1u32 << n)).filter(|&x| tlab_core::formula::satisfies(x, &cert.clauses)).collect();
    let set = SolutionSet::from_points(n, &sols);
    let cx = canonical_complex(n, &set);
    let v = cx.vertices.len();
    let counts = [v, cx.cells[1].len(), cx.cells[2].len(), cx.cells[3].len()];

    let check_rank = |k: usize, rc: &RankCert| -> Result<usize, String> {
        let cols = &cx.bd[k];
        if rc.v.len() != cols.len() {
            return Err(format!("rank ∂{k}: {} V columns for {} matrix columns", rc.v.len(), cols.len()));
        }
        let mut seen_low = std::collections::HashSet::new();
        let mut nonzero = 0;
        for (j, vj) in rc.v.iter().enumerate() {
            if vj.last() != Some(&(j as u32)) || vj.windows(2).any(|w| w[0] >= w[1]) {
                return Err(format!("rank ∂{k}: V column {j} is not unitriangular"));
            }
            let mut acc: Vec<u32> = Vec::new();
            for &i in vj {
                acc = xor_sorted(&acc, &cols[i as usize]);
            }
            if let Some(&l) = acc.last() {
                if !seen_low.insert(l) {
                    return Err(format!("rank ∂{k}: repeated low {l}"));
                }
                nonzero += 1;
            }
        }
        if nonzero != rc.rank {
            return Err(format!("rank ∂{k}: claimed {} found {nonzero}", rc.rank));
        }
        Ok(nonzero)
    };
    let r1 = check_rank(1, &cert.rank_d1)?;
    let r2 = check_rank(2, &cert.rank_d2)?;
    let r3 = check_rank(3, &cert.rank_d3)?;

    // β₀ forest
    let b = &cert.beta0;
    if b.parent.len() != v || b.depth.len() != v {
        return Err("beta0: wrong length".into());
    }
    let mut roots = 0;
    for i in 0..v {
        let p = b.parent[i] as usize;
        if p >= v {
            return Err("beta0: parent out of range".into());
        }
        if p == i {
            if b.depth[i] != 0 {
                return Err("beta0: root with nonzero depth".into());
            }
            roots += 1;
        } else if (cx.vertices[i] ^ cx.vertices[p]).count_ones() != 1 || b.depth[i] != b.depth[p] + 1 {
            return Err(format!("beta0: bad parent for vertex {i}"));
        }
    }
    let root_of = |mut i: usize| {
        while b.parent[i] as usize != i {
            i = b.parent[i] as usize;
        }
        i
    };
    for col in &cx.bd[1] {
        if root_of(col[0] as usize) != root_of(col[1] as usize) {
            return Err("beta0: an edge joins two trees".into());
        }
    }

    let beta0 = v - r1;
    if roots != beta0 {
        return Err(format!("beta0: forest has {roots} roots, rank gives {beta0}"));
    }
    let beta1 = counts[1] - r1 - r2;
    let beta2 = counts[2] - r2 - r3;

    // H₁ generators
    let h = &cert.h1;
    if h.cycles.len() != beta1 || h.cocycles.len() != beta1 {
        return Err("h1: number of generators differs from beta1".into());
    }
    let e = counts[1];
    for z in &h.cycles {
        let mut acc: Vec<u32> = Vec::new();
        for &x in z {
            if x as usize >= e {
                return Err("h1: edge index out of range".into());
            }
            acc = xor_sorted(&acc, &cx.bd[1][x as usize]);
        }
        if !acc.is_empty() {
            return Err("h1: a cycle has nonzero boundary".into());
        }
    }
    for w in &h.cocycles {
        let ws: std::collections::HashSet<u32> = w.iter().copied().collect();
        if ws.len() != w.len() || w.iter().any(|&x| x as usize >= e) {
            return Err("h1: bad cocycle".into());
        }
        for col in &cx.bd[2] {
            if col.iter().filter(|x| ws.contains(x)).count() % 2 != 0 {
                return Err("h1: cocycle is not closed".into());
            }
        }
    }
    for (j, w) in h.cocycles.iter().enumerate() {
        let ws: std::collections::HashSet<u32> = w.iter().copied().collect();
        for (i, z) in h.cycles.iter().enumerate() {
            let pairing = z.iter().filter(|x| ws.contains(x)).count() % 2;
            if pairing != usize::from(i == j) {
                return Err("h1: pairing matrix is not the identity".into());
            }
        }
    }

    let claim = Claim { n_solutions: v, beta0, beta1, beta2 };
    if claim != cert.claim {
        return Err(format!("claim mismatch: certificate {:?}, checked {:?}", cert.claim, claim));
    }
    Ok(claim)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tlab_core::{build_complex, clause_stream, Kind};

    #[test]
    fn certificates_check_and_match_engine() {
        let mut nonzero_beta1 = 0;
        for (seed, kind) in [(1001i64, Kind::Uniform), (1018, Kind::Planted), (3, Kind::Uniform), (4, Kind::Planted)] {
            let st = clause_stream(9, 3, 45, kind, seed);
            for m in (9..=45).step_by(3) {
                let cert = make_certificate("t", 9, &st.clauses[..m]).unwrap();
                let claim = check_certificate(&cert).expect("valid certificate");
                let mut set = SolutionSet::full(9);
                set.add_clauses(&st.clauses[..m]);
                let b = tlab_homology::betti(&build_complex(&set, 3));
                assert_eq!((claim.beta0, claim.beta1, Some(claim.beta2)), (b.beta0, b.beta1, b.beta2));
                nonzero_beta1 += usize::from(claim.beta1 > 0);
            }
        }
        assert!(nonzero_beta1 > 0, "the sample exercises β₁ > 0 certificates");
        // empty formula: the full cube, β = (1, 0, 0)
        let claim = check_certificate(&make_certificate("cube", 3, &[]).unwrap()).unwrap();
        assert_eq!((claim.beta0, claim.beta1, claim.beta2), (1, 0, 0));
    }

    #[test]
    fn hexagon_has_explicit_generator() {
        // S = Q3 minus {010, 101}: the induced complex is a 6-cycle.
        // Clauses excluding exactly 010 and 101 (bit0=x1).
        let clauses: Vec<Clause> = vec![vec![1, -2, 3], vec![-1, 2, -3]];
        let cert = make_certificate("hex", 3, &clauses).unwrap();
        let claim = check_certificate(&cert).unwrap();
        assert_eq!((claim.n_solutions, claim.beta0, claim.beta1, claim.beta2), (6, 1, 1, 0));
        assert_eq!(cert.h1.cycles[0].len(), 6);
    }

    #[test]
    fn tampered_certificates_are_rejected() {
        let clauses: Vec<Clause> = vec![vec![1, -2, 3], vec![-1, 2, -3]];
        let good = make_certificate("hex", 3, &clauses).unwrap();
        let mut bad = good.clone();
        bad.claim.beta1 = 0;
        assert!(check_certificate(&bad).is_err());
        let mut bad = good.clone();
        bad.rank_d2.rank += 1;
        assert!(check_certificate(&bad).is_err());
        let mut bad = good.clone();
        bad.h1.cocycles[0].pop();
        assert!(check_certificate(&bad).is_err());
        let mut bad = good.clone();
        bad.beta0.parent[1] = 1;
        bad.beta0.depth[1] = 0;
        assert!(check_certificate(&bad).is_err());
        let mut bad = good;
        bad.clauses.push(vec![1, 2, 3]);
        assert!(check_certificate(&bad).is_err());
    }
}
