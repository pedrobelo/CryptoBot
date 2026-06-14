use rust_decimal::Decimal;

#[derive(Clone, Debug, PartialEq)]
pub struct Funds {
    pub free: Decimal,
    pub locked: Decimal,
}
