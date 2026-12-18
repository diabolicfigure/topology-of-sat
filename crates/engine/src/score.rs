//! Port of `satlab.lifecycle.score_family` and `mean_curve` (bit-for-bit
//! the same decisions; the cross-validation compares the verdicts).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const HARD_WINDOW: (f64, f64) = (3.5, 4.5);

/// The fields of a row that scoring needs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScoreRow {
    pub family: String,
    pub seed: i64,
    pub alpha_target: f64,
    pub m: usize,
    pub n_solutions: usize,
    pub beta0: usize,
    pub cubical_beta1: Option<usize>,
    pub beta2: Option<usize>,
    pub truncated: bool,
    pub fill_gap: Option<usize>,
    pub girth: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FamilyScore {
    pub family: Option<String>,
    pub seed: Option<i64>,
    pub onset_alpha: Option<f64>,
    pub beta1_peak_alpha: Option<f64>,
    pub beta1_peak_value: Option<usize>,
    pub death_alpha: Option<f64>,
    pub beta0_peak_alpha: Option<f64>,
    pub beta0_peak_alpha_last: Option<f64>,
    pub beta0_peak_value: Option<usize>,
    pub collapse_alpha: Option<f64>,
    pub hard_beta1_max: Option<usize>,
    pub hard_beta2_max: Option<usize>,
    pub pre_window_beta1_max: Option<usize>,
    pub pre_window_beta2_max: Option<usize>,
    pub verdict: String,
    pub verdict_if_last_beta0_peak: String,
}

/// First element with the maximal key (Python's `max` keeps the first).
fn first_max<'a, T, K: Ord + Copy>(items: &[&'a T], key: impl Fn(&T) -> K) -> Option<&'a T> {
    let mut best: Option<&T> = None;
    for &it in items {
        if best.map_or(true, |b| key(it) > key(b)) {
            best = Some(it);
        }
    }
    best
}

pub fn score_family(rows: &[ScoreRow]) -> FamilyScore {
    let mut ordered: Vec<&ScoreRow> = rows.iter().collect();
    ordered.sort_by_key(|r| r.m); // stable, as Python's sorted
    let sat: Vec<&ScoreRow> = ordered.iter().copied().filter(|r| r.n_solutions > 0).collect();
    let cubical: Vec<&ScoreRow> = sat.iter().copied().filter(|r| r.cubical_beta1.is_some()).collect();
    let b1 = |r: &ScoreRow| r.cubical_beta1.unwrap();

    let onset = cubical.iter().find(|r| b1(r) > 0).map(|r| r.alpha_target);
    let mut death = None;
    if onset.is_some() {
        let last_pos = cubical
            .iter()
            .filter(|r| b1(r) > 0)
            .map(|r| r.alpha_target)
            .fold(f64::NEG_INFINITY, f64::max);
        death = cubical.iter().find(|r| r.alpha_target > last_pos && b1(r) == 0).map(|r| r.alpha_target);
    }
    let peak_b1 = first_max(&cubical, |r| r.cubical_beta1.unwrap());
    let peak_b0 = first_max(&sat, |r| r.beta0);
    let peak_b0_last = peak_b0.and_then(|p| sat.iter().copied().filter(|r| r.beta0 == p.beta0).last());
    let collapse = ordered.iter().find(|r| r.n_solutions == 0).map(|r| r.alpha_target);

    let (lo, hi) = HARD_WINDOW;
    let hard: Vec<&ScoreRow> = cubical.iter().copied().filter(|r| lo <= r.alpha_target && r.alpha_target <= hi).collect();
    let before: Vec<&ScoreRow> = cubical.iter().copied().filter(|r| r.alpha_target < lo).collect();
    let max_of = |items: &[&ScoreRow], f: &dyn Fn(&ScoreRow) -> Option<usize>| items.iter().filter_map(|r| f(r)).max();
    let hard_beta1_max = max_of(&hard, &|r| r.cubical_beta1);
    let hard_beta2_max = max_of(&hard, &|r| r.beta2);
    let pre_beta1_max = max_of(&before, &|r| r.cubical_beta1);
    let pre_beta2_max = max_of(&before, &|r| r.beta2);
    let rises = |w: Option<usize>, p: Option<usize>| w.is_some_and(|w| w > p.unwrap_or(0));
    let hard_peak = rises(hard_beta1_max, pre_beta1_max) || rises(hard_beta2_max, pre_beta2_max);

    let decide = |b0_alpha: Option<f64>| -> String {
        let v = if onset.is_none() {
            "no_signal"
        } else if hard_peak {
            "fail_hard_peak"
        } else if death.is_none() {
            if collapse.is_none() {
                "fail_beta1_persists"
            } else {
                "partial_dies_at_unsat"
            }
        } else {
            let (o, d) = (onset.unwrap(), death.unwrap());
            match b0_alpha {
                Some(b) if o < d && d <= b => "success",
                _ => "fail_order",
            }
        };
        v.to_string()
    };
    let b0_alpha = peak_b0.map(|r| r.alpha_target);
    let b0_alpha_last = peak_b0_last.map(|r| r.alpha_target);
    FamilyScore {
        family: ordered.first().map(|r| r.family.clone()),
        seed: ordered.first().map(|r| r.seed),
        onset_alpha: onset,
        beta1_peak_alpha: peak_b1.map(|r| r.alpha_target),
        beta1_peak_value: peak_b1.and_then(|r| r.cubical_beta1),
        death_alpha: death,
        beta0_peak_alpha: b0_alpha,
        beta0_peak_alpha_last: b0_alpha_last,
        beta0_peak_value: peak_b0.map(|r| r.beta0),
        collapse_alpha: collapse,
        hard_beta1_max,
        hard_beta2_max,
        pre_window_beta1_max: pre_beta1_max,
        pre_window_beta2_max: pre_beta2_max,
        verdict: decide(b0_alpha),
        verdict_if_last_beta0_peak: decide(b0_alpha_last),
    }
}

