use crate::exchanges::mexc::rest_client::common::BASE_URL;
use crate::exchanges::mexc::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::types::pair_definition::TradingConstraints;
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::Deserialize;
use std::collections::HashMap;

impl<T: HttpTransport> RestClient<T> {
    pub async fn get_exchange_information(
        &self,
    ) -> Result<HashMap<TradingPair, TradingConstraints>> {
        let res: String = self
            .transport
            .get(
                format!("{}/api/v3/exchangeInfo", BASE_URL).as_str(),
                HashMap::<String, String>::new(),
            )
            .await?;
        let parsed: ExchangeInformation = serde_json::from_str(&res)?;

        let symbols = parsed
            .symbols
            .into_iter()
            .filter(|entry| !self.pairs_converter.get_pair(&entry.symbol).is_err())
            .map(|entry| {
                (
                    self.pairs_converter.get_pair(&entry.symbol).unwrap(),
                    TradingConstraints {
                        base_min_size: entry.base_size_precision,
                        quote_min_size: entry.quote_amount_precision,
                        base_increment: Decimal::new(1, entry.base_asset_precision),
                        quote_increment: Decimal::new(1, entry.quote_asset_precision),
                    },
                )
            })
            .collect();

        Ok(symbols)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExchangeInformation {
    symbols: Vec<SymbolEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SymbolEntry {
    symbol: String,
    #[serde(with = "rust_decimal::serde::str")]
    base_size_precision: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    quote_amount_precision: Decimal,
    base_asset_precision: u32,
    quote_asset_precision: u32,
}

#[cfg(test)]
mod tests {
    use crate::exchanges::mexc::rest_client::test_utils::make_client;
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_get_bad_json, mock_get_custom_matcher, mock_get_error,
    };
    use crate::types::pair_definition::TradingConstraints;
    use crate::types::trading_pair::TradingPair;
    use rust_decimal_macros::dec;
    use std::collections::HashMap;

    const URL: &str = "https://api.mexc.com/api/v3/exchangeInfo";

    #[tokio::test]
    async fn get_exchange_information_happy_path() {
        let mock = mock_get_custom_matcher(
            |url, _ct: &HashMap<String, String>| {
                assert_eq!(url, URL);
                true
            },
            get_exchange_information_response(),
        );

        let symbols = make_client(mock).get_exchange_information().await.unwrap();

        assert_eq!(symbols.len(), 2);
        assert_eq!(
            symbols[&TradingPair::new("BTC", "USDT")],
            TradingConstraints {
                base_min_size: dec!(0.000001),
                quote_min_size: dec!(1),
                base_increment: dec!(0.00000001), // Decimal::new(1, 8)
                quote_increment: dec!(0.01),      // Decimal::new(1, 2)
            }
        );
        assert_eq!(
            symbols[&TradingPair::new("ETH", "USDT")],
            TradingConstraints {
                base_min_size: dec!(0.00001),
                quote_min_size: dec!(0.1),
                base_increment: dec!(0.00000001), // Decimal::new(1, 8)
                quote_increment: dec!(0.01),      // Decimal::new(1, 2)
            }
        );
    }

    #[tokio::test]
    async fn get_exchange_information_excludes_unrecognized_pairs() {
        let mock = mock_get_custom_matcher(
            |url, _ct: &HashMap<String, String>| {
                assert_eq!(url, URL);
                true
            },
            get_exchange_information_with_unknown_pair_response(),
        );

        let symbols = make_client(mock).get_exchange_information().await.unwrap();

        // "UNKNOWNUSDT" is present in the response but not known to the pairs
        // converter, so it must be silently dropped.
        assert!(!symbols.contains_key(&TradingPair::new("UNKNOWN", "USDT")));
        // Known pairs still come through.
        assert!(symbols.contains_key(&TradingPair::new("BTC", "USDT")));
        assert_eq!(symbols.len(), 1);
    }

    #[tokio::test]
    async fn get_exchange_information_http_error() {
        let mock = mock_get_error::<HashMap<String, String>>();
        let err = make_client(mock)
            .get_exchange_information()
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "GetError");
    }

    #[tokio::test]
    async fn get_exchange_information_bad_json_returns_serde_error() {
        let mock = mock_get_bad_json::<HashMap<String, String>>();
        let err = make_client(mock)
            .get_exchange_information()
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }

    fn get_exchange_information_response() -> String {
        r#"{
            "timezone": "CST",
            "serverTime": 1765342336768,
            "rateLimits": [],
            "exchangeFilters": [],
            "symbols": [
                {
                    "symbol": "BTCUSDT",
                    "status": "1",
                    "baseAsset": "BTC",
                    "baseAssetPrecision": 8,
                    "quoteAsset": "USDT",
                    "quotePrecision": 2,
                    "quoteAssetPrecision": 2,
                    "baseCommissionPrecision": 8,
                    "quoteCommissionPrecision": 2,
                    "orderTypes": ["LIMIT", "MARKET", "LIMIT_MAKER"],
                    "isSpotTradingAllowed": false,
                    "isMarginTradingAllowed": false,
                    "quoteAmountPrecision": "1",
                    "baseSizePrecision": "0.000001",
                    "permissions": ["SPOT"],
                    "filters": [],
                    "maxQuoteAmount": "4000000",
                    "makerCommission": "0",
                    "takerCommission": "0.0005",
                    "quoteAmountPrecisionMarket": "1",
                    "maxQuoteAmountMarket": "4000000",
                    "fullName": "Bitcoin",
                    "tradeSideType": 1,
                    "contractAddress": "",
                    "firstOpenTime": 1506787200000,
                    "st": false
                },
                {
                    "symbol": "ETHUSDT",
                    "status": "1",
                    "baseAsset": "ETH",
                    "baseAssetPrecision": 8,
                    "quoteAsset": "USDT",
                    "quotePrecision": 2,
                    "quoteAssetPrecision": 2,
                    "baseCommissionPrecision": 8,
                    "quoteCommissionPrecision": 2,
                    "orderTypes": ["LIMIT", "MARKET", "LIMIT_MAKER"],
                    "isSpotTradingAllowed": true,
                    "isMarginTradingAllowed": false,
                    "quoteAmountPrecision": "0.1",
                    "baseSizePrecision": "0.00001",
                    "permissions": ["SPOT"],
                    "filters": [],
                    "maxQuoteAmount": "2000000",
                    "makerCommission": "0",
                    "takerCommission": "0.0005",
                    "quoteAmountPrecisionMarket": "0.1",
                    "maxQuoteAmountMarket": "2000000",
                    "fullName": "Ethereum",
                    "tradeSideType": 1,
                    "contractAddress": "",
                    "firstOpenTime": 1511222400000,
                    "st": false
                }
            ]
        }"#
        .to_string()
    }

