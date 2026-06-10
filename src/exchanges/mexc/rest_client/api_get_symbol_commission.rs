use crate::exchanges::mexc::rest_client::common::BASE_URL;
use crate::exchanges::mexc::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::exchanges::utils::rest_utils::get_timestamp;
use crate::types::pair_definition::TradingFees;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;
use std::str::FromStr;

/**
 * URL: https://www.mexc.com/api-docs/spot-v3/spot-account-trade/query-symbol-commission
 */

impl<T: HttpTransport> RestClient<T> {
    pub async fn query_symbol_commissions(
        &self,
        symbols: &[String],
    ) -> Result<HashMap<String, TradingFees>> {
        let mut result = HashMap::new();

        for symbol in symbols {
            let req = QuerySymbolCommissionRequest {
                symbol: symbol.clone(),
                timestamp: get_timestamp(),
            };
            let res: QuerySymbolCommissionResponse = self
                .signed_get(format!("{}/api/v3/tradeFee", BASE_URL).as_str(), &req)
                .await?;
            result.insert(
                symbol.to_string(),
                TradingFees {
                    taker_fee: res.data.taker_commission,
                },
            );
        }

        Ok(result)
    }
}

#[derive(Debug, Serialize)]
struct QuerySymbolCommissionRequest {
    symbol: String,
    timestamp: u64,
}

#[derive(Debug, Deserialize)]
struct QuerySymbolCommissionResponse {
    data: SymbolCommission,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SymbolCommission {
    #[serde(deserialize_with = "decimal_from_json_number")]
    taker_commission: Decimal,
}

fn decimal_from_json_number<'de, D: Deserializer<'de>>(d: D) -> Result<Decimal, D::Error> {
    let raw = serde_json::Number::deserialize(d)?;
    Decimal::from_str(&raw.to_string()).map_err(serde::de::Error::custom)
}

#[cfg(test)]
mod tests {
    use crate::exchanges::mexc::rest_client::test_utils::{make_client, API_KEY};
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_get_bad_json, mock_get_error, mock_get_sequence_custom_matcher,
    };
    use crate::types::pair_definition::TradingFees;
    use rust_decimal_macros::dec;
    use std::collections::HashMap;

    const URL: &str = "https://api.mexc.com/api/v3/tradeFee";

    fn make_response(taker: &str) -> String {
        format!(
            r#"{{
                "data": {{
                    "makerCommission": 0.0,
                    "takerCommission": {taker}
                }},
                "code": 0,
                "msg": "success",
                "timestamp": 1669109672717
            }}"#
        )
    }

    #[tokio::test]
    async fn query_symbol_commissions_happy_path() {
        let mock = mock_get_sequence_custom_matcher(vec![
            (
                Box::new(|url: &str, headers: &HashMap<String, String>| {
                    url.starts_with(URL)
                        && headers.get("X-MEXC-APIKEY").map(|s| s.as_str()) == Some(API_KEY)
                }),
                make_response("0.003"),
            ),
            (
                Box::new(|url: &str, headers: &HashMap<String, String>| {
                    url.starts_with(URL)
                        && headers.get("X-MEXC-APIKEY").map(|s| s.as_str()) == Some(API_KEY)
                }),
                make_response("0.001"),
            ),
        ]);

        let pairs: &[String] = &["MXUSDT".to_string(), "BTCUSDT".to_string()];
        let fees = make_client(mock)
            .query_symbol_commissions(pairs)
            .await
            .unwrap();

        assert_eq!(fees.len(), 2);
        assert_eq!(
            fees["MXUSDT"],
            TradingFees {
                taker_fee: dec!(0.003)
            }
        );
        assert_eq!(
            fees["BTCUSDT"],
            TradingFees {
                taker_fee: dec!(0.001)
            }
        );
    }

    #[tokio::test]
    async fn query_symbol_commissions_http_error() {
        let mock = mock_get_error::<HashMap<String, String>>();
        let err = make_client(mock)
            .query_symbol_commissions(&["MXUSDT".to_string()])
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "GetError");
    }

    #[tokio::test]
    async fn query_symbol_commissions_bad_json_returns_serde_error() {
        let mock = mock_get_bad_json::<HashMap<String, String>>();
        let err = make_client(mock)
            .query_symbol_commissions(&["MXUSDT".to_string()])
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }
}
