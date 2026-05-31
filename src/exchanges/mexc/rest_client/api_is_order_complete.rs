use crate::exchanges::mexc::rest_client::common::BASE_URL;
use crate::exchanges::mexc::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::exchanges::utils::rest_utils::get_timestamp;
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
use serde::{Deserialize, Serialize};

impl<T: HttpTransport> RestClient<T> {
    pub async fn is_order_complete(
        &self,
        trading_pair: &TradingPair,
        order_id: &str,
    ) -> Result<bool> {
        let req = GetOrderRequest {
            symbol: self.pairs_converter.get_pair_as_str(&trading_pair)?,
            order_id: order_id.to_string(),
            timestamp: get_timestamp(),
        };

        let res: GetOrderResponse = self
            .signed_get(format!("{}/api/v3/order", BASE_URL).as_str(), &req)
            .await?;
        Ok(matches!(
            res.status.as_str(),
            "FILLED" | "CANCELED" | "REJECTED" | "EXPIRED"
        ))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GetOrderRequest {
    symbol: String,
    order_id: String,
    timestamp: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetOrderResponse {
    status: String,
}

#[cfg(test)]
mod tests {
    use crate::exchanges::mexc::rest_client::test_utils::{make_client, API_KEY};
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_get_bad_json, mock_get_custom_matcher, mock_get_error,
    };
    use crate::types::trading_pair::TradingPair;
    use std::collections::HashMap;

    const URL_START: &str =
        "https://api.mexc.com/api/v3/order?symbol=MXUSDT&orderId=order123&timestamp=";

    fn response_with_status(status: &str) -> String {
        format!(r#"{{"symbol":"MXUSDT","orderId":"order123","status":"{status}"}}"#)
    }

    #[tokio::test]
    async fn is_order_complete_happy_path() {
        let mock = mock_get_custom_matcher(
            |url, headers: &HashMap<String, String>| {
                assert!(url.starts_with(URL_START));
                assert_eq!(
                    headers,
                    &HashMap::from([("X-MEXC-APIKEY".to_string(), API_KEY.to_string())])
                );
                true
            },
            response_with_status("FILLED"),
        );

        assert!(
            make_client(mock)
                .is_order_complete(&TradingPair::new("MX", "USDT"), "order123")
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn is_order_complete_returns_true_for_terminal_statuses() {
        for status in ["FILLED", "CANCELED", "REJECTED", "EXPIRED"] {
            let mock = mock_get_custom_matcher(
                |_, _: &HashMap<String, String>| true,
                response_with_status(status),
            );

            assert!(
                make_client(mock)
                    .is_order_complete(&TradingPair::new("MX", "USDT"), "order123")
                    .await
                    .unwrap(),
                "expected true for status {status}"
            );
        }
    }

    #[tokio::test]
    async fn is_order_complete_returns_false_for_non_terminal_statuses() {
        for status in ["NEW", "PARTIALLY_FILLED"] {
            let mock = mock_get_custom_matcher(
                |_, _: &HashMap<String, String>| true,
                response_with_status(status),
            );

            assert!(
                !make_client(mock)
                    .is_order_complete(&TradingPair::new("MX", "USDT"), "order123")
                    .await
                    .unwrap(),
                "expected false for status {status}"
            );
        }
    }

    #[tokio::test]
    async fn is_order_complete_http_error() {
        let mock = mock_get_error::<HashMap<String, String>>();

        let err = make_client(mock)
            .is_order_complete(&TradingPair::new("MX", "USDT"), "order123")
            .await
            .unwrap_err();

        assert_eq!(err.to_string(), "GetError");
    }

    #[tokio::test]
    async fn is_order_complete_bad_json_returns_serde_error() {
        let mock = mock_get_bad_json::<HashMap<String, String>>();

        let err = make_client(mock)
            .is_order_complete(&TradingPair::new("MX", "USDT"), "order123")
            .await
            .unwrap_err();

        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }
}
