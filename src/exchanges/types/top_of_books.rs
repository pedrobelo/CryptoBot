use crate::exchanges::types::top_of_book::{
    create_top_of_book, AtomicTopOfBookError, TopOfBook, TopOfBookReader, TopOfBookWriter,
};
use crate::exchanges::types::top_of_books::TopOfBooksError::UnrecognizedTradingPair;
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
use std::collections::{HashMap, HashSet};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TopOfBooksError {
    #[error("atomicity error: {0}")]
    AtomicityError(AtomicTopOfBookError),
    #[error("unrecognized trading pair: {0}")]
    UnrecognizedTradingPair(TradingPair),
}

pub fn create_top_of_books(
    trading_pairs: &HashSet<TradingPair>,
) -> (TopOfBooksWriter, TopOfBooksReader) {
    let books: HashMap<TradingPair, (TopOfBookWriter, TopOfBookReader)> = trading_pairs
        .iter()
        .map(|pair| (pair.clone(), create_top_of_book()))
        .collect();

    let (writers, readers) = books
        .into_iter()
        .map(|(pair, (writer, reader))| ((pair.clone(), writer), (pair, reader)))
        .unzip();

    (
        TopOfBooksWriter {
            top_of_book_writers: writers,
        },
        TopOfBooksReader {
            top_of_book_readers: readers,
        },
    )
}

pub struct TopOfBooksWriter {
    top_of_book_writers: HashMap<TradingPair, TopOfBookWriter>,
}

pub struct TopOfBooksReader {
    top_of_book_readers: HashMap<TradingPair, TopOfBookReader>,
}

impl TopOfBooksWriter {
    pub fn write(
        &self,
        trading_pair: &TradingPair,
        snapshot: TopOfBook,
    ) -> Result<(), TopOfBooksError> {
        self.top_of_book_writers
            .get(trading_pair)
            .ok_or_else(|| UnrecognizedTradingPair(trading_pair.clone()))?
            .write(snapshot);
        Ok(())
    }

    pub fn clean(&self) {
        self.top_of_book_writers.values().for_each(|v| v.clean());
    }
}

impl TopOfBooksReader {
    pub fn read(&self, trading_pair: &TradingPair) -> Result<TopOfBook, TopOfBooksError> {
        let snapshot = self
            .top_of_book_readers
            .get(trading_pair)
            .ok_or_else(|| UnrecognizedTradingPair(trading_pair.clone()))?
            .get_snapshot()
            .map_err(|err| TopOfBooksError::AtomicityError(err))?;
        Ok(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::types::top_of_book::PriceLevel;

    // ── writer tests ──────────────────────────────────────────────────────────

    #[test]
    fn write_then_read_reflects_written_values() {
        let (writer, reader) = make_books(&[btc_usd()]);
        writer
            .write(&btc_usd(), snap("100", "1", "101", "2"))
            .unwrap();

        assert_eq!(
            reader.read(&btc_usd()).unwrap(),
            snap("100", "1", "101", "2")
        );
    }

    #[test]
    fn write_unknown_pair_returns_error() {
        let (writer, _reader) = make_books(&[btc_usd()]);
        let result = writer.write(&eth_usd(), snap("100", "1", "101", "2"));

        assert!(matches!(result, Err(UnrecognizedTradingPair(p)) if p == eth_usd()));
    }

    #[test]
    fn write_overwrites_previous_snapshot() {
        let (writer, reader) = make_books(&[btc_usd()]);
        writer
            .write(&btc_usd(), snap("100", "1", "101", "2"))
            .unwrap();
        writer
            .write(&btc_usd(), snap("200", "3", "201", "4"))
            .unwrap();

        assert_eq!(
            reader.read(&btc_usd()).unwrap(),
            snap("200", "3", "201", "4")
        );
    }

    #[test]
    fn clean_zeroes_out_all_pairs() {
        let (writer, reader) = make_books(&[btc_usd(), eth_usd()]);
        writer
            .write(&btc_usd(), snap("100", "1", "101", "2"))
            .unwrap();
        writer
            .write(&eth_usd(), snap("50", "5", "51", "6"))
            .unwrap();
        writer.clean();

        assert_eq!(reader.read(&btc_usd()).unwrap(), snap("0", "0", "0", "0"));
        assert_eq!(reader.read(&eth_usd()).unwrap(), snap("0", "0", "0", "0"));
    }

    // ── reader tests ──────────────────────────────────────────────────────────

    #[test]
    fn read_unknown_pair_returns_error() {
        let (_writer, reader) = make_books(&[btc_usd()]);
        let result = reader.read(&eth_usd());

        assert!(matches!(result, Err(UnrecognizedTradingPair(p)) if p == eth_usd()));
    }

    #[test]
    fn each_pair_is_independent() {
        let (writer, reader) = make_books(&[btc_usd(), eth_usd()]);
        writer
            .write(&btc_usd(), snap("100", "1", "101", "2"))
            .unwrap();
        writer
            .write(&eth_usd(), snap("50", "5", "51", "6"))
            .unwrap();

        assert_eq!(
            reader.read(&btc_usd()).unwrap(),
            snap("100", "1", "101", "2")
        );
        assert_eq!(reader.read(&eth_usd()).unwrap(), snap("50", "5", "51", "6"));
    }

    #[test]
    fn unwritten_pair_reads_as_zeroes() {
        let (_writer, reader) = make_books(&[btc_usd()]);

        assert_eq!(reader.read(&btc_usd()).unwrap(), snap("0", "0", "0", "0"));
    }

    // ── helpers ───────────────────────────────────────────────────────────────

    fn make_books(pairs: &[TradingPair]) -> (TopOfBooksWriter, TopOfBooksReader) {
        create_top_of_books(&pairs.iter().map(|pair| pair.clone()).collect())
    }

    fn snap(bid_price: &str, bid_size: &str, ask_price: &str, ask_size: &str) -> TopOfBook {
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

    fn btc_usd() -> TradingPair {
        TradingPair::new("BTC", "USD")
    }
    fn eth_usd() -> TradingPair {
        TradingPair::new("ETH", "USD")
    }

    fn dec(s: &str) -> rust_decimal::Decimal {
        use std::str::FromStr;
        rust_decimal::Decimal::from_str(s).unwrap()
    }
}
