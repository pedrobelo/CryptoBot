use crate::exchanges::kucoin::rest_client::common::{KucoinResponse, OrderSide, OrderType};
use crate::exchanges::kucoin::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

impl<T: HttpTransport> RestClient<T> {
    pub async fn place_order(
        &self,
        trading_pair: TradingPair,
        quantity: Decimal,
        client_order_id: &str,
    ) -> Result<String> {
        let (side, abs_quantity) = if quantity > Decimal::ZERO {
            (OrderSide::Buy, quantity)
        } else {
            (OrderSide::Sell, quantity.abs())
        };

        let req = PlaceOrderRequest {
            client_order_id: client_order_id.to_string(),
            symbol: self.pairs_converter.get_pair_as_str(&trading_pair)?,
            side,
            r#type: OrderType::Market,
            size: abs_quantity,
        };

        let res: KucoinResponse<PlaceOrderResponse> =
            self.signed_post("/api/v1/hf/orders", &req).await?;

        Ok(res.data.order_id)
    }
}

#[derive(Debug, Serialize)]
struct PlaceOrderRequest {
    #[serde(rename = "clientOid")]
    client_order_id: String,
    symbol: String,
    #[serde(rename = "type")]
    r#type: OrderType,
    side: OrderSide,
    #[serde(with = "rust_decimal::serde::str")]
    size: Decimal,
}

#[derive(Debug, Deserialize)]
struct PlaceOrderResponse {
    #[serde(rename = "orderId")]
    order_id: String,
}

#[cfg(test)]
mod tests {
    use crate::exchanges::kucoin::rest_client::common::KucoinAuthHeaders;
    use crate::exchanges::kucoin::rest_client::test_utils::{get_auth_headers, make_client};
    use crate::exchanges::network::rest::rest_http::ContentType::Json;
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_post, mock_post_bad_json, mock_post_error,
    };
    use crate::types::trading_pair::TradingPair;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    #[tokio::test]
    async fn place_order_buy_sends_correct_request_and_returns_order_id() {
        let expected_body = expected_place_order_body("BTC-USDT", "buy", 1.5);

        let mock = mock_post(
            "https://api.kucoin.com/api/v1/hf/orders".to_string(),
            Json,
            get_auth_headers(),
            expected_body,
            place_order_response("order-abc"),
        );

        let order_id = make_client(mock)
            .place_order(
                TradingPair::new("BTC", "USDT"),
                Decimal::from_str("1.5").unwrap(),
                "cid-1",
            )
            .await
            .unwrap();

        assert_eq!(order_id, "order-abc");
    }

    #[tokio::test]
    async fn place_order_sell_sends_negative_qty_as_positive_size_with_sell_side() {
        let expected_body = expected_place_order_body("BTC-USDT", "sell", 2.0);

        let mock = mock_post(
            "https://api.kucoin.com/api/v1/hf/orders".to_string(),
            Json,
            get_auth_headers(),
            expected_body,
            place_order_response("order-abc"),
        );

        let order_id = make_client(mock)
            .place_order(
                TradingPair::new("BTC", "USDT"),
                Decimal::from_str("-2.0").unwrap(),
                "cid-1",
            )
            .await
            .unwrap();

        assert_eq!(order_id, "order-abc");
    }

    #[tokio::test]
    async fn get_public_token_propagates_http_error() {
        let mock = mock_post_error::<KucoinAuthHeaders>();
        let err = make_client(mock)
            .place_order(
                TradingPair::new("BTC", "USDT"),
                Decimal::from_str("1.5").unwrap(),
                "cid-1",
            )
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "PostError");
    }

    #[tokio::test]
    async fn get_public_token_errors_on_bad_json() {
        let mock = mock_post_bad_json::<KucoinAuthHeaders>();
        let err = make_client(mock)
            .place_order(
                TradingPair::new("BTC", "USDT"),
                Decimal::from_str("1.5").unwrap(),
                "cid-1",
            )
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }

    fn place_order_response(order_id: &str) -> String {
        format!(r#"{{"code":"200000","data":{{"orderId":"{}"}}}}"#, order_id)
    }

    fn expected_place_order_body(symbol: &str, side: &str, size: f64) -> String {
        format!(
            r#"{{
                "clientOid": "cid-1",
                "symbol": "{symbol}",
                "type": "market",
                "side": "{side}",
                "size": "{:.1}"
            }}"#,
            size
        )
    }
}