    fn get_exchange_information_with_unknown_pair_response() -> String {
        r#"{
        "timezone": "CST",
        "serverTime": 1765342336768,
        "rateLimits": [],
        "exchangeFilters": [],
        "symbols": [
            {
                "symbol": "BTCUSDT",
                "status": "1",
                "baseAsset": "BTC",
                "baseAssetPrecision": 8,
                "quoteAsset": "USDT",
                "quotePrecision": 2,
                "quoteAssetPrecision": 2,
                "baseCommissionPrecision": 8,
                "quoteCommissionPrecision": 2,
                "orderTypes": ["LIMIT", "MARKET", "LIMIT_MAKER"],
                "isSpotTradingAllowed": true,
                "isMarginTradingAllowed": false,
                "quoteAmountPrecision": "1",
                "baseSizePrecision": "0.000001",
                "permissions": ["SPOT"],
                "filters": [],
                "maxQuoteAmount": "4000000",
                "makerCommission": "0",
                "takerCommission": "0.0005",
                "quoteAmountPrecisionMarket": "1",
                "maxQuoteAmountMarket": "4000000",
                "fullName": "Bitcoin",
                "tradeSideType": 1,
                "contractAddress": "",
                "firstOpenTime": 1506787200000,
                "st": false
            },
            {
                "symbol": "UNKNOWNUSDT",
                "status": "1",
                "baseAsset": "UNKNOWN",
                "baseAssetPrecision": 8,
                "quoteAsset": "USDT",
                "quotePrecision": 2,
                "quoteAssetPrecision": 2,
                "baseCommissionPrecision": 8,
                "quoteCommissionPrecision": 2,
                "orderTypes": ["LIMIT", "MARKET", "LIMIT_MAKER"],
                "isSpotTradingAllowed": true,
                "isMarginTradingAllowed": false,
                "quoteAmountPrecision": "1",
                "baseSizePrecision": "1.0",
                "permissions": ["SPOT"],
                "filters": [],
                "maxQuoteAmount": "1000000",
                "makerCommission": "0",
                "takerCommission": "0.0005",
                "quoteAmountPrecisionMarket": "1",
                "maxQuoteAmountMarket": "1000000",
                "fullName": "Unknown Token",
                "tradeSideType": 1,
                "contractAddress": "",
                "firstOpenTime": 1506787200000,
                "st": false
            }
        ]
    }"#
        .to_string()
    }
}
