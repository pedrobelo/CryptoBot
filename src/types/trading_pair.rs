use derive_more::Display;

#[derive(Clone, Debug, Display, Default, Eq, Hash, PartialEq)]
#[display("{base}/{quote}")]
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
