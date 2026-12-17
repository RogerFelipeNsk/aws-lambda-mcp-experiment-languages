//! `price_simulation` (contrato 4.5): splitmix64 e aritmética inteira `u64` com wrap.

use crate::error::DomainError;

pub const DEFAULT_ITERATIONS: u64 = 100_000;
pub const MAX_ITERATIONS: u64 = 5_000_000;
pub const DEFAULT_SEED: u64 = 42;
pub const MAX_SEED: u64 = 9_007_199_254_740_991; // 2^53 - 1

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimulationParams {
    pub iterations: u64,
    pub seed: u64,
}

impl SimulationParams {
    pub fn parse(iterations: Option<i64>, seed: Option<i64>) -> Result<Self, DomainError> {
        let iterations = iterations.unwrap_or(DEFAULT_ITERATIONS as i64);
        if iterations < 1 || iterations as u64 > MAX_ITERATIONS {
            return Err(DomainError::invalid(format!(
                "iterations must be between 1 and {MAX_ITERATIONS}"
            )));
        }
        let seed = seed.unwrap_or(DEFAULT_SEED as i64);
        if seed < 0 || seed as u64 > MAX_SEED {
            return Err(DomainError::invalid(format!(
                "seed must be between 0 and {MAX_SEED}"
            )));
        }
        Ok(Self {
            iterations: iterations as u64,
            seed: seed as u64,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationResult {
    pub iterations: u64,
    pub seed: u64,
    pub total_revenue_cents: u64,
    pub mean_revenue_cents: u64,
    pub min_revenue_cents: u64,
    pub max_revenue_cents: u64,
    /// 16 dígitos hex minúsculos
    pub checksum: String,
}

struct SplitMix64(u64);

impl SplitMix64 {
    #[inline]
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// CPU pura. `price_cents` precisa ser >= 0 (vem do catálogo).
pub fn simulate(price_cents: u64, p: SimulationParams) -> SimulationResult {
    let mut rng = SplitMix64(p.seed);
    let (mut total, mut min, mut max, mut checksum) = (0u64, u64::MAX, 0u64, 0u64);
    for _ in 0..p.iterations {
        let r = rng.next();
        let discount_bps = r % 3001;
        let units = ((r >> 32) % 100) + 1;
        let unit_price = price_cents.wrapping_mul(10_000 - discount_bps) / 10_000;
        let revenue = unit_price.wrapping_mul(units);
        total = total.wrapping_add(revenue);
        min = min.min(revenue);
        max = max.max(revenue);
        checksum ^= r;
    }
    SimulationResult {
        iterations: p.iterations,
        seed: p.seed,
        total_revenue_cents: total,
        mean_revenue_cents: total / p.iterations,
        min_revenue_cents: min,
        max_revenue_cents: max,
        checksum: format!("{checksum:016x}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(price: u64, it: i64, seed: i64) -> SimulationResult {
        simulate(
            price,
            SimulationParams::parse(Some(it), Some(seed)).unwrap(),
        )
    }

    #[test]
    fn golden_1() {
        let r = run(10_000, 1, 0);
        assert_eq!(
            (
                r.total_revenue_cents,
                r.mean_revenue_cents,
                r.min_revenue_cents,
                r.max_revenue_cents
            ),
            (257_958, 257_958, 257_958, 257_958)
        );
        assert_eq!(r.checksum, "e220a8397b1dcdaf");
    }

    #[test]
    fn golden_2() {
        let r = run(10_000, 10, 42);
        assert_eq!(
            (
                r.total_revenue_cents,
                r.mean_revenue_cents,
                r.min_revenue_cents,
                r.max_revenue_cents
            ),
            (4_521_836, 452_183, 25_698, 951_936)
        );
        assert_eq!(r.checksum, "6fc003a061eb5326");
    }

    #[test]
    fn golden_3_p0001() {
        let r = run(22_290, 100_000, 42);
        assert_eq!(
            (
                r.total_revenue_cents,
                r.mean_revenue_cents,
                r.min_revenue_cents,
                r.max_revenue_cents
            ),
            (95_750_959_896, 957_509, 15_603, 2_228_700)
        );
        assert_eq!(r.checksum, "7aa70686f7b287ae");
        assert_eq!((r.iterations, r.seed), (100_000, 42));
    }

    #[test]
    fn validation() {
        assert!(SimulationParams::parse(Some(0), None).is_err());
        assert!(SimulationParams::parse(Some(5_000_001), None).is_err());
        assert!(SimulationParams::parse(Some(5_000_000), None).is_ok());
        assert!(SimulationParams::parse(None, Some(-1)).is_err());
        assert!(SimulationParams::parse(None, Some(9_007_199_254_740_992)).is_err());
        assert!(SimulationParams::parse(None, Some(9_007_199_254_740_991)).is_ok());
        assert_eq!(
            SimulationParams::parse(None, None).unwrap(),
            SimulationParams {
                iterations: 100_000,
                seed: 42
            }
        );
    }
}
