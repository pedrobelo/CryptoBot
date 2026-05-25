use rust_decimal::Decimal;
use std::fmt;

pub mod atomic_decimal;
pub mod top_of_book;
pub mod top_of_books;

#[derive(Debug)]
pub struct OrderResult {
    pub base_qty: f64,
    pub quote_qty: f64,
    pub fee: f64,
    pub fee_currency: String,
}

pub struct Fill {
    pub price: f64,
    pub qty: f64,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Default, Eq, Hash, PartialEq)]
pub struct TradingPair {
    pub base: String,
    pub quote: String,
}

impl TradingPair {
    pub fn new(base: &str, quote: &str) -> TradingPair {
        TradingPair {
            base: base.into(),
            quote: quote.into(),
        }
    }
}

impl fmt::Display for TradingPair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} / {}", self.base, self.quote)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OrderLevel {
    pub price: Decimal,
    pub quantity: Decimal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TopOfBook {
    pub best_bid: OrderLevel,
    pub best_ask: OrderLevel,
}

pub struct SymbolDefinition {
    pub base_min_quantity: f64,
    pub quote_min_quantity: f64,

    pub base_decimal_places: u16,
    pub quote_decimal_places: u16,
}
