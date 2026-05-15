use crate::exchanges::exchange_error2::ExchangeError2;
use crate::exchanges::exchange_error2::ExchangeError2::{SerdeError, SerdeUrlEncodedError};
use crate::exchanges::network::rest::rest_http::{ContentType, HttpTransport};
use crate::exchanges::types::TradingPair;
use crate::exchanges::utils::pairs_converter::PairsConverter;
use crate::exchanges::utils::rest_utils::{get_timestamp, hmac_sha256};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const BASE_URL: &str = "https://api.mexc.com";

pub struct MexcRestClient<T: HttpTransport> {
    api_key: String,
    secret_key: String,
    pairs_converter: PairsConverter,
    transport: T,
}

impl<T: HttpTransport> MexcRestClient<T> {
    pub fn new(
        api_key: String,
        secret_key: String,
        pairs_converter: PairsConverter,
        transport: T,
    ) -> Self {
        Self {
            api_key,
            secret_key,
            pairs_converter,
            transport,
        }
    }

    pub async fn place_order(
        &self,
        trading_pair: TradingPair,
        quantity: f64,
        client_order_id: &str,
    ) -> Result<String, ExchangeError2> {
        let (side, quantity) = if quantity > 0.0 {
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

    pub async fn is_order_complete(
        &self,
        trading_pair: TradingPair,
        order_id: &str,
    ) -> Result<bool, ExchangeError2> {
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

    pub async fn get_fills(
        &self,
        trading_pair: &TradingPair,
        order_id: &str,
    ) -> Result<Vec<TradeFill>, ExchangeError2> {
        let req = GetTradesRequest {
            symbol: self.pairs_converter.get_pair_as_str(&trading_pair)?,
            order_id: order_id.to_string(),
            timestamp: get_timestamp(),
        };

        let trades: Vec<GetTradeResponse> = self
            .signed_get(format!("{}/api/v3/myTrades", BASE_URL).as_str(), &req)
            .await?;
        Ok(trades.into_iter().map(TradeFill::from).collect())
    }

    // ---------------------------------------------------------------------------------------------
    // Get Order
    // ---------------------------------------------------------------------------------------------

    async fn signed_get<Q: Serialize, R: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        query: &Q,
    ) -> Result<R, ExchangeError2> {
        let signed = self.sign(query)?;
        let response = self
            .transport
            .get(path, self.auth_headers(), &signed)
            .await?;
        serde_json::from_str(&response).map_err(SerdeError)
    }

    async fn signed_post<B: Serialize, R: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<R, ExchangeError2> {
        let signed = self.sign(body)?;
        println!("Signed POST to {}", signed);
        let response = self
            .transport
            .post(path, ContentType::Json, self.auth_headers(), &signed)
            .await?;
        serde_json::from_str(&response).map_err(SerdeError)
    }

    fn sign<P: Serialize>(&self, params: &P) -> Result<String, ExchangeError2> {
        let query = serde_urlencoded::to_string(params).map_err(SerdeUrlEncodedError)?;
        println!("Sign query: {}", query);
        let signature = hmac_sha256(&query, &self.secret_key);
        println!("Sign signature: {}", signature);
        Ok(format!("{query}&signature={signature}"))
    }

    fn auth_headers(&self) -> HashMap<String, String> {
        HashMap::from([("X-MEXC-APIKEY".to_string(), self.api_key.clone())])
    }
}

// -------------------------------------------------------------------------------------------------
// Place Order
// -------------------------------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct PlaceOrderRequest {
    symbol: String,
    side: OrderSide,
    #[serde(rename = "type")]
    r#type: OrderType,
    quantity: f64,
    #[serde(rename = "newClientOrderId")]
    new_client_order_id: String,
    timestamp: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaceOrderResponse {
    order_id: String,
}

// -------------------------------------------------------------------------------------------------
// Get Order
// -------------------------------------------------------------------------------------------------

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

// -------------------------------------------------------------------------------------------------
// Get Order
// -------------------------------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GetTradesRequest {
    symbol: String,
    order_id: String,
    timestamp: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetTradeResponse {
    #[serde(deserialize_with = "de_f64_str")]
    qty: f64,
    #[serde(deserialize_with = "de_f64_str")]
    price: f64,
    #[serde(deserialize_with = "de_f64_str")]
    commission: f64,
    commission_asset: String,
}

// -------------------------------------------------------------------------------------------------
// Enums
// -------------------------------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum OrderSide {
    Buy,
    Sell,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum OrderType {
    Market,
}

// -------------------------------------------------------------------------------------------------
// Helpers
// -------------------------------------------------------------------------------------------------

fn de_f64_str<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    let s = String::deserialize(d)?;
    s.parse::<f64>().map_err(serde::de::Error::custom)
}

#[derive(Debug)]
pub struct TradeFill {
    pub qty: f64,
    pub price: f64,
    pub commission: f64,
    pub commission_asset: String,
}

impl From<GetTradeResponse> for TradeFill {
    fn from(t: GetTradeResponse) -> Self {
        Self {
            qty: t.qty,
            price: t.price,
            commission: t.commission,
            commission_asset: t.commission_asset,
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Tests
// -------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::network::rest::rest_errors::RestError;
    use crate::exchanges::network::rest::rest_http::MockHttpTransport;

    // ── Fixtures ──────────────────────────────────────────────────────────────

    const PLACE_ORDER_RESPONSE: &str = r#"{
        "symbol": "MXUSDT",
        "orderId": "06a480e69e604477bfb48dddd5f0b750",
        "orderListId": -1,
        "price": "0.1",
        "origQty": "50",
        "type": "MARKET",
        "side": "BUY",
        "stpMode": "",
        "transactTime": 1666676533741
    }"#;

    const GET_FILLS_RESPONSE: &str = r#"[
        {
            "symbol":"BNBBTC","id":"aaa","orderId":"order123","orderListId":-1,
            "price":"4.00","qty":"10.00","quoteQty":"40.00",
            "commission":"0.01","commissionAsset":"BNB",
            "time":1499865549590,"isBuyer":true,"isMaker":false,
            "isBestMatch":true,"isSelfTrade":false,"clientOrderId":null
        },
        {
            "symbol":"BNBBTC","id":"bbb","orderId":"order123","orderListId":-1,
            "price":"5.00","qty":"5.00","quoteQty":"25.00",
            "commission":"0.02","commissionAsset":"BNB",
            "time":1499865549600,"isBuyer":true,"isMaker":false,
            "isBestMatch":true,"isSelfTrade":false,"clientOrderId":null
        }
    ]"#;

