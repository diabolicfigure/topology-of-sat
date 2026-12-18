//! Solution sets as bitsets over {0,1}^n, with O(1) rank queries.
//!
//! Adding a clause c removes exactly the subcube of assignments that falsify
//! c, so S(φ ∧ c) = S(φ) \ Q(c) ⊆ S(φ): the update is incremental and never
//! recomputes from scratch. The removal works word by word: the constraint on
//! the low 6 variable bits becomes a 64-bit mask, the constraint on the high
//! bits selects which words are touched.

use crate::formula::Clause;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolutionSet {
    pub n: u32,
    words: Vec<u64>,
}

/// Mask of positions p in 0..64 whose bits agree with (`fixed_val` on `fixed_mask`).
fn low_word_mask(fixed_mask: u32, fixed_val: u32) -> u64 {
    let mut m = 0u64;
    for p in 0..64u32 {
        if p & fixed_mask == fixed_val & fixed_mask {
            m |= 1 << p;
        }
    }
    m
}

impl SolutionSet {
    /// All 2^n assignments (the empty formula).
    pub fn full(n: u32) -> Self {
        assert!(n <= 30, "bitset enumeration supports n <= 30");
        let bits = 1usize << n;
        let n_words = bits.div_ceil(64);
        let mut words = vec![u64::MAX; n_words];
        if bits < 64 {
            words[0] = (1u64 << bits) - 1;
        }
        SolutionSet { n, words }
    }

    pub fn empty(n: u32) -> Self {
        let n_words = (1usize << n).div_ceil(64);
        SolutionSet { n, words: vec![0; n_words] }
    }

    pub fn from_points(n: u32, pts: &[u32]) -> Self {
        let mut s = Self::empty(n);
        for &p in pts {
            s.insert(p);
        }
        s
    }

    #[inline]
    pub fn contains(&self, x: u32) -> bool {
        (self.words[(x >> 6) as usize] >> (x & 63)) & 1 == 1
    }

    #[inline]
    pub fn insert(&mut self, x: u32) {
        self.words[(x >> 6) as usize] |= 1 << (x & 63);
    }

    #[inline]
    pub fn remove(&mut self, x: u32) {
        self.words[(x >> 6) as usize] &= !(1 << (x & 63));
    }

    pub fn len(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    /// Remove every assignment that falsifies `clause` (in place).
    pub fn add_clause(&mut self, clause: &Clause) {
        // An assignment falsifies the clause iff every literal is false:
        // positive literal v -> bit v-1 is 0; negative literal -> bit is 1.
        let mut fixed_mask = 0u32;
        let mut fixed_val = 0u32;
        for &lit in clause {
            let b = 1u32 << (lit.unsigned_abs() - 1);
            if fixed_mask & b != 0 {
                // x ∨ ¬x: tautology, falsified by nothing; x ∨ x: same bit, same value.
                let want = if lit < 0 { b } else { 0 };
                if fixed_val & b != want {
                    return;
                }
                continue;
            }
            fixed_mask |= b;
            if lit < 0 {
                fixed_val |= b;
            }
        }
        if self.n < 6 {
            for x in 0..(1u32 << self.n) {
                if x & fixed_mask == fixed_val {
                    self.remove(x);
                }
            }
            return;
        }
        let low = low_word_mask(fixed_mask & 63, fixed_val & 63);
        let hi_mask = fixed_mask >> 6;
        let hi_val = fixed_val >> 6;
        let free = ((self.words.len() - 1) as u32) & !hi_mask;
        // enumerate word indices w with w & hi_mask == hi_val
        let mut sub = free;
        loop {
            let w = (hi_val | sub) as usize;
            self.words[w] &= !low;
            if sub == 0 {
                break;
            }
            sub = (sub - 1) & free;
        }
    }

    pub fn add_clauses(&mut self, clauses: &[Clause]) {
        for c in clauses {
            self.add_clause(c);
        }
    }

    /// Satisfying assignments in ascending order (as `satlab.extractor`).
    pub fn to_vec(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.len());
        for (wi, &w) in self.words.iter().enumerate() {
            let mut bits = w;
            while bits != 0 {
                let t = bits.trailing_zeros();
                out.push(((wi as u32) << 6) | t);
                bits &= bits - 1;
            }
        }
        out
    }

    pub fn words(&self) -> &[u64] {
        &self.words
    }
}

/// Rank structure: index of x among the members of a set, in O(1).
pub struct Ranked<'a> {
    set: &'a SolutionSet,
    prefix: Vec<u32>,
}

impl<'a> Ranked<'a> {
    pub fn new(set: &'a SolutionSet) -> Self {
        let mut prefix = Vec::with_capacity(set.words.len() + 1);
        let mut acc = 0u32;
        for &w in &set.words {
            prefix.push(acc);
            acc += w.count_ones();
        }
        prefix.push(acc);
        Ranked { set, prefix }
    }

    #[inline]
    pub fn contains(&self, x: u32) -> bool {
        self.set.contains(x)
    }

    /// Index of `x` in the ascending member list; `None` if `x` is not a member.
    #[inline]
    pub fn rank(&self, x: u32) -> Option<u32> {
        if !self.set.contains(x) {
            return None;
        }
        let wi = (x >> 6) as usize;
        let below = self.set.words[wi] & ((1u64 << (x & 63)) - 1);
        Some(self.prefix[wi] + below.count_ones())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::{clause_stream, satisfies, Kind};

    fn brute(n: u32, clauses: &[Clause]) -> Vec<u32> {
        (0..(1u32 << n)).filter(|&x| satisfies(x, clauses)).collect()
    }

    #[test]
    fn incremental_matches_brute_force() {
        for n in [1u32, 3, 5, 6, 7, 9, 12] {
            let k = n.min(3);
            for seed in 0..5 {
                let s = clause_stream(n, k, 6 * n as usize, Kind::Uniform, seed);
                let mut set = SolutionSet::full(n);
                for m in 0..=s.clauses.len() {
                    assert_eq!(set.to_vec(), brute(n, &s.clauses[..m]), "n={n} seed={seed} m={m}");
                    if m < s.clauses.len() {
                        let before = set.clone();
                        set.add_clause(&s.clauses[m]);
                        // monotone: S(φ ∧ c) ⊆ S(φ)
                        for x in set.to_vec() {
                            assert!(before.contains(x));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn rank_is_index() {
        let set = SolutionSet::from_points(8, &[3, 64, 65, 200, 255]);
        let r = Ranked::new(&set);
        let v = set.to_vec();
        for (i, &x) in v.iter().enumerate() {
            assert_eq!(r.rank(x), Some(i as u32));
        }
        assert_eq!(r.rank(4), None);
    }
}
