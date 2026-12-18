//! Analysis of one formula prefix: the Rust counterpart of `satlab.pipeline`.

use serde::{Deserialize, Serialize};
use std::time::Instant;
use tlab_core::solvers::{survey_propagation, walksat};
use tlab_core::stats::{skeleton_girth, space_stats, SpaceStats, GIRTH_VERTEX_CAP};
use tlab_core::{build_complex, Clause, SolutionSet};
use tlab_homology::{betti, betti_collapsed};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct AnalyzeOpts {
    /// Build the 3-skeleton iff 0 < |S| <= this.
    pub max_vertices_dim3: usize,
    /// Skeleton above the cap: 2 keeps cubical β₁ exact, 1 is the legacy mode.
    pub above_cap_dim: u8,
    pub girth: bool,
    /// Cluster / backbone / Hamming / overlap statistics and solver probes.
    pub extras: bool,
    /// Collapse before reducing when the complex has more cells than this.
    pub collapse_threshold: usize,
}

impl Default for AnalyzeOpts {
    fn default() -> Self {
        AnalyzeOpts { max_vertices_dim3: 2500, above_cap_dim: 2, girth: true, extras: false, collapse_threshold: 200_000 }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Extras {
    pub space: SpaceStats,
    pub walksat_solved: Option<u32>,
    pub walksat_tries: Option<u32>,
    pub walksat_median_flips: Option<u64>,
    pub walksat_mean_flips: Option<f64>,
    pub sp_converged: Option<bool>,
    pub sp_nontrivial: Option<bool>,
    pub sp_iterations: Option<u32>,
    pub sp_decimated: Option<u32>,
    pub sp_solved: Option<bool>,
}

/// One log row. Field names and semantics match `satlab.lifecycle.FIELDNAMES`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Row {
    pub family_id: usize,
    pub n: u32,
    pub k: u32,
    pub family: String,
    pub seed: i64,
    pub planted_mask: Option<u32>,
    pub alpha_target: f64,
    pub alpha: f64,
    pub m: usize,
    pub n_solutions: usize,
    pub beta0: usize,
    pub beta1: usize,
    pub beta2: Option<usize>,
    pub skeleton_beta1: usize,
    pub cubical_beta1: Option<usize>,
    pub fill_gap: Option<usize>,
    pub girth: Option<u32>,
    pub truncated: bool,
    pub n_edges: usize,
    pub n_faces: usize,
    pub n_cubes: usize,
    pub built_dim: u8,
    pub collapsed: bool,
    pub total_ms: f64,
    pub extras: Option<Extras>,
}

pub struct PrefixInfo<'a> {
    pub n: u32,
    pub k: u32,
    pub m: usize,
    pub clauses: &'a [Clause],
    pub extras_seed: u64,
}

/// Analyse the solution set `set` of the prefix described by `info`.
pub fn analyze(set: &SolutionSet, info: &PrefixInfo, opts: &AnalyzeOpts) -> Row {
    let t0 = Instant::now();
    let s = set.len();
    let (truncated, max_dim) = if s == 0 || s <= opts.max_vertices_dim3 {
        (false, 3u8)
    } else {
        (true, opts.above_cap_dim)
    };
    let cx = build_complex(set, max_dim);
    let cells = cx.n_vertices() + cx.n_edges() + cx.n_faces() + cx.n_cubes();
    let collapsed = cx.built_dim >= 2 && cells > opts.collapse_threshold;
    let b = if collapsed { betti_collapsed(&cx) } else { betti(&cx) };
    let girth = if opts.girth { skeleton_girth(&cx, GIRTH_VERTEX_CAP) } else { None };
    let cubical_beta1 = b.cubical_beta1(cx.built_dim);
    let extras = opts.extras.then(|| compute_extras(&cx, info));
    Row {
        n: info.n,
        k: info.k,
        alpha: info.m as f64 / info.n as f64,
        m: info.m,
        n_solutions: s,
        beta0: b.beta0,
        beta1: b.beta1,
        beta2: b.beta2,
        skeleton_beta1: b.skeleton_beta1,
        cubical_beta1,
        fill_gap: cubical_beta1.map(|c| b.skeleton_beta1 - c),
        girth,
        truncated: truncated && s > 0,
        n_edges: cx.n_edges(),
        n_faces: cx.n_faces(),
        n_cubes: cx.n_cubes(),
        built_dim: cx.built_dim,
        collapsed,
        total_ms: t0.elapsed().as_secs_f64() * 1000.0,
        extras,
        ..Default::default()
    }
}

fn compute_extras(cx: &tlab_core::CubicalComplex, info: &PrefixInfo) -> Extras {
    let mut ex = Extras { space: space_stats(cx, info.extras_seed), ..Default::default() };
    if cx.n_vertices() > 0 {
        let ws = walksat(info.n, info.clauses, 5, 100_000, info.extras_seed);
        ex.walksat_solved = Some(ws.solved);
        ex.walksat_tries = Some(ws.tries);
        ex.walksat_median_flips = ws.median_flips;
        ex.walksat_mean_flips = ws.mean_flips;
        let sp = survey_propagation(info.n, info.clauses, info.extras_seed ^ 0x5eed);
        ex.sp_converged = Some(sp.converged);
        ex.sp_nontrivial = Some(sp.nontrivial);
        ex.sp_iterations = Some(sp.iterations);
        ex.sp_decimated = Some(sp.decimated);
        ex.sp_solved = Some(sp.solved);
    }
    ex
}
