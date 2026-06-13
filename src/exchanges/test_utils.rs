use crate::exchanges::types::top_of_book::{PriceLevel, TopOfBook};
use crate::exchanges::utils::pairs_converter::PairsConverter;
use crate::types::pair_definition::{PairDefinition, TradingConstraints, TradingFees};
use crate::types::trading_pair::TradingPair;
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;
use std::collections::HashSet;

pub fn test_create_pairs_converter(trading_pairs: &HashSet<TradingPair>) -> PairsConverter {
    PairsConverter::new(
        trading_pairs
            .iter()
            .enumerate()
            .map(|(i, pair)| {
                let base = (i + 1) as u64;
                let symbol = format!("{}_{}", pair.base.to_uppercase(), pair.quote.to_uppercase());
                let definition = PairDefinition {
                    symbol,
                    fees: TradingFees {
                        taker_fee: Decimal::new((base * 10 + 1) as i64, 2),
                    },
                    constraints: TradingConstraints {
                        base_min_size: Decimal::new((base * 10 + 2) as i64, 2),
                        quote_min_size: Decimal::new((base * 10 + 3) as i64, 2),
                        base_increment: Decimal::new((base * 10 + 4) as i64, 2),
                        quote_increment: Decimal::new((base * 10 + 5) as i64, 2),
                    },
                };
                (pair.clone(), definition)
            })
            .collect(),
    )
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
