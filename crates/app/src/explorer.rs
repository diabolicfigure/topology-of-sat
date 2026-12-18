//! One clause stream, explored prefix by prefix: solution set, cubical complex,
//! barcode with cycle representatives, clusters and a 3-D layout.
//!
//! Everything shown in the Solution Space, Barcode and Clause Flow panels is
//! derived from the exact data computed here; no visual element is random.

use std::collections::HashMap;
use tlab_core::{build_complex, clause_stream, formula::clause_satisfied, formula::py_round, ClauseStream, Kind, SolutionSet};
use tlab_homology::persistence::stream_barcode_with_reps;
use tlab_homology::Barcode;

/// Largest |S(m_start)| the explorer draws (and computes persistence for).
pub const VERTEX_CAP: usize = 24_000;
/// Same convention as the engine: exact β₂ only up to this many vertices.
pub const MAX_VERTICES_DIM3: usize = 2_500;
pub const ALPHA_MAX: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Key {
    pub n: u32,
    pub kind: Kind,
    pub seed: i64,
}

pub struct Explorer {
    pub key: Key,
    pub stream: ClauseStream,
    pub m_start: usize,
    pub m_end: usize,
    /// vertex masks of S(m_start), ascending
    pub verts: Vec<u32>,
    /// index of the first clause (≥ m_start) violated by the vertex; the
    /// vertex is in S(m) iff last_v ≥ m
    pub last_v: Vec<usize>,
    /// edges of K(m_start) as vertex-index pairs
    pub edges: Vec<[u32; 2]>,
    pub last_e: Vec<usize>,
    pub barcode: Barcode,
    /// per bar: representative cycle as vertex-index pairs (dimension-1 bars)
    pub reps: Vec<Option<Vec<[u32; 2]>>>,
    /// |S(m)| for m = m_start..=m_end
    pub sizes: Vec<usize>,
    pub base_pos: Vec<[f32; 3]>,
    pub pos: Vec<[f32; 3]>,
    pub build_ms: f64,
    // per-integer-m caches
    cached_m: Option<usize>,
    pub comp_rank: Vec<u32>,
    pub n_components: usize,
    pub cycle_edges: Vec<u32>,
}