    // ── Helpers ───────────────────────────────────────────────────────────────

    fn make_client(transport: MockHttpTransport) -> MexcRestClient<MockHttpTransport> {
        let pairs_converter = PairsConverter::new(
            &[
                TradingPair::new("MX", "USDT"),
                TradingPair::new("BNB", "BTC"),
            ],
            "",
        );
        MexcRestClient::new(
            "test_api_key".into(),
            "test_secret_key".into(),
            pairs_converter,
            transport,
        )
    }

    fn network_error() -> RestError {
        RestError::Network(
            reqwest::Client::new()
                .get("https://[::1") // invalid URL forces a build error
                .build()
                .unwrap_err(),
        )
    }

    // ── place_order ───────────────────────────────────────────────────────────

    #[tokio::test]
    async fn place_order_happy_path() {
        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .once()
            .withf(|path, ct, headers: &HashMap<String, String>, body| {
                path == "https://api.mexc.com/api/v3/order"
                    && matches!(ct, ContentType::Json)
                    && headers.get("X-MEXC-APIKEY").map(String::as_str) == Some("test_api_key")
                    && body.contains("symbol=MXUSDT")
                    && body.contains("side=BUY")
                    && body.contains("type=MARKET")
                    && body.contains("quantity=50")
                    && body.contains("newClientOrderId=my-order-id")
                    && body.contains("timestamp=")
                    && body.contains("&signature=")
            })
            .returning(|_, _, _: HashMap<String, String>, _| Ok(PLACE_ORDER_RESPONSE.to_string()));

        let order_id = make_client(mock)
            .place_order(TradingPair::new("MX", "USDT"), 50.0, "my-order-id")
            .await
            .unwrap();

        assert_eq!(order_id, "06a480e69e604477bfb48dddd5f0b750");
    }

