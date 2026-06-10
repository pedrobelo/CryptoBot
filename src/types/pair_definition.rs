use rust_decimal::Decimal;

#[derive(Debug, PartialEq)]
pub struct TradingFees {
    pub taker_fee: Decimal,
}

#[derive(Debug, PartialEq, Clone, Eq, Hash)]
pub struct TradingConstraints {
    pub base_min_size: Decimal,
    pub quote_min_size: Decimal,
    pub base_increment: Decimal,
    pub quote_increment: Decimal,
}

#[derive(Debug)]
pub struct PairDefinition {
    pub fees: TradingFees,
    pub constraints: TradingConstraints,
}
