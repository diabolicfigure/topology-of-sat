"""Size-matched null model for the lifecycle experiment.

Question it answers: is "cubical beta1 dies as alpha grows" a property of SAT
solution spaces, or would *any* subset of the hypercube of the same size |S|
show the same curve?

Construction (nested, size-matched):

* draw one uniformly random permutation pi of {0, ..., 2^n - 1}
  (seeded, ``random.Random(null_seed(seed, rep)).shuffle``);
* at every density alpha of a family, the null solution set is the first
  |S(alpha)| entries of pi.

Because |S(alpha)| is non-increasing along a clause stream, the null sets are
nested exactly like the real ones (a decreasing filtration), and each one is,
marginally, a uniformly random subset of size |S(alpha)|.
"""

from __future__ import annotations

import random

from satlab.complex_builder import build_complex
from satlab.homology import betti_1skeleton, betti_cubical

NULL_SEED_STRIDE = 1_000_003


def null_seed(seed: int, rep: int) -> int:
    """Seed of replicate ``rep`` for family ``seed`` (shared with the Rust core)."""
    return seed * NULL_SEED_STRIDE + rep + 1


def null_permutation(n: int, seed: int, rep: int) -> list[int]:
    perm = list(range(1 << n))
    random.Random(null_seed(seed, rep)).shuffle(perm)
    return perm


def null_betti(
    n: int,
    size: int,
    perm: list[int],
    *,
    max_vertices_for_dim3: int,
    above_cap_dim: int = 2,
) -> dict:
    """Betti numbers of the induced cubical complex of perm[:size]."""
    verts = sorted(perm[:size])
    if size == 0:
        return {"n_solutions": 0, "beta0": 0, "cubical_beta1": 0, "beta2": 0}
    max_dim = 3 if size <= max_vertices_for_dim3 else above_cap_dim
    complex_ = build_complex(n, verts, max_dim=max_dim)
    if complex_.built_dim >= 2:
        betti = betti_cubical(complex_)
        cubical_beta1 = betti.beta1
    else:
        betti = betti_1skeleton(complex_)
        cubical_beta1 = None
    return {
        "n_solutions": size,
        "beta0": betti.beta0,
        "cubical_beta1": cubical_beta1,
        "beta2": betti.beta2,
    }
