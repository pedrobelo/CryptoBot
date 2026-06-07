use crate::exchanges::types::top_of_book::TopOfBook;
use crate::types::funds::Funds;
use crate::types::pair_definition::PairDefinition;
use crate::types::trade::TradeBreakdown;
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
#[cfg(test)]
use mockall::automock;
use rust_decimal::Decimal;
use std::collections::HashMap;

#[cfg_attr(test, automock)]
pub trait Exchange {
    fn new(trading_pairs: Vec<TradingPair>) -> Self;
    fn get_quote(&self, pair: &TradingPair) -> Result<TopOfBook>;
    async fn execute_order(&self, pair: &TradingPair, quantity: Decimal) -> Result<TradeBreakdown>;
    async fn get_pair_definitions(&self) -> HashMap<TradingPair, PairDefinition>;
    async fn get_funds(&self) -> HashMap<String, Funds>;
}
