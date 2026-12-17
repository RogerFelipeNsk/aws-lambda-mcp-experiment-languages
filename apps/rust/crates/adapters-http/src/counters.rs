//! Contadores de instrumentação do processo: o único estado mutável global permitido.

use std::sync::atomic::{AtomicI64, Ordering};

pub struct Counters {
    pub boot_id: String,
    in_flight: AtomicI64,
    peak: AtomicI64,
}

impl Counters {
    pub fn new(boot_id: String) -> Self {
        Self {
            boot_id,
            in_flight: AtomicI64::new(0),
            peak: AtomicI64::new(0),
        }
    }

    /// Entra uma request: devolve o in_flight incluindo ela e atualiza o pico.
    pub fn enter(&self) -> i64 {
        let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        now
    }

    pub fn leave(&self) {
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
    }

    pub fn in_flight(&self) -> i64 {
        self.in_flight.load(Ordering::SeqCst)
    }

    pub fn peak(&self) -> i64 {
        self.peak.load(Ordering::SeqCst)
    }
}

/// Guard RAII: decrementa ao sair, inclusive em erro ou panic (unwind).
pub struct InFlightGuard<'a> {
    counters: &'a Counters,
    pub at_start: i64,
}

impl<'a> InFlightGuard<'a> {
    pub fn enter(counters: &'a Counters) -> Self {
        let at_start = counters.enter();
        Self { counters, at_start }
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.counters.leave();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_counts_and_peaks() {
        let c = Counters::new("b".into());
        {
            let g1 = InFlightGuard::enter(&c);
            let g2 = InFlightGuard::enter(&c);
            assert_eq!((g1.at_start, g2.at_start), (1, 2));
            assert_eq!(c.in_flight(), 2);
        }
        assert_eq!(c.in_flight(), 0);
        assert_eq!(c.peak(), 2);
    }

    #[test]
    fn guard_releases_on_panic() {
        let c = Counters::new("b".into());
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _g = InFlightGuard::enter(&c);
            panic!("boom");
        }));
        assert!(r.is_err());
        assert_eq!(c.in_flight(), 0);
    }
}
