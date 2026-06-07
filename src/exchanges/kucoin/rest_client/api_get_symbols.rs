use crate::exchanges::kucoin::rest_client::common::{KucoinResponse, KUCOIN_BASE_URL};
use crate::exchanges::kucoin::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::types::pair_definition::TradingConstraints;
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::Deserialize;
use std::collections::HashMap;

/**
 * URL: https://www.kucoin.com/docs-new/rest/spot-trading/market-data/get-all-symbols
 */

impl<T: HttpTransport> RestClient<T> {
    pub async fn get_all_symbols(&self) -> Result<HashMap<TradingPair, TradingConstraints>> {
        let path = format!("{}/api/v2/symbols", KUCOIN_BASE_URL);

        let res: String = self
            .transport
            .get(&path, HashMap::<String, String>::new())
            .await?;
        let parsed: KucoinResponse<Vec<SymbolEntry>> = serde_json::from_str(&res)?;

        let symbols = parsed
            .data
            .into_iter()
            // Skip symbols that are not currently open for trading.
            .filter(|entry| entry.enable_trading)
            .filter(|entry| !self.pairs_converter.get_pair(&entry.symbol).is_err())
            .map(|entry| {
                println!("{:#?}", entry.symbol);
                (
                    self.pairs_converter.get_pair(&entry.symbol).unwrap(),
                    TradingConstraints {
                        base_min_size: entry.base_min_size,
                        quote_min_size: entry.quote_min_size,
                        base_increment: entry.base_increment,
                        quote_increment: entry.quote_increment,
                    },
                )
            })
            .collect();

        Ok(symbols)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SymbolEntry {
    pub symbol: String,
    pub enable_trading: bool,
    #[serde(with = "rust_decimal::serde::str")]
    pub base_min_size: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub quote_min_size: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub base_increment: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub quote_increment: Decimal,
    // Many other fields exist in the payload (baseMaxSize, priceIncrement,
    // minFunds, market, etc.) but are not needed here; serde ignores them
    // by default.
}

#[cfg(test)]
mod tests {
    use crate::exchanges::kucoin::rest_client::test_utils::make_client;
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_get, mock_get_bad_json, mock_get_error,
    };
    use crate::types::pair_definition::TradingConstraints;
    use crate::types::trading_pair::TradingPair;
    use rust_decimal_macros::dec;
    use std::collections::HashMap;

    #[tokio::test]
    async fn get_all_symbols_sends_correct_request_and_returns_symbol_info() {
        let mock = mock_get(
            "https://api.kucoin.com/api/v2/symbols".to_string(),
            HashMap::<String, String>::new(),
            get_symbols_response(),
        );

        let symbols = make_client(mock).get_all_symbols().await.unwrap();

        // "VET-USDT" has enableTrading: false and must be excluded.
        assert_eq!(symbols.len(), 2);
        assert_eq!(
            symbols[&TradingPair::new("BTC", "USDT")],
            TradingConstraints {
                base_min_size: dec!(0.00001),
                quote_min_size: dec!(0.1),
                base_increment: dec!(0.00000001),
                quote_increment: dec!(0.000001),
            }
        );
        assert_eq!(
            symbols[&TradingPair::new("XLM", "USDT")],
            TradingConstraints {
                base_min_size: dec!(0.1),
                quote_min_size: dec!(0.01),
                base_increment: dec!(0.0001),
                quote_increment: dec!(0.000001),
            }
        );
        assert!(!symbols.contains_key(&TradingPair::new("VET", "USDT")));
    }

    #[tokio::test]
    async fn get_all_symbols_excludes_unrecognized_pairs() {
        let mock = mock_get(
            "https://api.kucoin.com/api/v2/symbols".to_string(),
            HashMap::<String, String>::new(),
            get_symbols_with_unknown_pair_response(),
        );

        let symbols = make_client(mock).get_all_symbols().await.unwrap();

        // "UNKNOWN-USDT" is tradeable but not in the pairs converter; it must be silently dropped.
        assert!(!symbols.contains_key(&TradingPair::new("UNKNOWN", "USDT")));
        // Known pairs still come through.
        assert!(symbols.contains_key(&TradingPair::new("BTC", "USDT")));
    }

    #[tokio::test]
    async fn get_all_symbols_propagates_http_error() {
        let mock = mock_get_error::<HashMap<String, String>>();
        let err = make_client(mock).get_all_symbols().await.unwrap_err();
        assert_eq!(err.to_string(), "GetError");
    }

    #[tokio::test]
    async fn get_all_symbols_errors_on_bad_json() {
        let mock = mock_get_bad_json::<HashMap<String, String>>();
        let err = make_client(mock).get_all_symbols().await.unwrap_err();
        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }

    fn get_symbols_response() -> String {
        r#"{
            "code": "200000",
            "data": [
                {
                    "symbol": "BTC-USDT",
                    "name": "BTC-USDT",
                    "baseCurrency": "BTC",
                    "quoteCurrency": "USDT",
                    "feeCurrency": "USDT",
                    "market": "USDS",
                    "baseMinSize": "0.00001",
                    "quoteMinSize": "0.1",
                    "baseMaxSize": "10000000000",
                    "quoteMaxSize": "99999999",
                    "baseIncrement": "0.00000001",
                    "quoteIncrement": "0.000001",
                    "priceIncrement": "0.1",
                    "priceLimitRate": "0.1",
                    "minFunds": "0.1",
                    "isMarginEnabled": true,
                    "enableTrading": true,
                    "feeCategory": 1,
                    "makerFeeCoefficient": "1.00",
                    "takerFeeCoefficient": "1.00",
                    "st": false,
                    "callauctionIsEnabled": false
                },
                {
                    "symbol": "XLM-USDT",
                    "name": "XLM-USDT",
                    "baseCurrency": "XLM",
                    "quoteCurrency": "USDT",
                    "feeCurrency": "USDT",
                    "market": "USDS",
                    "baseMinSize": "0.1",
                    "quoteMinSize": "0.01",
                    "baseMaxSize": "10000000000",
                    "quoteMaxSize": "99999999",
                    "baseIncrement": "0.0001",
                    "quoteIncrement": "0.000001",
                    "priceIncrement": "0.000001",
                    "priceLimitRate": "0.1",
                    "minFunds": "0.1",
                    "isMarginEnabled": true,
                    "enableTrading": true,
                    "feeCategory": 1,
                    "makerFeeCoefficient": "1.00",
                    "takerFeeCoefficient": "1.00",
                    "st": false,
                    "callauctionIsEnabled": false
                },
                {
                    "symbol": "VET-USDT",
                    "name": "VET-USDT",
                    "baseCurrency": "VET",
                    "quoteCurrency": "USDT",
                    "feeCurrency": "USDT",
                    "market": "USDS",
                    "baseMinSize": "10",
                    "quoteMinSize": "0.01",
                    "baseMaxSize": "10000000000",
                    "quoteMaxSize": "99999999",
                    "baseIncrement": "0.0001",
                    "quoteIncrement": "0.000001",
                    "priceIncrement": "0.0000001",
                    "priceLimitRate": "0.1",
                    "minFunds": "0.1",
                    "isMarginEnabled": true,
                    "enableTrading": false,
                    "feeCategory": 1,
                    "makerFeeCoefficient": "1.00",
                    "takerFeeCoefficient": "1.00",
                    "st": false,
                    "callauctionIsEnabled": false
                }
            ]
        }"#
        .to_string()
    }

