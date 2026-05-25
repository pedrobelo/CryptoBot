use crate::exchanges::types::top_of_book::TopOfBookSnapshot;
use crate::exchanges::types::TradingPair;
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;

pub fn test_create_pair(base: &str, quote: &str) -> TradingPair {
    TradingPair::new(base.into(), quote.into())
}

pub fn test_create_tob_snapshot(offset: u8) -> TopOfBookSnapshot {
    let offset = Decimal::from_u8(offset).unwrap();
    TopOfBookSnapshot {
        bid_price: Decimal::from_f32(1.0).unwrap() + offset,
        bid_size: Decimal::from_f32(2.0).unwrap() + offset,
        ask_price: Decimal::from_f32(3.0).unwrap() + offset,
        ask_size: Decimal::from_f32(4.0).unwrap() + offset,
    }
}
