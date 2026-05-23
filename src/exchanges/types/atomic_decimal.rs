use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

#[derive(Default)]
pub struct AtomicDecimal {
    pub mantissa: AtomicI64,
    pub scale: AtomicU32,
}

impl AtomicDecimal {
    pub fn new(decimal: Decimal, ordering: Ordering) -> Self {
        let ad = Self::default();
        ad.update(decimal, ordering);
        ad
    }

    pub fn to_non_atomic(&self) -> Decimal {
        Decimal::new(
            self.mantissa.load(Ordering::Relaxed),
            self.scale.load(Ordering::Relaxed),
        )
    }

    pub fn update(&self, decimal: Decimal, ordering: Ordering) {
        self.mantissa
            .store(decimal.mantissa().to_i64().unwrap(), ordering);
        self.scale
            .store(decimal.scale().to_u32().unwrap(), ordering);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use std::sync::Arc;
    use std::thread;

    // --- Default / construction ---

    #[test]
    fn default_is_zero() {
        let ad = AtomicDecimal::default();
        assert_eq!(ad.to_non_atomic(), Decimal::ZERO);
    }

    #[test]
    fn default_mantissa_and_scale_are_zero() {
        let ad = AtomicDecimal::default();
        assert_eq!(ad.mantissa.load(Ordering::Relaxed), 0);
        assert_eq!(ad.scale.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn new_sets_initial_value() {
        let ad = AtomicDecimal::new(dec!(3.14), Ordering::Relaxed);
        assert_eq!(ad.to_non_atomic(), dec!(3.14));
    }

    #[test]
    fn new_with_seqcst_ordering() {
        let ad = AtomicDecimal::new(dec!(1.23), Ordering::SeqCst);
        assert_eq!(ad.to_non_atomic(), dec!(1.23));
    }

    #[test]
    fn new_with_negative_value() {
        let ad = AtomicDecimal::new(dec!(-7.5), Ordering::Relaxed);
        assert_eq!(ad.to_non_atomic(), dec!(-7.5));
    }

    #[test]
    fn new_with_zero() {
        let ad = AtomicDecimal::new(Decimal::ZERO, Ordering::Relaxed);
        assert_eq!(ad.to_non_atomic(), Decimal::ZERO);
    }

    // --- to_non_atomic round-trips ---

    #[test]
    fn round_trip_positive_integer() {
        assert_eq!(
            AtomicDecimal::new(dec!(42), Ordering::Relaxed).to_non_atomic(),
            dec!(42)
        );
    }

    #[test]
    fn round_trip_negative_integer() {
        assert_eq!(
            AtomicDecimal::new(dec!(-99), Ordering::Relaxed).to_non_atomic(),
            dec!(-99)
        );
    }

    #[test]
    fn round_trip_positive_decimal() {
        assert_eq!(
            AtomicDecimal::new(dec!(3.14159), Ordering::Relaxed).to_non_atomic(),
            dec!(3.14159)
        );
    }

    #[test]
    fn round_trip_negative_decimal() {
        assert_eq!(
            AtomicDecimal::new(dec!(-1.005), Ordering::Relaxed).to_non_atomic(),
            dec!(-1.005)
        );
    }

    #[test]
    fn round_trip_zero() {
        assert_eq!(
            AtomicDecimal::new(Decimal::ZERO, Ordering::Relaxed).to_non_atomic(),
            Decimal::ZERO
        );
    }

    #[test]
    fn round_trip_one() {
        assert_eq!(
            AtomicDecimal::new(Decimal::ONE, Ordering::Relaxed).to_non_atomic(),
            Decimal::ONE
        );
    }

    #[test]
    fn round_trip_negative_one() {
        assert_eq!(
            AtomicDecimal::new(Decimal::NEGATIVE_ONE, Ordering::Relaxed).to_non_atomic(),
            Decimal::NEGATIVE_ONE
        );
    }

    #[test]
    fn round_trip_large_value() {
        assert_eq!(
            AtomicDecimal::new(dec!(999999999999.99), Ordering::Relaxed).to_non_atomic(),
            dec!(999999999999.99)
        );
    }

    #[test]
    fn round_trip_small_fractional() {
        assert_eq!(
            AtomicDecimal::new(dec!(0.000001), Ordering::Relaxed).to_non_atomic(),
            dec!(0.000001)
        );
    }

    // --- update overwrites previous value ---

    #[test]
    fn update_overwrites_previous() {
        let ad = AtomicDecimal::new(dec!(1.23), Ordering::Relaxed);
        ad.update(dec!(9.99), Ordering::Relaxed);
        assert_eq!(ad.to_non_atomic(), dec!(9.99));
    }

    #[test]
    fn update_to_zero_clears_value() {
        let ad = AtomicDecimal::new(dec!(123.456), Ordering::Relaxed);
        ad.update(Decimal::ZERO, Ordering::Relaxed);
        assert_eq!(ad.to_non_atomic(), Decimal::ZERO);
    }

    // --- Ordering variants ---

    #[test]
    fn update_with_seqcst_ordering() {
        let ad = AtomicDecimal::new(dec!(7.77), Ordering::SeqCst);
        ad.update(dec!(8.88), Ordering::SeqCst);
        assert_eq!(ad.to_non_atomic(), dec!(8.88));
    }

    #[test]
    fn update_with_release_ordering() {
        let ad = AtomicDecimal::new(dec!(5.55), Ordering::Release);
        ad.update(dec!(6.66), Ordering::Release);
        assert_eq!(ad.to_non_atomic(), dec!(6.66));
    }

    // --- Concurrency ---

    #[test]
    fn concurrent_updates_do_not_panic() {
        let ad = Arc::new(AtomicDecimal::new(Decimal::ZERO, Ordering::SeqCst));
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let ad = Arc::clone(&ad);
                thread::spawn(move || {
                    let value = Decimal::new(i * 100 + 1, 2);
                    for _ in 0..100 {
                        ad.update(value, Ordering::SeqCst);
                    }
                })
            })
            .collect();

        for h in handles {
            h.join().expect("thread panicked");
        }

        let _ = ad.to_non_atomic();
    }

    #[test]
    fn concurrent_reads_while_writing() {
        let ad = Arc::new(AtomicDecimal::new(Decimal::ZERO, Ordering::SeqCst));
        let writer = {
            let ad = Arc::clone(&ad);
            thread::spawn(move || {
                for i in 0..500 {
                    ad.update(Decimal::new(i, 2), Ordering::SeqCst);
                }
            })
        };

        // Readers should never panic.
        let readers: Vec<_> = (0..4)
            .map(|_| {
                let ad = Arc::clone(&ad);
                thread::spawn(move || {
                    for _ in 0..500 {
                        let _ = ad.to_non_atomic();
                    }
                })
            })
            .collect();

        writer.join().expect("writer panicked");
        for r in readers {
            r.join().expect("reader panicked");
        }
    }
}
