"""Path C: grow one clause stream and watch topology vs alpha."""

from __future__ import annotations

import argparse
import csv
import json
import random
import sys
from collections import defaultdict
from pathlib import Path

from satlab.generators import clause_stream, prefix_formula
from satlab.null_model import null_betti, null_permutation
from satlab.pipeline import analyze_formula

FIELDNAMES = [
    "family_id",
    "n",
    "k",
    "family",
    "seed",
    "planted_mask",
    "alpha_target",
    "alpha",
    "m",
    "n_solutions",
    "beta0",
    "beta1",
    "beta2",
    "skeleton_beta1",
    "cubical_beta1",
    "fill_gap",
    "girth",
    "truncated",
    "n_edges",
    "n_faces",
    "n_cubes",
    "built_dim",
    "total_ms",
]


def lifecycle_alphas() -> list[float]:
    low = [1.00, 1.25]
    fine = [round(1.5 + i * 0.1, 1) for i in range(21)]  # 1.5 .. 3.5
    high = [3.75, 4.00, 4.25, 4.50, 4.75, 5.00]
    return low + fine + high


def m_schedule(n: int, alphas: list[float]) -> list[tuple[float, int]]:
    seen: set[int] = set()
    out: list[tuple[float, int]] = []
    for alpha in alphas:
        m = int(round(alpha * n))
        if m not in seen:
            seen.add(m)
            out.append((alpha, m))
    return out


HARD_WINDOW = (3.5, 4.5)


def score_family(rows: list[dict]) -> dict:
    """Apply the Path C success/failure rules to one growing family.

    Canonical criterion (README §2.2). A family is a **success** iff

        alpha_onset < alpha_death <= alpha_beta0_peak

    and inside the hard window [3.5, 4.5] neither cubical beta1 nor beta2
    rises above its maximum over earlier densities.

    * onset: first alpha with cubical beta1 > 0.
    * death: first alpha after the last positive cubical beta1 at which
      cubical beta1 = 0 (it stays 0 from there on, by construction).
    * beta0 peak: the **first** alpha (smallest) at which beta0 attains its
      maximum over satisfiable prefixes. Ties are broken toward the earliest
      alpha, which is the strict reading. The lenient reading ("beta0 attains
      its maximum at some alpha >= death") is reported separately as
      ``verdict_if_last_beta0_peak`` so the effect of the tie-break is visible.

    Before 2026-12 the code tested ``beta1_peak <= beta0_peak`` instead of
    ``death <= beta0_peak``; that weaker rule disagreed with README §2.2.
    """
    ordered = sorted(rows, key=lambda row: row["m"])
    sat = [row for row in ordered if row["n_solutions"] > 0]
    # cubical beta1 is exact whenever the 2-skeleton was built.
    cubical = [row for row in sat if row["cubical_beta1"] is not None]

    onset = next((row["alpha_target"] for row in cubical if row["cubical_beta1"] > 0), None)
    death = None
    if onset is not None:
        last_pos = max(row["alpha_target"] for row in cubical if row["cubical_beta1"] > 0)
        death = next(
            (
                row["alpha_target"]
                for row in cubical
                if row["alpha_target"] > last_pos and row["cubical_beta1"] == 0
            ),
            None,
        )

    # max() returns the first maximal element, i.e. the smallest alpha.
    peak_b1 = max(cubical, key=lambda row: row["cubical_beta1"], default=None)
    peak_b0 = max(sat, key=lambda row: row["beta0"], default=None)
    peak_b0_last = None
    if peak_b0 is not None:
        peak_b0_last = [row for row in sat if row["beta0"] == peak_b0["beta0"]][-1]
    collapse = next((row["alpha_target"] for row in ordered if row["n_solutions"] == 0), None)

    lo, hi = HARD_WINDOW
    hard = [row for row in cubical if lo <= row["alpha_target"] <= hi]
    before = [row for row in cubical if row["alpha_target"] < lo]

    def max_of(items, key):
        vals = [row[key] for row in items if row[key] is not None]
        return max(vals) if vals else None

    hard_beta1_max = max_of(hard, "cubical_beta1")
    hard_beta2_max = max_of(hard, "beta2")
    pre_beta1_max = max_of(before, "cubical_beta1")
    pre_beta2_max = max_of(before, "beta2")

    def rises(window_max, pre_max) -> bool:
        if window_max is None:
            return False
        return window_max > (pre_max if pre_max is not None else 0)

    hard_peak = rises(hard_beta1_max, pre_beta1_max) or rises(hard_beta2_max, pre_beta2_max)

    def decide(b0_alpha):
        if onset is None:
            return "no_signal"
        if hard_peak:
            return "fail_hard_peak"
        if death is None:
            return "fail_beta1_persists" if collapse is None else "partial_dies_at_unsat"
        if b0_alpha is None or not (onset < death <= b0_alpha):
            return "fail_order"
        return "success"

    b0_alpha = peak_b0["alpha_target"] if peak_b0 else None
    b0_alpha_last = peak_b0_last["alpha_target"] if peak_b0_last else None
    return {
        "family": ordered[0]["family"] if ordered else None,
        "seed": ordered[0]["seed"] if ordered else None,
        "onset_alpha": onset,
        "beta1_peak_alpha": peak_b1["alpha_target"] if peak_b1 else None,
        "beta1_peak_value": peak_b1["cubical_beta1"] if peak_b1 else None,
        "death_alpha": death,
        "beta0_peak_alpha": b0_alpha,
        "beta0_peak_alpha_last": b0_alpha_last,
        "beta0_peak_value": peak_b0["beta0"] if peak_b0 else None,
        "collapse_alpha": collapse,
        "hard_beta1_max": hard_beta1_max,
        "hard_beta2_max": hard_beta2_max,
        "pre_window_beta1_max": pre_beta1_max,
        "pre_window_beta2_max": pre_beta2_max,
        "verdict": decide(b0_alpha),
        "verdict_if_last_beta0_peak": decide(b0_alpha_last),
    }


