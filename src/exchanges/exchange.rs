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
    async fn get_funds(&self) -> Result<HashMap<String, Funds>>;
    fn get_pair_definition(&self, trading_pair: &TradingPair) -> Result<PairDefinition>;
    fn get_quote(&self, pair: &TradingPair) -> Result<TopOfBook>;
    async fn execute_order(&self, pair: &TradingPair, quantity: Decimal) -> Result<TradeBreakdown>;
}
