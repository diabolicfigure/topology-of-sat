"""Export golden examples from the Python reference for the Rust tests.

Usage (from python_ref/):

    python tools/export_golden.py ../crates/engine/tests/golden

Writes one JSON file per example plus ``pyrandom.json`` with raw outputs of
``random.Random`` (getrandbits, randrange, sample in both of CPython's code
paths, shuffle) so the Rust port is checked against the real interpreter.
"""

from __future__ import annotations

import json
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from satlab.extractor import enumerate_solutions  # noqa: E402
from satlab.generators import clause_stream, prefix_formula  # noqa: E402
from satlab.pipeline import analyze_formula  # noqa: E402

EXAMPLES = [
    # (name, n, k, kind, seed, m)
    ("uniform_n8_seed3_m12", 8, 3, "uniform", 3, 12),
    ("planted_n10_seed5_m30", 10, 3, "planted", 5, 30),
    ("uniform_n12_seed1001_m26", 12, 3, "uniform", 1001, 26),
    ("planted_n14_seed1018_m29", 14, 3, "planted", 1018, 29),
    ("uniform_n22_seed7_m40", 22, 3, "uniform", 7, 40),
]


def export_example(out: Path, name, n, k, kind, seed, m) -> None:
    rng = random.Random(seed)
    clauses, plant = clause_stream(n, k, m, rng, family=kind)
    record = {
        "name": name,
        "n": n,
        "k": k,
        "kind": kind,
        "seed": seed,
        "m": m,
        "clauses": [list(c) for c in clauses],
        "planted_mask": plant,
    }
    if n <= 16:
        formula = prefix_formula(n, k, clauses, m, seed=seed, family=kind, planted_mask=plant)
        result = analyze_formula(formula, max_vertices_for_dim3=2500, compute_girth=True)
        record.update(
            {
                "solutions": enumerate_solutions(formula),
                "n_edges": result.n_edges,
                "n_faces": result.n_faces,
                "n_cubes": result.n_cubes,
                "built_dim": result.built_dim,
                "beta0": result.beta0,
                "beta1": result.beta1,
                "beta2": result.beta2,
                "skeleton_beta1": result.skeleton_beta1,
                "cubical_beta1": result.cubical_beta1,
                "girth": result.girth,
            }
        )
    (out / f"{name}.json").write_text(json.dumps(record), encoding="utf-8")


def export_pyrandom(out: Path) -> None:
    r = random.Random(12345)
    data = {
        "seed": 12345,
        "getrandbits32": [r.getrandbits(32) for _ in range(5)],
        "getrandbits45": [r.getrandbits(45) for _ in range(5)],
        "randrange_1e6": [r.randrange(1_000_000) for _ in range(5)],
        "sample_pool_14_3": r.sample(list(range(1, 15)), 3),
        "sample_set_24_3": r.sample(list(range(1, 25)), 3),
        "sample_set_200_10": r.sample(list(range(200)), 10),
    }
    perm = list(range(50))
    r.shuffle(perm)
    data["shuffle_50"] = perm
    big = random.Random(2**40 + 7)
    data["bigseed"] = 2**40 + 7
    data["bigseed_getrandbits32"] = [big.getrandbits(32) for _ in range(3)]
    (out / "pyrandom.json").write_text(json.dumps(data), encoding="utf-8")


def main() -> int:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "golden")
    out.mkdir(parents=True, exist_ok=True)
    for example in EXAMPLES:
        export_example(out, *example)
    export_pyrandom(out)
    print(f"wrote {len(EXAMPLES)} examples + pyrandom.json to {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
