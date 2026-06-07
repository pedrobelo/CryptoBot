use crate::exchanges::kucoin::rest_client::common::KucoinResponse;
use crate::exchanges::kucoin::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::types::pair_definition::TradingFees;
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/**
 * URL: https://www.kucoin.com/docs-new/rest/account-info/trade-fee/get-actual-fee-spot-margin
 */

impl<T: HttpTransport> RestClient<T> {
    pub async fn get_fees(&self) -> Result<HashMap<TradingPair, TradingFees>> {
        let mut symbols = self.pairs_converter.get_all_symbols();
        symbols.sort();

        let mut result = HashMap::with_capacity(symbols.len());

        for chunk in symbols.chunks(10) {
            let path = "/api/v1/trade-fees";
            let query = GetTradeFeesRequest {
                symbols: chunk.join(","),
            };
            let res: KucoinResponse<Vec<TradeFeeEntry>> = self.signed_get(path, &query).await?;

            for entry in res.data {
                let pair = self.pairs_converter.get_pair(&entry.symbol)?;
                result.insert(
                    pair,
                    TradingFees {
                        taker_fee: entry.taker_fee_rate,
                    },
                );
            }
        }

        Ok(result)
    }
}

#[derive(Debug, Serialize)]
struct GetTradeFeesRequest {
    /// Comma-separated list of symbols, e.g. "BTC-USDT,ETH-USDT"
    symbols: String,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TradeFeeEntry {
    pub symbol: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub taker_fee_rate: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub maker_fee_rate: Decimal,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::kucoin::rest_client::common::KucoinAuthHeaders;
    use crate::exchanges::kucoin::rest_client::test_utils::{
        get_auth_headers, make_client_with_custom_trading_pairs,
    };
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_get, mock_get_bad_json, mock_get_error, mock_get_sequence,
    };
    use crate::types::trading_pair::TradingPair;
    use rust_decimal_macros::dec;

    #[tokio::test]
    async fn get_trade_fees_sends_correct_request_and_returns_fees() {
        let pairs = vec![
            TradingPair::new("BTC", "USDT"),
            TradingPair::new("ETH", "USDT"),
        ];
        let mock = mock_get(
            "https://api.kucoin.com/api/v1/trade-fees?symbols=BTC-USDT%2CETH-USDT".to_string(),
            get_auth_headers(),
            get_trade_fees_response(),
        );

        let fees = make_client_with_custom_trading_pairs(mock, &pairs)
            .get_fees()
            .await
            .unwrap();

        let expected: HashMap<TradingPair, TradingFees> = HashMap::from([
            (
                TradingPair::new("BTC", "USDT"),
                TradingFees {
                    taker_fee: dec!(0.001),
                },
            ),
            (
                TradingPair::new("ETH", "USDT"),
                TradingFees {
                    taker_fee: dec!(0.002),
                },
            ),
        ]);

        assert_eq!(fees, expected);
    }

    #[tokio::test]
    async fn get_trade_fees_chunks_more_than_10_symbols() {
        let pairs: Vec<TradingPair> = [
            "AAA", "BBB", "CCC", "DDD", "EEE", "FFF", "GGG", "HHH", "III", "JJJ", "KKK",
        ]
        .iter()
        .map(|s| TradingPair::new(s, "USDT"))
        .collect();

        let mock = mock_get_sequence(vec![
            (
                "https://api.kucoin.com/api/v1/trade-fees?symbols=AAA-USDT%2CBBB-USDT%2CCCC-USDT%2CDDD-USDT%2CEEE-USDT%2CFFF-USDT%2CGGG-USDT%2CHHH-USDT%2CIII-USDT%2CJJJ-USDT".to_string(),
                get_auth_headers(),
                get_trade_fees_response_chunk1(),
            ),
            (
                "https://api.kucoin.com/api/v1/trade-fees?symbols=KKK-USDT".to_string(),
                get_auth_headers(),
                get_trade_fees_response_chunk2(),
            ),
        ]);

        let fees = make_client_with_custom_trading_pairs(mock, &pairs)
            .get_fees()
            .await
            .unwrap();

        let mut expected: HashMap<TradingPair, TradingFees> = [
            "AAA", "BBB", "CCC", "DDD", "EEE", "FFF", "GGG", "HHH", "III", "JJJ",
        ]
        .iter()
        .map(|s| {
            (
                TradingPair::new(s, "USDT"),
                TradingFees {
                    taker_fee: dec!(0.001),
                },
            )
        })
        .collect();
        expected.insert(
            TradingPair::new("KKK", "USDT"),
            TradingFees {
                taker_fee: dec!(0.002),
            },
        );

        assert_eq!(fees, expected);
    }

    #[tokio::test]
    async fn get_trade_fees_propagates_http_error() {
        let mock = mock_get_error::<KucoinAuthHeaders>();
        let err = make_client_with_custom_trading_pairs(mock, &[TradingPair::new("BTC", "USDT")])
            .get_fees()
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "GetError");
    }

    #[tokio::test]
    async fn get_trade_fees_errors_on_bad_json() {
        let mock = mock_get_bad_json::<KucoinAuthHeaders>();
        let err = make_client_with_custom_trading_pairs(mock, &[TradingPair::new("BTC", "USDT")])
            .get_fees()
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }

    fn get_trade_fees_response() -> String {
        r#"{
            "code": "200000",
            "data": [
                {
                    "symbol": "BTC-USDT",
                    "takerFeeRate": "0.001",
                    "makerFeeRate": "0.001"
                },
                {
                    "symbol": "ETH-USDT",
                    "takerFeeRate": "0.002",
                    "makerFeeRate": "0.0005"
                }
            ]
        }"#
        .to_string()
    }

    fn get_trade_fees_response_chunk1() -> String {
        let symbols = [
            "AAA", "BBB", "CCC", "DDD", "EEE", "FFF", "GGG", "HHH", "III", "JJJ",
        ];
        let entries: String = symbols
            .iter()
            .map(|s| {
                format!(
                    r#"{{"symbol": "{s}-USDT", "takerFeeRate": "0.001", "makerFeeRate": "0.001"}}"#
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(r#"{{"code": "200000", "data": [{entries}]}}"#)
    }

    fn get_trade_fees_response_chunk2() -> String {
        r#"{
            "code": "200000",
            "data": [
                {
                    "symbol": "KKK-USDT",
                    "takerFeeRate": "0.002",
                    "makerFeeRate": "0.001"
                }
            ]
        }"#
        .to_string()
    }
}
