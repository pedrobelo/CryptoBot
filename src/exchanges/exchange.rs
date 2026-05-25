use crate::exchanges::types::top_of_book::TopOfBookSnapshot;
use crate::exchanges::types::{OrderResult, TradingPair};
use anyhow::Result;
#[cfg(test)]
use mockall::automock;
use rust_decimal::Decimal;

#[cfg_attr(test, automock)]
pub trait Exchange {
    fn new(trading_pairs: Vec<TradingPair>) -> Self;
    fn get_quote(&self, pair: &TradingPair) -> Result<TopOfBookSnapshot>;
    async fn execute_order(&self, pair: &TradingPair, quantity: Decimal) -> Result<OrderResult>;
}
