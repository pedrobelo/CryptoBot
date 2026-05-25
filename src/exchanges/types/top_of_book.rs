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

struct AtomicTopOfBook {
    seq: AtomicU64,
    bid_price: AtomicDecimal,
    bid_size: AtomicDecimal,
    ask_price: AtomicDecimal,
    ask_size: AtomicDecimal,
}

impl AtomicTopOfBook {
    fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            bid_price: AtomicDecimal::default(),
            bid_size: AtomicDecimal::default(),
            ask_price: AtomicDecimal::default(),
            ask_size: AtomicDecimal::default(),
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct TopOfBookSnapshot {
    pub bid_price: Decimal,
    pub bid_size: Decimal,
    pub ask_price: Decimal,
    pub ask_size: Decimal,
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
    pub fn write(&self, snapshot: TopOfBookSnapshot) {
        self.write_with_seq_lock(
            snapshot.bid_price,
            snapshot.bid_size,
            snapshot.ask_price,
            snapshot.ask_size,
        );
    }

    pub fn clean(&self) {
        self.write_with_seq_lock(Decimal::ZERO, Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
    }

    fn write_with_seq_lock(
        &self,
        bid_price: Decimal,
        bid_size: Decimal,
        ask_price: Decimal,
        ask_size: Decimal,
    ) {
        self.inner.seq.fetch_add(1, Ordering::Release); // start (even → odd)
        self.inner.bid_price.update(bid_price, Ordering::Relaxed);
        self.inner.bid_size.update(bid_size, Ordering::Relaxed);
        self.inner.ask_price.update(ask_price, Ordering::Relaxed);
        self.inner.ask_size.update(ask_size, Ordering::Relaxed);
        self.inner.seq.fetch_add(1, Ordering::Release); // publish (odd → even)
    }
}

impl TopOfBookReader {
    pub fn get_snapshot(&self) -> Result<TopOfBookSnapshot, AtomicTopOfBookError> {
        let s1 = self.inner.seq.load(Ordering::Acquire);
        if s1 % 2 != 0 {
            return Err(AtomicTopOfBookError::WriteInProgress);
        }

        let snapshot = TopOfBookSnapshot {
            bid_price: self.inner.bid_price.to_non_atomic(), // relaxed
            bid_size: self.inner.bid_size.to_non_atomic(),   // relaxed
            ask_price: self.inner.ask_price.to_non_atomic(), // relaxed
            ask_size: self.inner.ask_size.to_non_atomic(),   // relaxed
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

    fn write(writer: &TopOfBookWriter, bp: &str, bs: &str, ap: &str, ask: &str) {
        writer.write(TopOfBookSnapshot {
            bid_price: dec(bp),
            bid_size: dec(bs),
            ask_price: dec(ap),
            ask_size: dec(ask),
        });
    }

    fn snapshot(bp: &str, bs: &str, ap: &str, ask: &str) -> TopOfBookSnapshot {
        TopOfBookSnapshot {
            bid_price: dec(bp),
            bid_size: dec(bs),
            ask_price: dec(ap),
            ask_size: dec(ask),
        }
    }

    fn dec(s: &str) -> Decimal {
        use std::str::FromStr;
        Decimal::from_str(s).unwrap()
    }
}