def run_lifecycle(
    *,
    n: int,
    k: int,
    n_families: int,
    seed0: int,
    families: list[str],
    out_csv: Path,
    max_vertices_for_dim3: int,
    above_cap_dim: int = 2,
    null_reps: int = 0,
    verbose: bool = True,
) -> tuple[list[dict], dict]:
    alphas = lifecycle_alphas()
    schedule = m_schedule(n, alphas)
    m_max = schedule[-1][1]
    out_csv.parent.mkdir(parents=True, exist_ok=True)
    rows: list[dict] = []
    null_rows: list[dict] = []

    with out_csv.open("w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=FIELDNAMES, extrasaction="ignore")
        writer.writeheader()
        family_id = 0
        for family in families:
            for offset in range(n_families):
                seed = seed0 + family_id
                family_id += 1
                rng = random.Random(seed)
                clauses, plant = clause_stream(n, k, m_max, rng, family=family)
                for alpha_target, m in schedule:
                    formula = prefix_formula(
                        n,
                        k,
                        clauses,
                        m,
                        seed=seed,
                        family=family,
                        planted_mask=plant,
                    )
                    result = analyze_formula(
                        formula,
                        max_vertices_for_dim3=max_vertices_for_dim3,
                        compute_girth=True,
                        above_cap_dim=above_cap_dim,
                    )
                    row = result.as_log_row()
                    row["family_id"] = family_id
                    row["alpha_target"] = alpha_target
                    writer.writerow(row)
                    handle.flush()
                    rows.append(row)
                    if verbose:
                        cubical = row["cubical_beta1"] if row["cubical_beta1"] is not None else "na"
                        print(
                            f"id={family_id} {family} seed={seed} a={alpha_target:.2f} m={m} "
                            f"|S|={row['n_solutions']} b0={row['beta0']} "
                            f"b1c={cubical} b2={row['beta2']} girth={row['girth']} "
                            f"{row['total_ms']:.1f}ms",
                            flush=True,
                        )
                family_rows = rows[-len(schedule):]
                for rep in range(null_reps):
                    null_rows.extend(
                        null_family_rows(
                            n,
                            family_rows,
                            rep,
                            max_vertices_for_dim3=max_vertices_for_dim3,
                            above_cap_dim=above_cap_dim,
                        )
                    )

    if null_rows:
        null_csv = out_csv.with_suffix(".null.csv")
        with null_csv.open("w", newline="", encoding="utf-8") as handle:
            writer = csv.DictWriter(handle, fieldnames=NULL_FIELDNAMES, extrasaction="ignore")
            writer.writeheader()
            writer.writerows(null_rows)

    summary = {
        "n": n,
        "k": k,
        "n_families_per_kind": n_families,
        "kinds": families,
        "n_rows": len(rows),
        "max_vertices_dim3": max_vertices_for_dim3,
        "above_cap_dim": above_cap_dim,
        "criterion": "README §2.2: onset < death <= first beta0 peak; no beta1/beta2 rise in [3.5, 4.5]",
        **score_all(rows),
        "mean_curve": mean_curve(rows),
    }
    if null_rows:
        null_scores = score_all(null_rows, key=("family", "seed", "rep"))
        summary["null_model"] = {
            "construction": "nested size-matched uniform subsets (first |S(alpha)| points of a seeded random permutation of {0,1}^n)",
            "reps_per_family": null_reps,
            "verdict_counts": null_scores["verdict_counts"],
            "verdict_counts_if_last_beta0_peak": null_scores["verdict_counts_if_last_beta0_peak"],
            "mean_curve": mean_curve(null_rows),
        }
    return rows, summary


NULL_FIELDNAMES = [
    "family_id",
    "family",
    "seed",
    "rep",
    "alpha_target",
    "m",
    "n_solutions",
    "beta0",
    "cubical_beta1",
    "beta2",
]


def null_family_rows(
    n: int,
    family_rows: list[dict],
    rep: int,
    *,
    max_vertices_for_dim3: int,
    above_cap_dim: int,
) -> list[dict]:
    """Size-matched null replicate of one family (see satlab.null_model)."""
    seed = family_rows[0]["seed"]
    perm = null_permutation(n, seed, rep)
    out = []
    for row in family_rows:
        betti = null_betti(
            n,
            row["n_solutions"],
            perm,
            max_vertices_for_dim3=max_vertices_for_dim3,
            above_cap_dim=above_cap_dim,
        )
        out.append(
            {
                "family_id": row["family_id"],
                "family": f"null_{row['family']}",
                "seed": seed,
                "rep": rep,
                "alpha_target": row["alpha_target"],
                "m": row["m"],
                "truncated": row["n_solutions"] > max_vertices_for_dim3,
                "fill_gap": None,
                "girth": None,
                **betti,
            }
        )
    return out


def score_all(rows: list[dict], key=("family", "seed")) -> dict:
    grouped: dict[tuple, list[dict]] = defaultdict(list)
    for row in rows:
        grouped[tuple(row[name] for name in key)].append(row)
    scores = [score_family(items) for items in grouped.values()]
    counts: dict[str, int] = defaultdict(int)
    lenient: dict[str, int] = defaultdict(int)
    for score in scores:
        counts[score["verdict"]] += 1
        lenient[score["verdict_if_last_beta0_peak"]] += 1
    return {
        "verdict_counts": dict(counts),
        "verdict_counts_if_last_beta0_peak": dict(lenient),
        "families": scores,
    }


def mean_curve(rows: list[dict]) -> dict[str, dict]:
    groups: dict[tuple[str, float], list[dict]] = defaultdict(list)
    for row in rows:
        groups[(row["family"], row["alpha_target"])].append(row)

    def mean(items: list[dict], key: str):
        vals = [item[key] for item in items if item[key] is not None]
        return (sum(vals) / len(vals)) if vals else None

    curve: dict[str, dict] = {}
    for (family, alpha), items in sorted(groups.items()):
        curve[f"{family},alpha={alpha}"] = {
            "trials": len(items),
            "mean_solutions": mean(items, "n_solutions"),
            "mean_beta0": mean(items, "beta0"),
            "mean_cubical_beta1": mean(items, "cubical_beta1"),
            "mean_beta2": mean(items, "beta2"),
            "mean_fill_gap": mean(items, "fill_gap"),
            "mean_girth": mean(items, "girth"),
            "frac_beta1_pos": sum(
                1 for item in items if (item["cubical_beta1"] or 0) > 0
            )
            / len(items),
            "truncated_frac": sum(1 for item in items if item["truncated"]) / len(items),
        }
    return curve


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Path C lifecycle: grow one clause stream. Does not claim P != NP."
    )
    parser.add_argument("--n", type=int, default=14)
    parser.add_argument("--k", type=int, default=3)
    parser.add_argument("--families", type=int, default=12, help="families per kind")
    parser.add_argument("--kind", type=str, default="uniform,planted")
    parser.add_argument("--seed0", type=int, default=1000)
    parser.add_argument("--out", type=Path, default=Path("results/path_c_n14.csv"))
    parser.add_argument("--max-vertices-dim3", type=int, default=2500)
    parser.add_argument(
        "--above-cap-dim",
        type=int,
        choices=(1, 2),
        default=2,
        help="skeleton built when |S| exceeds the dim-3 cap (2 keeps cubical beta1 exact)",
    )
    parser.add_argument("--null-reps", type=int, default=0, help="null-model replicates per family")
    parser.add_argument("--quiet", action="store_true")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.n > 16:
        print("Lifecycle full-enum path refuses n > 16 in this pass.", file=sys.stderr)
        return 2
    kinds = [part.strip() for part in args.kind.split(",") if part.strip()]
    rows, summary = run_lifecycle(
        n=args.n,
        k=args.k,
        n_families=args.families,
        seed0=args.seed0,
        families=kinds,
        out_csv=args.out,
        max_vertices_for_dim3=args.max_vertices_dim3,
        above_cap_dim=args.above_cap_dim,
        null_reps=args.null_reps,
        verbose=not args.quiet,
    )
    del rows
    summary_path = args.out.with_suffix(".summary.json")
    summary_path.write_text(json.dumps(summary, indent=2), encoding="utf-8")
    brief = {
        "verdict_counts": summary["verdict_counts"],
        "verdict_counts_if_last_beta0_peak": summary["verdict_counts_if_last_beta0_peak"],
    }
    if "null_model" in summary:
        brief["null_verdict_counts"] = summary["null_model"]["verdict_counts"]
    print(json.dumps(brief, indent=2))
    print(f"wrote {args.out} and {summary_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