/// Python `repr(float)` for the values that occur here.
pub fn py_float(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e16 {
        format!("{x:.1}")
    } else {
        format!("{x}")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CurvePoint {
    pub trials: usize,
    pub mean_solutions: Option<f64>,
    pub mean_beta0: Option<f64>,
    pub mean_cubical_beta1: Option<f64>,
    pub mean_beta2: Option<f64>,
    pub mean_fill_gap: Option<f64>,
    pub mean_girth: Option<f64>,
    pub frac_beta1_pos: f64,
    pub truncated_frac: f64,
}

/// `satlab.lifecycle.mean_curve`: key "family,alpha=<repr>".
pub fn mean_curve(rows: &[ScoreRow]) -> BTreeMap<String, CurvePoint> {
    let mut groups: BTreeMap<(String, u64), Vec<&ScoreRow>> = BTreeMap::new();
    for r in rows {
        groups.entry((r.family.clone(), (r.alpha_target * 1e6).round() as u64)).or_default().push(r);
    }
    let mean = |items: &[&ScoreRow], f: &dyn Fn(&ScoreRow) -> Option<f64>| {
        let v: Vec<f64> = items.iter().filter_map(|r| f(r)).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    };
    groups
        .into_iter()
        .map(|((family, _), items)| {
            let alpha = items[0].alpha_target;
            let len = items.len() as f64;
            (
                format!("{family},alpha={}", py_float(alpha)),
                CurvePoint {
                    trials: items.len(),
                    mean_solutions: mean(&items, &|r| Some(r.n_solutions as f64)),
                    mean_beta0: mean(&items, &|r| Some(r.beta0 as f64)),
                    mean_cubical_beta1: mean(&items, &|r| r.cubical_beta1.map(|v| v as f64)),
                    mean_beta2: mean(&items, &|r| r.beta2.map(|v| v as f64)),
                    mean_fill_gap: mean(&items, &|r| r.fill_gap.map(|v| v as f64)),
                    mean_girth: mean(&items, &|r| r.girth.map(|v| v as f64)),
                    frac_beta1_pos: items.iter().filter(|r| r.cubical_beta1.unwrap_or(0) > 0).count() as f64 / len,
                    truncated_frac: items.iter().filter(|r| r.truncated).count() as f64 / len,
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(alpha: f64, s: usize, b0: usize, b1: usize) -> ScoreRow {
        ScoreRow {
            family: "uniform".into(),
            seed: 1,
            alpha_target: alpha,
            m: (alpha * 14.0).round() as usize,
            n_solutions: s,
            beta0: b0,
            cubical_beta1: Some(b1),
            beta2: Some(0),
            truncated: false,
            fill_gap: None,
            girth: None,
        }
    }

    #[test]
    fn same_cases_as_python_tests() {
        let s = score_family(&[row(2.0, 100, 1, 0), row(2.2, 60, 2, 1), row(3.1, 20, 5, 1), row(3.2, 15, 4, 0), row(4.0, 3, 2, 0)]);
        assert_eq!(s.verdict, "fail_order");
        let s = score_family(&[
            row(1.5, 300, 1, 1),
            row(2.1, 90, 4, 2),
            row(2.8, 40, 3, 1),
            row(2.9, 35, 3, 0),
            row(3.0, 30, 4, 0),
            row(4.0, 5, 2, 0),
        ]);
        assert_eq!((s.verdict.as_str(), s.verdict_if_last_beta0_peak.as_str()), ("fail_order", "success"));
        let s = score_family(&[row(1.5, 200, 1, 0), row(2.0, 80, 1, 3), row(2.5, 40, 2, 1), row(3.0, 20, 4, 0), row(3.5, 8, 3, 0), row(4.0, 3, 2, 0), row(5.0, 0, 0, 0)]);
        assert_eq!(s.verdict, "success");
        assert_eq!((s.onset_alpha, s.death_alpha, s.collapse_alpha), (Some(2.0), Some(3.0), Some(5.0)));
    }

    #[test]
    fn py_float_repr() {
        assert_eq!(py_float(1.0), "1.0");
        assert_eq!(py_float(1.25), "1.25");
        assert_eq!(py_float(18.0 / 14.0), "1.2857142857142858");
    }
}
