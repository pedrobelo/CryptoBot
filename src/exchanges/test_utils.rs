use crate::exchanges::types::top_of_book::{PriceLevel, TopOfBook};
use crate::types::trading_pair::TradingPair;
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;

pub fn test_create_pair(base: &str, quote: &str) -> TradingPair {
    TradingPair::new(base.into(), quote.into())
}

pub fn test_create_tob_snapshot(offset: u8) -> TopOfBook {
    let offset = Decimal::from_u8(offset).unwrap();
    TopOfBook {
        bid: PriceLevel {
            price: Decimal::from_f32(1.0).unwrap() + offset,
            size: Decimal::from_f32(2.0).unwrap() + offset,
        },
        ask: PriceLevel {
            price: Decimal::from_f32(3.0).unwrap() + offset,
            size: Decimal::from_f32(4.0).unwrap() + offset,
        },
    }
}
