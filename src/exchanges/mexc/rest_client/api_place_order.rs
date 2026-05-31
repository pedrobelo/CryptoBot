use crate::exchanges::mexc::rest_client::common::{OrderSide, OrderType, BASE_URL};
use crate::exchanges::mexc::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::exchanges::utils::rest_utils::get_timestamp;
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
// todo: support integers

impl<T: HttpTransport> RestClient<T> {
    pub async fn place_order(
        &self,
        trading_pair: TradingPair,
        quantity: Decimal,
        client_order_id: &str,
    ) -> Result<String> {
        let (side, quantity) = if quantity > Decimal::ZERO {
            (OrderSide::Buy, quantity)
        } else {
            (OrderSide::Sell, quantity.abs())
        };

        let req = PlaceOrderRequest {
            symbol: self.pairs_converter.get_pair_as_str(&trading_pair)?,
            side,
            r#type: OrderType::Market,
            quantity,
            new_client_order_id: client_order_id.to_string(),
            timestamp: get_timestamp(),
        };

        let res: PlaceOrderResponse = self
            .signed_post(format!("{}/api/v3/order", BASE_URL).as_str(), &req)
            .await?;
        Ok(res.order_id)
    }
}

#[derive(Debug, Serialize)]
struct PlaceOrderRequest {
    symbol: String,
    side: OrderSide,
    #[serde(rename = "type")]
    r#type: OrderType,
    #[serde(with = "rust_decimal::serde::str")]
    quantity: Decimal,
    #[serde(rename = "newClientOrderId")]
    new_client_order_id: String,
    timestamp: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaceOrderResponse {
    order_id: String,
}

#[cfg(test)]
mod tests {
    use crate::exchanges::mexc::rest_client::test_utils::{make_client, API_KEY};
    use crate::exchanges::network::rest::rest_http::ContentType::Json;
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_post_bad_json, mock_post_custom_matcher, mock_post_error,
    };
    use crate::types::trading_pair::TradingPair;
    use rust_decimal::Decimal;
    use std::collections::HashMap;
    use std::str::FromStr;

    // https://www.mexc.com/api-docs/spot-v3/spot-account-trade/new-order
    const URL: &str = "https://api.mexc.com/api/v3/order";
    const BODY_START: &str =
        "symbol=MXUSDT&side=BUY&type=MARKET&quantity=50.0&newClientOrderId=my-order-id&timestamp=";
    const RESPONSE: &str = r#"
            {
                "symbol": "MXUSDT",
                "orderId": "06a480e69e604477bfb48dddd5f0b750",
                "orderListId": -1,
                "price": "0.1",
                "origQty": "50.0",
                "type": "MARKET",
                "side": "BUY",
                "stpMode": "",
                "transactTime": 1666676533741
            }
        "#;

    #[tokio::test]
    async fn place_order_happy_path() {
        let mock = mock_post_custom_matcher(
            |url, ct, headers: &HashMap<String, String>, body| {
                assert_eq!(url, URL);
                assert_eq!(ct, &Json);
                assert_eq!(
                    headers,
                    &HashMap::from([("X-MEXC-APIKEY".to_string(), API_KEY.to_string())])
                );
                assert!(body.starts_with(BODY_START));
                assert!(body.contains("&signature="));
                true
            },
            RESPONSE.to_string(),
        );

        let order_id = make_client(mock)
            .place_order(
                TradingPair::new("MX", "USDT"),
                Decimal::from_str("50.0").unwrap(),
                "my-order-id",
            )
            .await
            .unwrap();

        assert_eq!(order_id, "06a480e69e604477bfb48dddd5f0b750");
    }

    #[tokio::test]
    async fn place_order_sell_sends_positive_quantity_with_sell_side() {
        let mock = mock_post_custom_matcher(
            |_, _, _: &HashMap<String, String>, body| {
                assert!(body.contains("side=SELL"));
                assert!(body.contains("quantity=50"));
                true
            },
            RESPONSE.to_string(),
        );

        make_client(mock)
            .place_order(
                TradingPair::new("MX", "USDT"),
                Decimal::from_str("-50.0").unwrap(),
                "",
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn place_order_http_error() {
        let mock = mock_post_error::<HashMap<String, String>>();

        let err = make_client(mock)
            .place_order(
                TradingPair::new("MX", "USDT"),
                Decimal::from_str("10.0").unwrap(),
                "",
            )
            .await
            .unwrap_err();

        assert_eq!(err.to_string(), "PostError");
    }

    #[tokio::test]
    async fn place_order_bad_json_returns_serde_error() {
        let mock = mock_post_bad_json::<HashMap<String, String>>();

        let err = make_client(mock)
            .place_order(
                TradingPair::new("MX", "USDT"),
                Decimal::from_str("10.0").unwrap(),
                "",
            )
            .await
            .unwrap_err();

        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }
}
