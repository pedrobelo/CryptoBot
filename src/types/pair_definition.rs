use rust_decimal::Decimal;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TradingFees {
    pub taker_fee: Decimal,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TradingConstraints {
    pub base_min_size: Decimal,
    pub quote_min_size: Decimal,
    pub base_increment: Decimal,
    pub quote_increment: Decimal,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct PairDefinition {
    pub symbol: String,
    pub fees: TradingFees,
    pub constraints: TradingConstraints,
}
