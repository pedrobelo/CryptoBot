use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::types::funds::Funds;
use crate::types::pair_definition::{TradingConstraints, TradingFees};
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
use rust_decimal::Decimal;
use std::collections::{HashMap, HashSet};

use crate::exchanges::kucoin::rest_client::api_get_order_by_id::KucoinOrderStatus;
#[cfg(test)]
use {mockall::mock, std::pin::Pin};

mod api_get_accounts;
mod api_get_fees;
pub(crate) mod api_get_order_by_id;
mod api_get_public_token;
mod api_get_symbols;
mod api_place_order;
mod common;
#[cfg(test)]
mod test_utils;

pub trait KucoinRestClient: Clone + Send + Sync {
    async fn get_all_symbols(&self) -> Result<HashSet<(String, TradingPair, TradingConstraints)>>;
    async fn get_fees(&self, symbols: &[String]) -> Result<HashMap<String, TradingFees>>;
    async fn get_accounts(&self) -> Result<HashMap<String, Funds>>;
    fn get_public_token(&self) -> impl Future<Output = Result<(String, String)>> + Send;
    async fn place_order(
        &self,
        symbol: &str,
        quantity: Decimal,
        client_order_id: &str,
    ) -> Result<String>;
    async fn get_order_by_id(
        &self,
        order_id: &str,
        trading_pair: &str,
    ) -> Result<KucoinOrderStatus>;
}

#[derive(Clone)]
pub struct RestClient<T: HttpTransport> {
    pub(super) api_key: String,
    pub(super) secret_key: String,
    pub(super) passphrase: String,
    pub(super) transport: T,
}

impl<T: HttpTransport> RestClient<T> {
    pub fn new(api_key: String, secret_key: String, passphrase: String, transport: T) -> Self {
        Self {
            api_key,
            secret_key,
            passphrase,
            transport,
        }
    }
}

impl<T: HttpTransport + Clone + Send + Sync> KucoinRestClient for RestClient<T> {
    async fn get_all_symbols(&self) -> Result<HashSet<(String, TradingPair, TradingConstraints)>> {
        self.get_all_symbols().await
    }
    async fn get_fees(&self, symbols: &[String]) -> Result<HashMap<String, TradingFees>> {
        self.get_fees(symbols).await
    }
    async fn get_accounts(&self) -> Result<HashMap<String, Funds>> {
        self.get_accounts().await
    }
    async fn get_public_token(&self) -> Result<(String, String)> {
        self.get_public_token().await
    }
    async fn place_order(
        &self,
        symbol: &str,
        quantity: Decimal,
        client_order_id: &str,
    ) -> Result<String> {
        self.place_order(symbol, quantity, client_order_id).await
    }
    async fn get_order_by_id(
        &self,
        order_id: &str,
        trading_pair: &str,
    ) -> Result<KucoinOrderStatus> {
        self.get_order_by_id(order_id, trading_pair).await
    }
}

#[cfg(test)]
mock! {
    pub KucoinRestClient {}

    impl Clone for KucoinRestClient {
        fn clone(&self) -> Self;
    }

    impl KucoinRestClient for KucoinRestClient {
        async fn get_all_symbols(&self) -> Result<HashSet<(String, TradingPair, TradingConstraints)>>;
        async fn get_fees(&self, symbols: &[String]) -> Result<HashMap<String, TradingFees>>;
        async fn get_accounts(&self) -> Result<HashMap<String, Funds>>;
        fn get_public_token(&self) -> Pin<Box<dyn Future<Output = Result<(String, String)>> + Send>>;
        async fn place_order(&self, symbol: &str, quantity: Decimal, client_order_id: &str) -> Result<String>;
        async fn get_order_by_id(&self, order_id: &str, trading_pair: &str) -> Result<KucoinOrderStatus>;
    }
}