    #[tokio::test]
    async fn place_order_sell_sends_positive_quantity_with_sell_side() {
        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .once()
            .withf(|_, _, _: &HashMap<String, String>, body: &str| {
                body.contains("side=SELL") && body.contains("quantity=50") && !body.contains('-')
            })
            .returning(|_, _, _: HashMap<String, String>, _| Ok(PLACE_ORDER_RESPONSE.to_string()));

        make_client(mock)
            .place_order(TradingPair::new("MX", "USDT"), -50.0, "")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn place_order_http_error() {
        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .once()
            .returning(|_, _, _: HashMap<String, String>, _| Err(network_error()));

        assert!(
            make_client(mock)
                .place_order(TradingPair::new("MX", "USDT"), 10.0, "")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn place_order_bad_json_returns_serde_error() {
        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .once()
            .returning(|_, _, _: HashMap<String, String>, _| Ok("not json".to_string()));

        assert!(matches!(
            make_client(mock)
                .place_order(TradingPair::new("MX", "USDT"), 10.0, "")
                .await,
            Err(SerdeError(_))
        ));
    }

    // ── is_order_complete ─────────────────────────────────────────────────────

    #[tokio::test]
    async fn is_order_complete_happy_path() {
        // Verifies the request shape and that terminal statuses return true,
        // non-terminal statuses return false.
        let terminal_statuses = ["FILLED", "CANCELED", "REJECTED", "EXPIRED"];
        let non_terminal_statuses = ["NEW", "PARTIALLY_FILLED"];

        for status in terminal_statuses {
            let mut mock = MockHttpTransport::new();
            mock.expect_get()
                .once()
                .withf(|path, headers: &HashMap<String, String>, query| {
                    path == "https://api.mexc.com/api/v3/order"
                        && headers.get("X-MEXC-APIKEY").map(String::as_str) == Some("test_api_key")
                        && query.contains("symbol=MXUSDT")
                        && query.contains("orderId=order123")
                        && query.contains("timestamp=")
                        && query.contains("&signature=")
                })
                .returning(move |_, _: HashMap<String, String>, _| {
                    Ok(format!(
                        r#"{{"symbol":"MXUSDT","orderId":"order123","status":"{status}"}}"#
                    ))
                });

            assert!(
                make_client(mock)
                    .is_order_complete(TradingPair::new("MX", "USDT"), "order123")
                    .await
                    .unwrap(),
                "expected true for status {status}"
            );
        }

        for status in non_terminal_statuses {
            let mut mock = MockHttpTransport::new();
            mock.expect_get()
                .once()
                .returning(move |_, _: HashMap<String, String>, _| {
                    Ok(format!(
                        r#"{{"symbol":"MXUSDT","orderId":"order123","status":"{status}"}}"#
                    ))
                });

            assert!(
                !make_client(mock)
                    .is_order_complete(TradingPair::new("MX", "USDT"), "order123")
                    .await
                    .unwrap(),
                "expected false for status {status}"
            );
        }
    }

    #[tokio::test]
    async fn is_order_complete_http_error() {
        let mut mock = MockHttpTransport::new();
        mock.expect_get()
            .once()
            .returning(|_, _: HashMap<String, String>, _| Err(network_error()));

        assert!(
            make_client(mock)
                .is_order_complete(TradingPair::new("MX", "USDT"), "order123")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn is_order_complete_bad_json_returns_serde_error() {
        let mut mock = MockHttpTransport::new();
        mock.expect_get()
            .once()
            .returning(|_, _: HashMap<String, String>, _| Ok("not json".to_string()));

        assert!(matches!(
            make_client(mock)
                .is_order_complete(TradingPair::new("MX", "USDT"), "order123")
                .await,
            Err(SerdeError(_))
        ));
    }

    // ── get_fills ─────────────────────────────────────────────────────────────

    #[tokio::test]
    async fn get_fills_happy_path() {
        let mut mock = MockHttpTransport::new();
        mock.expect_get()
            .once()
            .withf(|path, headers: &HashMap<String, String>, query| {
                path == "https://api.mexc.com/api/v3/myTrades"
                    && headers.get("X-MEXC-APIKEY").map(String::as_str) == Some("test_api_key")
                    && query.contains("symbol=BNBBTC")
                    && query.contains("orderId=order123")
                    && query.contains("timestamp=")
                    && query.contains("&signature=")
            })
            .returning(|_, _: HashMap<String, String>, _| Ok(GET_FILLS_RESPONSE.to_string()));

        let fills = make_client(mock)
            .get_fills(&TradingPair::new("BNB", "BTC"), "order123")
            .await
            .unwrap();

        assert_eq!(fills.len(), 2);

        assert!((fills[0].qty - 10.0).abs() < 1e-9);
        assert!((fills[0].price - 4.0).abs() < 1e-9);
        assert!((fills[0].commission - 0.01).abs() < 1e-9);
        assert_eq!(fills[0].commission_asset, "BNB");

        assert!((fills[1].qty - 5.0).abs() < 1e-9);
        assert!((fills[1].price - 5.0).abs() < 1e-9);
        assert!((fills[1].commission - 0.02).abs() < 1e-9);
        assert_eq!(fills[1].commission_asset, "BNB");
    }

    #[tokio::test]
    async fn get_fills_http_error() {
        let mut mock = MockHttpTransport::new();
        mock.expect_get()
            .once()
            .returning(|_, _: HashMap<String, String>, _| Err(network_error()));

        assert!(
            make_client(mock)
                .get_fills(&TradingPair::new("BNB", "BTC"), "order123")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn get_fills_bad_json_returns_serde_error() {
        let mut mock = MockHttpTransport::new();
        mock.expect_get()
            .once()
            .returning(|_, _: HashMap<String, String>, _| Ok("not json".to_string()));

        assert!(matches!(
            make_client(mock)
                .get_fills(&TradingPair::new("BNB", "BTC"), "order123")
                .await,
            Err(SerdeError(_))
        ));
    }
}
