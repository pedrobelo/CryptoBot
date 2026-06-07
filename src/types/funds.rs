use rust_decimal::Decimal;

#[derive(Debug, PartialEq)]
pub struct Funds {
    pub free: Decimal,
    pub locked: Decimal,
}
