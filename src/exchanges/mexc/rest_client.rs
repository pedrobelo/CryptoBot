mod api_get_account_info;
mod api_get_exchange_information;
pub mod api_get_fills;
mod api_get_symbol_commission;
mod api_is_order_complete;
mod api_place_order;
mod common;
#[cfg(test)]
mod test_utils;

use crate::exchanges::mexc::rest_client::api_get_fills::TradeFill;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::types::funds::Funds;
use crate::types::pair_definition::{TradingConstraints, TradingFees};
use crate::types::trading_pair::TradingPair;
use rust_decimal::Decimal;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
use mockall::mock;

pub trait MexcRestClient: Clone + Send + Sync {
    async fn get_account_information(&self) -> anyhow::Result<HashMap<String, Funds>>;
    async fn get_exchange_information(
        &self,
    ) -> anyhow::Result<HashSet<(String, TradingPair, TradingConstraints)>>;
    async fn get_fills(&self, symbol: &str, order_id: &str) -> anyhow::Result<Vec<TradeFill>>;
    async fn query_symbol_commissions(
        &self,
        symbols: &[String],
    ) -> anyhow::Result<HashMap<String, TradingFees>>;
    async fn is_order_complete(&self, symbol: &str, order_id: &str) -> anyhow::Result<bool>;
    async fn place_order(
        &self,
        symbol: &str,
        quantity: Decimal,
        client_order_id: &str,
    ) -> anyhow::Result<String>;
}

#[derive(Clone)]
pub struct RestClient<T: HttpTransport> {
    pub(super) api_key: String,
    pub(super) secret_key: String,
    pub(super) transport: T,
}

impl<T: HttpTransport> RestClient<T> {
    pub fn new(api_key: String, secret_key: String, transport: T) -> Self {
        Self {
            api_key,
            secret_key,
            transport,
        }
    }
}

impl<T: HttpTransport + Clone + Send + Sync> MexcRestClient for RestClient<T> {
    async fn get_account_information(&self) -> anyhow::Result<HashMap<String, Funds>> {
        self.get_account_information().await
    }
    async fn get_exchange_information(
        &self,
    ) -> anyhow::Result<HashSet<(String, TradingPair, TradingConstraints)>> {
        self.get_exchange_information().await
    }
    async fn get_fills(&self, symbol: &str, order_id: &str) -> anyhow::Result<Vec<TradeFill>> {
        self.get_fills(symbol, order_id).await
    }
    async fn query_symbol_commissions(
        &self,
        symbols: &[String],
    ) -> anyhow::Result<HashMap<String, TradingFees>> {
        self.query_symbol_commissions(symbols).await
    }
    async fn is_order_complete(&self, symbol: &str, order_id: &str) -> anyhow::Result<bool> {
        self.is_order_complete(symbol, order_id).await
    }
    async fn place_order(
        &self,
        symbol: &str,
        quantity: Decimal,
        client_order_id: &str,
    ) -> anyhow::Result<String> {
        self.place_order(symbol, quantity, client_order_id).await
    }
}

#[cfg(test)]
mock! {
    pub MexcRestClient {}

    impl Clone for MexcRestClient {
        fn clone(&self) -> Self;
    }
    impl MexcRestClient for MexcRestClient {
        async fn get_account_information(&self) -> anyhow::Result<HashMap<String, Funds>>;
        async fn get_exchange_information(&self) -> anyhow::Result<HashSet<(String, TradingPair, TradingConstraints)>>;
        async fn get_fills(&self, symbol: &str, order_id: &str) -> anyhow::Result<Vec<TradeFill>>;
        async fn query_symbol_commissions(&self, symbols: &[String]) -> anyhow::Result<HashMap<String, TradingFees>>;
        async fn is_order_complete(&self, symbol: &str, order_id: &str) -> anyhow::Result<bool>;
        async fn place_order(&self, symbol: &str, quantity: Decimal, client_order_id: &str) -> anyhow::Result<String>;
    }
}