    fn get_symbols_with_unknown_pair_response() -> String {
        r#"{
        "code": "200000",
        "data": [
            {
                "symbol": "BTC-USDT",
                "name": "BTC-USDT",
                "baseCurrency": "BTC",
                "quoteCurrency": "USDT",
                "feeCurrency": "USDT",
                "market": "USDS",
                "baseMinSize": "0.00001",
                "quoteMinSize": "0.1",
                "baseMaxSize": "10000000000",
                "quoteMaxSize": "99999999",
                "baseIncrement": "0.00000001",
                "quoteIncrement": "0.000001",
                "priceIncrement": "0.1",
                "priceLimitRate": "0.1",
                "minFunds": "0.1",
                "isMarginEnabled": true,
                "enableTrading": true,
                "feeCategory": 1,
                "makerFeeCoefficient": "1.00",
                "takerFeeCoefficient": "1.00",
                "st": false,
                "callauctionIsEnabled": false
            },
            {
                "symbol": "UNKNOWN-USDT",
                "name": "UNKNOWN-USDT",
                "baseCurrency": "UNKNOWN",
                "quoteCurrency": "USDT",
                "feeCurrency": "USDT",
                "market": "USDS",
                "baseMinSize": "1.0",
                "quoteMinSize": "0.1",
                "baseMaxSize": "10000000000",
                "quoteMaxSize": "99999999",
                "baseIncrement": "0.01",
                "quoteIncrement": "0.000001",
                "priceIncrement": "0.0001",
                "priceLimitRate": "0.1",
                "minFunds": "0.1",
                "isMarginEnabled": false,
                "enableTrading": true,
                "feeCategory": 1,
                "makerFeeCoefficient": "1.00",
                "takerFeeCoefficient": "1.00",
                "st": false,
                "callauctionIsEnabled": false
            }
        ]
    }"#
        .to_string()
    }
}