impl Explorer {
    pub fn build(key: Key) -> Result<Explorer, String> {
        let t0 = std::time::Instant::now();
        let n = key.n;
        let m_end = py_round(ALPHA_MAX * n as f64) as usize;
        let stream = clause_stream(n, 3, m_end, key.kind, key.seed);
        // m_start: α = 1, or later if S is too large to draw
        let mut set = SolutionSet::full(n);
        let mut m_start = n as usize;
        set.add_clauses(&stream.clauses[..m_start]);
        while set.len() > VERTEX_CAP && m_start < m_end {
            set.add_clause(&stream.clauses[m_start]);
            m_start += 1;
        }
        if set.len() > VERTEX_CAP {
            return Err(format!("|S| = {} exceeds the drawing cap {}", set.len(), VERTEX_CAP));
        }
        let max_dim = if set.len() <= MAX_VERTICES_DIM3 { 3 } else { 2 };
        let (barcode, reps_cells) = stream_barcode_with_reps(&stream, m_start, m_end, max_dim);
        let cx = build_complex(&set, 1);
        let verts = cx.vertices.clone();
        let index: HashMap<u32, u32> = verts.iter().enumerate().map(|(i, &x)| (x, i as u32)).collect();
        let last_v: Vec<usize> = verts
            .iter()
            .map(|&x| (m_start..m_end).find(|&j| !clause_satisfied(x, &stream.clauses[j])).unwrap_or(m_end))
            .collect();
        let edges: Vec<[u32; 2]> = cx.d1.clone();
        let last_e: Vec<usize> = edges.iter().map(|&[a, b]| last_v[a as usize].min(last_v[b as usize])).collect();
        let reps = reps_cells
            .into_iter()
            .map(|r| {
                r.map(|cells| {
                    cells
                        .iter()
                        .map(|c| [index[&c.base], index[&(c.base | c.free)]])
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut sizes = vec![0usize; m_end - m_start + 1];
        for &l in &last_v {
            // alive for m = m_start..=l
            for s in sizes.iter_mut().take(l.min(m_end) - m_start + 1) {
                *s += 1;
            }
        }
        let base_pos = embed(n, &verts);
        let pos = base_pos.clone();
        let nv = verts.len();
        Ok(Explorer {
            key,
            stream,
            m_start,
            m_end,
            verts,
            last_v,
            edges,
            last_e,
            barcode,
            reps,
            sizes,
            base_pos,
            pos,
            build_ms: t0.elapsed().as_secs_f64() * 1e3,
            cached_m: None,
            comp_rank: vec![0; nv],
            n_components: 0,
            cycle_edges: Vec::new(),
        })
    }

    pub fn size_at(&self, m: usize) -> usize {
        self.sizes[m.clamp(self.m_start, self.m_end) - self.m_start]
    }

    /// Bars of dimension 1 alive at m (their representatives form a basis of H₁(K(m))).
    pub fn bars_alive(&self, dim: u8, m: usize) -> impl Iterator<Item = usize> + '_ {
        self.barcode
            .bars
            .iter()
            .enumerate()
            .filter(move |(_, b)| b.dim == dim && b.birth_m <= m && b.death_m.map_or(true, |d| m < d))
            .map(|(i, _)| i)
    }

    /// Recompute clusters and live cycles for integer prefix m (cached).
    pub fn update_structure(&mut self, m: usize) {
        if self.cached_m == Some(m) {
            return;
        }
        self.cached_m = Some(m);
        let nv = self.verts.len();
        let mut parent: Vec<u32> = (0..nv as u32).collect();
        fn find(p: &mut [u32], mut x: u32) -> u32 {
            while p[x as usize] != x {
                p[x as usize] = p[p[x as usize] as usize];
                x = p[x as usize];
            }
            x
        }
        for (e, &[a, b]) in self.edges.iter().enumerate() {
            if self.last_e[e] >= m {
                let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                if ra != rb {
                    parent[ra.max(rb) as usize] = ra.min(rb);
                }
            }
        }
        let mut size: HashMap<u32, usize> = HashMap::new();
        let roots: Vec<u32> = (0..nv as u32).map(|v| find(&mut parent, v)).collect();
        for v in 0..nv {
            if self.last_v[v] >= m {
                *size.entry(roots[v]).or_default() += 1;
            }
        }
        let mut order: Vec<(u32, usize)> = size.into_iter().collect();
        order.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        self.n_components = order.len();
        let rank: HashMap<u32, u32> = order.iter().enumerate().map(|(i, &(r, _))| (r, i as u32)).collect();
        for v in 0..nv {
            self.comp_rank[v] = rank.get(&roots[v]).copied().unwrap_or(u32::MAX);
        }
        self.cycle_edges.clear();
        let alive: Vec<usize> = self.bars_alive(1, m).collect();
        for i in alive {
            if let Some(r) = &self.reps[i] {
                for &[a, b] in r {
                    self.cycle_edges.push(a);
                    self.cycle_edges.push(b);
                }
            }
        }
    }

    /// Life of a vertex at continuous prefix `mc`: 1 while it is in S, fading
    /// to 0 during the step that removes it.
    pub fn life(&self, last: usize, mc: f64) -> f32 {
        if last >= self.m_end {
            return 1.0;
        }
        ((last as f64 + 1.0 - mc).clamp(0.0, 1.0)) as f32
    }

    /// Deterministic layout relaxation on the edges alive at m: edges act as
    /// springs, each vertex is tied to its linear projection.
    pub fn relax(&mut self, m: usize, iterations: usize) {
        let target = 0.9 / (self.key.n as f32).sqrt();
        for _ in 0..iterations {
            let mut delta = vec![[0f32; 3]; self.pos.len()];
            let mut deg = vec![0u32; self.pos.len()];
            for (e, &[a, b]) in self.edges.iter().enumerate() {
                if self.last_e[e] < m {
                    continue;
                }
                let (pa, pb) = (self.pos[a as usize], self.pos[b as usize]);
                let d = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
                let f = (len - target) / len * 0.5;
                for k in 0..3 {
                    delta[a as usize][k] += d[k] * f;
                    delta[b as usize][k] -= d[k] * f;
                }
                deg[a as usize] += 1;
                deg[b as usize] += 1;
            }
            for v in 0..self.pos.len() {
                let w = if deg[v] > 0 { 0.25 / deg[v] as f32 } else { 0.0 };
                for k in 0..3 {
                    self.pos[v][k] += delta[v][k] * w + (self.base_pos[v][k] - self.pos[v][k]) * 0.03;
                }
            }
        }
    }

    /// The prefix length at which the clause `j` (0-based) is added is j+1;
    /// returns how many vertices of S(m_start) it removes.
    pub fn killed_by(&self, j: usize) -> usize {
        if j < self.m_start || j >= self.m_end {
            return 0;
        }
        self.sizes[j - self.m_start] - self.sizes[j + 1 - self.m_start]
    }
}

/// Linear projection Q_n → R³ along n directions on a Fibonacci sphere
/// (golden-angle spacing), centred at the cube's centre.
pub fn embed(n: u32, verts: &[u32]) -> Vec<[f32; 3]> {
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    let dirs: Vec<[f32; 3]> = (0..n)
        .map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let r = (1.0 - y * y).sqrt();
            let t = golden * i as f32;
            [r * t.cos(), y, r * t.sin()]
        })
        .collect();
    let s = 1.0 / (n as f32).sqrt();
    verts
        .iter()
        .map(|&x| {
            let mut p = [0f32; 3];
            for (i, d) in dirs.iter().enumerate() {
                let sign = if x >> i & 1 == 1 { 1.0 } else { -1.0 };
                for k in 0..3 {
                    p[k] += sign * d[k] * s;
                }
            }
            p
        })
        .collect()
}

pub fn clause_text(c: &[i32]) -> String {
    let lits: Vec<String> = c
        .iter()
        .map(|&l| if l > 0 { format!("x{}", l) } else { format!("¬x{}", -l) })
        .collect();
    format!("({})", lits.join(" ∨ "))
}
