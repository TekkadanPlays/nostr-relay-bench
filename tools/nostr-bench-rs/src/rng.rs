/// Deterministic SplitMix64 PRNG and Zipfian sampler.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn for_item(seed: u64, item: u64, stream: u64) -> Self {
        let mixed = splitmix64(
            seed ^ splitmix64(item.wrapping_add(0xD1B5_4A32_D192_ED03))
                ^ splitmix64(stream.wrapping_mul(0x94D0_49BB_1331_11EB)),
        );
        Self { state: mixed }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        splitmix64(self.state)
    }

    #[inline]
    pub fn below(&mut self, bound: u64) -> u64 {
        if bound <= 1 {
            return 0;
        }
        self.next_u64() % bound
    }

    #[inline]
    pub fn chance(&mut self, num: u64, den: u64) -> bool {
        self.below(den) < num
    }

    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        // 53-bit uniform double in [0, 1)
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.below((i + 1) as u64) as usize;
            slice.swap(i, j);
        }
    }
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Exact inverse-CDF Zipfian sampler on `0..n` with exponent `s`.
#[derive(Clone, Debug)]
pub struct Zipf {
    cdf: Vec<f64>,
}

impl Zipf {
    pub fn new(n: usize, s: f64) -> Self {
        let n = n.max(1);
        let mut weights = Vec::with_capacity(n);
        let mut total = 0.0f64;
        for k in 1..=n {
            let w = 1.0 / (k as f64).powf(s);
            total += w;
            weights.push(total);
        }
        for w in &mut weights {
            *w /= total;
        }
        Self { cdf: weights }
    }

    pub fn sample(&self, rng: &mut Rng) -> usize {
        if self.cdf.len() <= 1 {
            return 0;
        }
        let u = rng.next_f64();
        let idx = self.cdf.partition_point(|&c| c < u);
        idx.min(self.cdf.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zipf_is_head_heavy_and_deterministic() {
        let z = Zipf::new(100, 1.05);
        let mut r1 = Rng::for_item(42, 7, 3);
        let mut r2 = Rng::for_item(42, 7, 3);
        let mut top10 = 0usize;
        for _ in 0..500 {
            let a = z.sample(&mut r1);
            let b = z.sample(&mut r2);
            assert_eq!(a, b);
            if a < 10 {
                top10 += 1;
            }
        }
        assert!(top10 > 200, "expected head-heavy Zipf sample, got {top10}");
    }
}
