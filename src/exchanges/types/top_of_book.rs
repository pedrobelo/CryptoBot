use crate::exchanges::types::atomic_decimal::AtomicDecimal;
use rust_decimal::Decimal;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AtomicTopOfBookError {
    #[error("write in progress")]
    WriteInProgress,
    #[error("snapshot was contended")]
    Contended,
}

#[derive(Default)]
struct AtomicPriceLevel {
    price: AtomicDecimal,
    size: AtomicDecimal,
}

struct AtomicTopOfBook {
    seq: AtomicU64,
    bid: AtomicPriceLevel,
    ask: AtomicPriceLevel,
}

impl AtomicTopOfBook {
    fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            bid: AtomicPriceLevel::default(),
            ask: AtomicPriceLevel::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PriceLevel {
    pub price: Decimal,
    pub size: Decimal,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct TopOfBook {
    pub bid: PriceLevel,
    pub ask: PriceLevel,
}

// Not cloneable as we can't have several writers
pub struct TopOfBookWriter {
    inner: Arc<AtomicTopOfBook>,
}

#[derive(Clone)]
pub struct TopOfBookReader {
    inner: Arc<AtomicTopOfBook>,
}

pub fn create_top_of_book() -> (TopOfBookWriter, TopOfBookReader) {
    let inner = Arc::new(AtomicTopOfBook::new());
    (
        TopOfBookWriter {
            inner: inner.clone(),
        },
        TopOfBookReader { inner },
    )
}

impl TopOfBookWriter {
    pub fn write(&self, tob: TopOfBook) {
        self.write_with_seq_lock(tob);
    }

    pub fn clean(&self) {
        self.write_with_seq_lock(TopOfBook::default());
    }

    fn write_with_seq_lock(&self, tob: TopOfBook) {
        self.inner.seq.fetch_add(1, Ordering::Release); // start (even → odd)
        self.inner
            .bid
            .price
            .update(tob.bid.price, Ordering::Relaxed);
        self.inner.bid.size.update(tob.bid.size, Ordering::Relaxed);
        self.inner
            .ask
            .price
            .update(tob.ask.price, Ordering::Relaxed);
        self.inner.ask.size.update(tob.ask.size, Ordering::Relaxed);
        self.inner.seq.fetch_add(1, Ordering::Release); // publish (odd → even)
    }
}

impl TopOfBookReader {
    pub fn get_snapshot(&self) -> Result<TopOfBook, AtomicTopOfBookError> {
        let s1 = self.inner.seq.load(Ordering::Acquire);
        if s1 % 2 != 0 {
            return Err(AtomicTopOfBookError::WriteInProgress);
        }

        let snapshot = TopOfBook {
            bid: PriceLevel {
                price: self.inner.bid.price.to_non_atomic(), // relaxed
                size: self.inner.bid.size.to_non_atomic(),   // relaxed
            },
            ask: PriceLevel {
                price: self.inner.ask.price.to_non_atomic(), // relaxed
                size: self.inner.ask.size.to_non_atomic(),   // relaxed
            },
        };

        let s2 = self.inner.seq.load(Ordering::Acquire);

        if s1 != s2 {
            return Err(AtomicTopOfBookError::Contended);
        }

        Ok(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn snapshot_reflects_written_values() {
        let (writer, reader) = make_tob();
        write(&writer, "100.5", "1.0", "100.6", "2.0");

        let snap = reader.get_snapshot().unwrap();
        assert_eq!(snap, snapshot("100.5", "1.0", "100.6", "2.0"));
    }

    #[test]
    fn snapshot_reflects_latest_write() {
        let (writer, reader) = make_tob();
        write(&writer, "100.5", "1.0", "100.6", "2.0");
        write(&writer, "200.0", "3.0", "200.1", "4.0");

        let snap = reader.get_snapshot().unwrap();
        assert_eq!(snap, snapshot("200.0", "3.0", "200.1", "4.0"));
    }

    #[test]
    fn snapshot_is_write_in_progress_during_write() {
        let (_, reader) = make_tob();
        reader.inner.seq.fetch_add(1, Ordering::Release);

        assert!(matches!(
            reader.get_snapshot(),
            Err(AtomicTopOfBookError::WriteInProgress)
        ));
    }

    #[test]
    fn multiple_readers_see_same_snapshot() {
        let (writer, reader) = make_tob();
        write(&writer, "100.5", "1.0", "100.6", "2.0");

        assert_eq!(
            reader.get_snapshot().unwrap(),
            reader.clone().get_snapshot().unwrap()
        );
    }

    #[test]
    fn concurrent_writes_never_produce_torn_snapshot() {
        let (writer, reader) = make_tob();
        write(&writer, "1.0", "1.0", "2.0", "1.0");

        let writer = Arc::new(writer);
        let writer_thread = {
            let writer = Arc::clone(&writer);
            thread::spawn(move || {
                for _ in 0..10_000 {
                    write(&writer, "10.0", "10.0", "20.0", "10.0");
                    write(&writer, "1.0", "1.0", "2.0", "1.0");
                }
            })
        };

        for _ in 0..10_000 {
            match reader.get_snapshot() {
                Err(AtomicTopOfBookError::WriteInProgress)
                | Err(AtomicTopOfBookError::Contended) => continue,
                Ok(snap) => {
                    let is_state_a = snap == snapshot("1.0", "1.0", "2.0", "1.0");
                    let is_state_b = snap == snapshot("10.0", "10.0", "20.0", "10.0");
                    assert!(is_state_a || is_state_b, "torn read: {snap:?}");
                }
            }
        }

        writer_thread.join().unwrap();
    }

    #[test]
    fn snapshot_returns_contended_when_write_occurs_during_read() {
        let (writer, reader) = make_tob();
        write(&writer, "1.0", "1.0", "2.0", "1.0");

        let writer = Arc::new(writer);
        let writer_clone = Arc::clone(&writer);

        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);

        let writer_thread = thread::spawn(move || {
            while !stop_clone.load(Ordering::Relaxed) {
                write(&writer_clone, "10.0", "10.0", "20.0", "10.0");
                write(&writer_clone, "1.0", "1.0", "2.0", "1.0");
            }
        });

        let contended_seen = (0..100_000)
            .any(|_| matches!(reader.get_snapshot(), Err(AtomicTopOfBookError::Contended)));

        stop.store(true, Ordering::Relaxed);
        writer_thread.join().unwrap();

        assert!(contended_seen, "Contended error was never observed");
    }

    // ── helpers ───────────────────────────────────────────────────────────────

    fn make_tob() -> (TopOfBookWriter, TopOfBookReader) {
        create_top_of_book()
    }

    fn write(
        writer: &TopOfBookWriter,
        bid_price: &str,
        bid_size: &str,
        ask_price: &str,
        ask_size: &str,
    ) {
        writer.write(snapshot(bid_price, bid_size, ask_price, ask_size));
    }

    fn snapshot(bid_price: &str, bid_size: &str, ask_price: &str, ask_size: &str) -> TopOfBook {
        TopOfBook {
            bid: PriceLevel {
                price: dec(bid_price),
                size: dec(bid_size),
            },
            ask: PriceLevel {
                price: dec(ask_price),
                size: dec(ask_size),
            },
        }
    }

    fn dec(s: &str) -> Decimal {
        use std::str::FromStr;
        Decimal::from_str(s).unwrap()
    }
}
