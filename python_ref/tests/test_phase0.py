"""Phase 0: canonical success criterion, 2-skeleton truncation, null model."""

from __future__ import annotations

import random
import unittest

from satlab.complex_builder import build_complex
from satlab.homology import betti_cubical
from satlab.lifecycle import score_family
from satlab.null_model import null_betti, null_permutation


def _row(alpha, s, b0, b1, b2=0):
    return {
        "family": "uniform",
        "seed": 1,
        "alpha_target": alpha,
        "m": int(round(alpha * 14)),
        "n_solutions": s,
        "beta0": b0,
        "cubical_beta1": b1,
        "beta2": b2,
        "truncated": False,
    }


class CriterionTests(unittest.TestCase):
    def test_death_after_beta0_peak_is_fail_order(self) -> None:
        # Mirrors uniform seed 1001: beta1 dies at 3.2, beta0 peaks at 3.1.
        rows = [
            _row(2.0, 100, 1, 0),
            _row(2.2, 60, 2, 1),
            _row(3.1, 20, 5, 1),
            _row(3.2, 15, 4, 0),
            _row(4.0, 3, 2, 0),
        ]
        score = score_family(rows)
        self.assertEqual(score["death_alpha"], 3.2)
        self.assertEqual(score["beta0_peak_alpha"], 3.1)
        self.assertEqual(score["verdict"], "fail_order")
        # The legacy rule (beta1 peak <= beta0 peak) would have accepted this.
        self.assertLessEqual(score["beta1_peak_alpha"], score["beta0_peak_alpha"])

    def test_tied_beta0_peak_uses_first_alpha(self) -> None:
        # Mirrors planted seed 1018: beta0 = 4 at 2.1 and again at 3.0, death 2.9.
        rows = [
            _row(1.5, 300, 1, 1),
            _row(2.1, 90, 4, 2),
            _row(2.8, 40, 3, 1),
            _row(2.9, 35, 3, 0),
            _row(3.0, 30, 4, 0),
            _row(4.0, 5, 2, 0),
        ]
        score = score_family(rows)
        self.assertEqual(score["beta0_peak_alpha"], 2.1)
        self.assertEqual(score["beta0_peak_alpha_last"], 3.0)
        self.assertEqual(score["verdict"], "fail_order")
        self.assertEqual(score["verdict_if_last_beta0_peak"], "success")

    def test_hard_window_rise_fails(self) -> None:
        rows = [
            _row(2.0, 100, 1, 1),
            _row(2.5, 60, 2, 0),
            _row(3.0, 30, 3, 0),
            _row(3.75, 10, 2, 2),
            _row(4.75, 2, 1, 0),
        ]
        self.assertEqual(score_family(rows)["verdict"], "fail_hard_peak")

    def test_hard_window_beta2_rise_fails(self) -> None:
        rows = [
            _row(2.0, 100, 1, 1, 0),
            _row(2.5, 60, 2, 0, 0),
            _row(3.0, 30, 3, 0, 0),
            _row(4.0, 10, 2, 0, 1),
            _row(4.75, 2, 1, 0, 0),
        ]
        self.assertEqual(score_family(rows)["verdict"], "fail_hard_peak")

    def test_onset_must_precede_death(self) -> None:
        rows = [
            _row(1.5, 300, 1, 0),
            _row(2.0, 100, 1, 2),
            _row(2.5, 60, 1, 0),
            _row(3.0, 30, 3, 0),
        ]
        score = score_family(rows)
        self.assertEqual((score["onset_alpha"], score["death_alpha"]), (2.0, 2.5))
        self.assertEqual(score["verdict"], "success")


class TwoSkeletonTests(unittest.TestCase):
    def test_beta1_from_2_skeleton_equals_3_skeleton(self) -> None:
        rng = random.Random(42)
        for trial in range(60):
            n = rng.randint(3, 7)
            pts = sorted(rng.sample(range(1 << n), rng.randint(1, 1 << n)))
            b2 = betti_cubical(build_complex(n, pts, max_dim=2))
            b3 = betti_cubical(build_complex(n, pts, max_dim=3))
            self.assertEqual((b2.beta0, b2.beta1), (b3.beta0, b3.beta1), (n, pts))
            self.assertIsNone(b2.beta2)
            self.assertIsNotNone(b3.beta2)


class NullModelTests(unittest.TestCase):
    def test_null_sets_are_nested_and_size_matched(self) -> None:
        perm = null_permutation(6, seed=1000, rep=0)
        self.assertEqual(sorted(perm), list(range(64)))
        sizes = [40, 33, 33, 20, 7, 0]
        prev = None
        for size in sizes:
            cur = set(perm[:size])
            self.assertEqual(len(cur), size)
            if prev is not None:
                self.assertTrue(cur <= prev)
            prev = cur

    def test_null_permutation_is_deterministic(self) -> None:
        self.assertEqual(null_permutation(5, 7, 1), null_permutation(5, 7, 1))
        self.assertNotEqual(null_permutation(5, 7, 1), null_permutation(5, 7, 2))

    def test_null_betti_full_cube(self) -> None:
        perm = null_permutation(3, 1, 0)
        out = null_betti(3, 8, perm, max_vertices_for_dim3=100)
        self.assertEqual((out["beta0"], out["cubical_beta1"], out["beta2"]), (1, 0, 0))


if __name__ == "__main__":
    unittest.main()
