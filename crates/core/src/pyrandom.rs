//! Bit-exact port of the parts of CPython's `random.Random` used by `satlab`.
//!
//! The Python reference seeds `random.Random(seed)` with an int and then
//! calls `sample`, `randrange` and `shuffle`. To reproduce its clause streams
//! (and therefore its Betti numbers) seed for seed, we reimplement:
//!
//! * MT19937 with `init_by_array` (CPython `random_seed` for int seeds:
//!   the absolute value split into 32-bit little-endian words, `[0]` for 0);
//! * `getrandbits(k)` for `k <= 32` (`genrand_uint32() >> (32 - k)`), and
//!   the general multi-word form;
//! * `_randbelow_with_getrandbits(n)`: `k = n.bit_length()`, rejection loop;
//! * `sample(population, k)`: both the pool branch and the set branch, with
//!   CPython's `setsize` rule;
//! * `shuffle(x)`: Fisher–Yates from the end with `_randbelow(i + 1)`.
//!
//! These algorithms are unchanged from CPython 3.9 to 3.13. The golden tests
//! in `crates/core/tests/golden.rs` check the port against values produced by
//! the actual Python interpreter.

const N: usize = 624;
const M: usize = 397;
const MATRIX_A: u32 = 0x9908_b0df;
const UPPER_MASK: u32 = 0x8000_0000;
const LOWER_MASK: u32 = 0x7fff_ffff;

#[derive(Clone)]
pub struct PyRandom {
    mt: [u32; N],
    mti: usize,
}

impl PyRandom {
    /// Equivalent to `random.Random(seed)` for an integer seed.
    pub fn new(seed: i128) -> Self {
        let mut value = seed.unsigned_abs();
        let mut key = Vec::new();
        while value > 0 {
            key.push((value & 0xffff_ffff) as u32);
            value >>= 32;
        }
        if key.is_empty() {
            key.push(0);
        }
        let mut rng = PyRandom { mt: [0; N], mti: N + 1 };
        rng.init_by_array(&key);
        rng
    }

    fn init_genrand(&mut self, s: u32) {
        self.mt[0] = s;
        for i in 1..N {
            let prev = self.mt[i - 1];
            self.mt[i] = 1_812_433_253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(i as u32);
        }
        self.mti = N;
    }

    fn init_by_array(&mut self, key: &[u32]) {
        self.init_genrand(19_650_218);
        let mut i = 1usize;
        let mut j = 0usize;
        let len = key.len();
        let mut k = N.max(len);
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_664_525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                self.mt[0] = self.mt[N - 1];
                i = 1;
            }
            if j >= len {
                j = 0;
            }
            k -= 1;
        }
        k = N - 1;
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_566_083_941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                self.mt[0] = self.mt[N - 1];
                i = 1;
            }
            k -= 1;
        }
        self.mt[0] = 0x8000_0000;
    }

    pub fn genrand_uint32(&mut self) -> u32 {
        if self.mti >= N {
            for kk in 0..N {
                let y = (self.mt[kk] & UPPER_MASK) | (self.mt[(kk + 1) % N] & LOWER_MASK);
                let mag = if y & 1 == 1 { MATRIX_A } else { 0 };
                self.mt[kk] = self.mt[(kk + M) % N] ^ (y >> 1) ^ mag;
            }
            self.mti = 0;
        }
        let mut y = self.mt[self.mti];
        self.mti += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    /// `random.getrandbits(k)` for `k <= 64`.
    pub fn getrandbits(&mut self, k: u32) -> u64 {
        if k == 0 {
            return 0;
        }
        if k <= 32 {
            return (self.genrand_uint32() >> (32 - k)) as u64;
        }
        assert!(k <= 64, "getrandbits > 64 bits not needed");
        // CPython fills 32-bit words little-endian; the last word is shifted.
        let mut out = 0u64;
        let mut remaining = k;
        let mut shift = 0;
        while remaining > 0 {
            let mut r = self.genrand_uint32() as u64;
            if remaining < 32 {
                r >>= 32 - remaining;
            }
            out |= r << shift;
            shift += 32;
            remaining = remaining.saturating_sub(32);
        }
        out
    }

    /// `random._randbelow(n)` (the getrandbits variant), `n >= 1`.
    pub fn randbelow(&mut self, n: u64) -> u64 {
        if n == 0 {
            return 0;
        }
        let k = 64 - n.leading_zeros();
        let mut r = self.getrandbits(k);
        while r >= n {
            r = self.getrandbits(k);
        }
        r
    }

    /// `random.randrange(stop)`.
    pub fn randrange(&mut self, stop: u64) -> u64 {
        assert!(stop > 0, "empty range for randrange()");
        self.randbelow(stop)
    }

    /// `random.sample(population, k)` returning the chosen elements.
    pub fn sample<T: Copy>(&mut self, population: &[T], k: usize) -> Vec<T> {
        let n = population.len();
        assert!(k <= n, "Sample larger than population");
        let mut result = Vec::with_capacity(k);
        let mut setsize = 21usize;
        if k > 5 {
            // 4 ** ceil(log(3k, 4)), computed as CPython does with floats.
            let e = ((k as f64 * 3.0).ln() / 4f64.ln()).ceil() as u32;
            setsize += 4usize.pow(e);
        }
        if n <= setsize {
            let mut pool: Vec<T> = population.to_vec();
            for i in 0..k {
                let j = self.randbelow((n - i) as u64) as usize;
                result.push(pool[j]);
                pool[j] = pool[n - i - 1];
            }
        } else {
            let mut selected = std::collections::HashSet::new();
            for _ in 0..k {
                let mut j = self.randbelow(n as u64) as usize;
                while selected.contains(&j) {
                    j = self.randbelow(n as u64) as usize;
                }
                selected.insert(j);
                result.push(population[j]);
            }
        }
        result
    }

    /// `random.shuffle(x)`.
    pub fn shuffle<T>(&mut self, x: &mut [T]) {
        for i in (1..x.len()).rev() {
            let j = self.randbelow(i as u64 + 1) as usize;
            x.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_mt_outputs_for_seed_zero() {
        // python3 -c "import random; r=random.Random(0); print([r.getrandbits(32) for _ in range(3)])"
        let mut r = PyRandom::new(0);
        let got: Vec<u64> = (0..3).map(|_| r.getrandbits(32)).collect();
        assert_eq!(got, vec![3626764237, 1654615998, 3255389356]);
    }
}
