use crate::exchanges::types::{OrderLevel, TopOfBook, TradingPair};
use dashmap::DashMap;

pub fn test_create_pair(base: &str, quote: &str) -> TradingPair {
    TradingPair::new(base.into(), quote.into())
}

pub fn test_create_tob_entry(offset: u8) -> TopOfBook {
    let offset = offset as f64;
    TopOfBook {
        best_bid: OrderLevel {
            price: 1.0 + offset,
            quantity: 2.0 + offset,
        },
        best_ask: OrderLevel {
            price: 3.0 + offset,
            quantity: 4.0 + offset,
        },
    }
}

pub fn test_create_tob(entries: Vec<(TradingPair, TopOfBook)>) -> DashMap<TradingPair, TopOfBook> {
    let tob = DashMap::new();
    entries.into_iter().for_each(|(pair, entry)| {
        tob.insert(pair, entry);
    });

    tob
}

pub fn assert_tobs_are_equal(
    actual: &DashMap<TradingPair, TopOfBook>,
    expected: &DashMap<TradingPair, TopOfBook>,
) {
    assert_eq!(actual.len(), expected.len(), "Maps have different sizes");
    for entry in actual.iter() {
        assert_eq!(
            expected.get(entry.key()).as_deref(),
            Some(entry.value()),
            "Mismatch for key {:?}",
            entry.key()
        );
    }
}
