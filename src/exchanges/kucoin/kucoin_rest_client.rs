use crate::exchanges::exchange_error2::ExchangeError2;
use crate::exchanges::exchange_error2::ExchangeError2::{
    SerdeError, UnexpectedMessageFromExchange,
};
use crate::exchanges::network::rest::rest_http::{ContentType, HttpTransport};
use crate::exchanges::types::TradingPair;
use crate::exchanges::utils::pairs_converter::PairsConverter;
use crate::exchanges::utils::rest_utils::{encode_base_64, get_timestamp, hmac_sha256};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const KUCOIN_BASE_URL: &str = "https://api.kucoin.com";

// ---------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------

pub struct KucoinPublicClient<T: HttpTransport> {
    api_key: String,
    secret_key: String,
    passphrase: String,
    pairs_converter: PairsConverter,
    transport: T,
}

impl<T: HttpTransport> KucoinPublicClient<T> {
    pub fn new(
        api_key: String,
        secret_key: String,
        passphrase: String,
        pairs_converter: PairsConverter,
        transport: T,
    ) -> Self {
        Self {
            api_key,
            secret_key,
            passphrase,
            pairs_converter,
            transport,
        }
    }

    /// `POST /api/v1/bullet-public`
    pub async fn get_public_token(&self) -> Result<(String, String), ExchangeError2> {
        let url = format!("{}/api/v1/bullet-public", KUCOIN_BASE_URL);

        let raw = self
            .transport
            .post(
                &url,
                ContentType::Json,
                HashMap::<String, String>::new(),
                &String::new(),
            )
            .await?;

        let parsed: PublicTokenResponse = serde_json::from_str(&raw).map_err(SerdeError)?;

        let server = parsed
            .data
            .instance_servers
            .into_iter()
            .next()
            .ok_or_else(|| UnexpectedMessageFromExchange("No instance servers returned".into()))?;

        Ok((server.endpoint, parsed.data.token))
    }

    pub async fn place_order(
        &self,
        trading_pair: TradingPair,
        quantity: f64,
        client_order_id: &str,
    ) -> Result<String, ExchangeError2> {
        let (side, abs_quantity) = if quantity > 0.0 {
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

        let res: KucoinResponse<PlaceOrderResponse> = self
            .signed_post(
                format!("{}/api/v1/hf/orders", KUCOIN_BASE_URL).as_str(),
                &req,
            )
            .await?;

        Ok(res.data.order_id)
    }

    pub async fn get_order_by_id(
        &self,
        order_id: &str,
    ) -> Result<GetOrderResponse, ExchangeError2> {
        let path = format!("{}/api/v1/hf/orders/{}", KUCOIN_BASE_URL, order_id);
        let query = GetOrderRequest {
            id: order_id.to_string(),
        };

        let res: KucoinResponse<GetOrderResponse> = self.signed_get(&path, &query).await?;
        Ok(res.data)
    }

    async fn signed_get<Q: Serialize, R: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        query: &Q,
    ) -> Result<R, ExchangeError2> {
        let query_str = serde_json::to_string(query).map_err(SerdeError)?;
        let response = self
            .transport
            .get(path, self.auth_headers("GET", path, &query_str), &query_str)
            .await?;
        serde_json::from_str(&response).map_err(SerdeError)
    }

    async fn signed_post<B: Serialize, R: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<R, ExchangeError2> {
        let body_str = serde_json::to_string(body).map_err(SerdeError)?;
        let response = self
            .transport
            .post(
                path,
                ContentType::Json,
                self.auth_headers("POST", path, &body_str),
                &body_str,
            )
            .await?;
        serde_json::from_str(&response).map_err(SerdeError)
    }

    fn auth_headers(&self, method: &str, endpoint: &str, body: &str) -> KucoinAuthHeaders {
        let timestamp = get_timestamp();
        let prehash = format!("{}{}{}{}", timestamp, method.to_uppercase(), endpoint, body);

        let signature = hmac_sha256(&prehash, &self.secret_key);
        let signature = encode_base_64(&signature);

        let passphrase_signed = hmac_sha256(&self.passphrase, &self.secret_key);
        let passphrase_signed = encode_base_64(&passphrase_signed);

        KucoinAuthHeaders {
            kc_api_key: self.api_key.clone(),
            kc_api_sign: signature,
            kc_api_timestamp: timestamp,
            kc_api_passphrase: passphrase_signed,
            kc_api_key_version: 3,
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Auth
// -------------------------------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct KucoinAuthHeaders {
    #[serde(rename = "KC-API-KEY")]
    kc_api_key: String,
    #[serde(rename = "KC-API-SIGN")]
    kc_api_sign: String,
    #[serde(rename = "KC-API-TIMESTAMP")]
    kc_api_timestamp: u64,
    #[serde(rename = "KC-API-PASSPHRASE")]
    kc_api_passphrase: String,
    #[serde(rename = "KC-API-KEY-VERSION")]
    kc_api_key_version: u64,
}

// -------------------------------------------------------------------------------------------------
// Place Order
// -------------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct PublicTokenResponse {
    pub code: String,
    pub data: PublicTokenData,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicTokenData {
    pub token: String,
    pub instance_servers: Vec<InstanceServer>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceServer {
    pub endpoint: String,
    pub encrypt: bool,
    pub protocol: String,
    pub ping_interval: u64,
    pub ping_timeout: u64,
}

// -------------------------------------------------------------------------------------------------
// Place Order
// -------------------------------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct PlaceOrderRequest {
    #[serde(rename = "clientOid")]
    client_order_id: String,
    symbol: String,
    #[serde(rename = "type")]
    r#type: OrderType,
    side: OrderSide,
    size: f64,
}

#[derive(Debug, Deserialize)]
struct PlaceOrderResponse {
    #[serde(rename = "orderId")]
    order_id: String,
}

// -------------------------------------------------------------------------------------------------
// Get Order
// -------------------------------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct GetOrderRequest {
    id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetOrderResponse {
    pub id: String,
    pub client_oid: String,
    pub symbol: String,
    pub r#type: OrderType,
    pub side: OrderSide,
    pub price: String,
    pub size: f64,
    pub fee: f64,
    pub fee_currency: String,
    pub active: bool,
}

// -------------------------------------------------------------------------------------------------
// Generic
// -------------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct KucoinResponse<T> {
    data: T,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum OrderSide {
    Buy,
    Sell,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum OrderType {
    Market,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::exchange_error2::ExchangeError2;
    use crate::exchanges::network::rest::rest_errors::RestError;
    use crate::exchanges::network::rest::rest_http::MockHttpTransport;

    // -------------------------------------------------------------------------
    // get_public_token
    // -------------------------------------------------------------------------

    #[tokio::test]
    async fn get_public_token_returns_token_and_endpoint() {
        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .withf(|url, _ct, _headers, body| {
                url == "https://api.kucoin.com/api/v1/bullet-public" && body.is_empty()
            })
            .returning(|_, _, _: HashMap<String, String>, _| Ok(public_token_response()));

        let client = make_client(mock);
        let (endpoint, token) = client.get_public_token().await.unwrap();

        assert_eq!(token, "abc123token");
        assert_eq!(endpoint, "wss://ws-api.kucoin.com/endpoint");
    }

    #[tokio::test]
    async fn get_public_token_propagates_http_error() {
        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .returning(|_, _, _: HashMap<String, String>, _| Err(http_error()));

        let err = make_client(mock).get_public_token().await.unwrap_err();
        assert!(matches!(err, ExchangeError2::TransportError { .. }));
    }

    #[tokio::test]
    async fn get_public_token_errors_on_bad_json() {
        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .returning(|_, _, _: HashMap<String, String>, _| Ok("not json".to_string()));

        let err = make_client(mock).get_public_token().await.unwrap_err();
        assert!(matches!(err, SerdeError(_)));
    }

    // -------------------------------------------------------------------------
    // place_order
    // -------------------------------------------------------------------------

    #[tokio::test]
    async fn place_order_buy_sends_correct_request_and_returns_order_id() {
        let expected_body = expected_place_order_body("BTC-USDT", "buy", 1.5);

        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .withf(move |url, _ct, headers, body| {
                url == "https://api.kucoin.com/api/v1/hf/orders"
                    && serde_json::from_str::<serde_json::Value>(body).ok()
                        == Some(expected_body.clone())
                    && {
                        assert_auth_headers(headers);
                        true
                    }
            })
            .returning(|_, _, _: KucoinAuthHeaders, _| Ok(place_order_response("order-abc")));

        let order_id = make_client(mock)
            .place_order(TradingPair::new("BTC", "USDT"), 1.5, "cid-1")
            .await
            .unwrap();

        assert_eq!(order_id, "order-abc");
    }

    #[tokio::test]
    async fn place_order_sell_sends_negative_qty_as_positive_size_with_sell_side() {
        let expected_body = expected_place_order_body("BTC-USDT", "sell", 2.0);

        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .withf(move |url, _ct, _headers, body| {
                url == "https://api.kucoin.com/api/v1/hf/orders"
                    && serde_json::from_str::<serde_json::Value>(body).ok()
                        == Some(expected_body.clone())
            })
            .returning(|_, _, _: KucoinAuthHeaders, _| Ok(place_order_response("order-xyz")));

        let order_id = make_client(mock)
            .place_order(TradingPair::new("BTC", "USDT"), -2.0, "cid-1")
            .await
            .unwrap();

        assert_eq!(order_id, "order-xyz");
    }

    #[tokio::test]
    async fn place_order_propagates_http_error() {
        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .returning(|_, _, _: KucoinAuthHeaders, _| Err(http_error()));

        let err = make_client(mock)
            .place_order(TradingPair::new("BTC", "USDT"), 1.0, "cid-1")
            .await
            .unwrap_err();

        assert!(matches!(err, ExchangeError2::TransportError { .. }));
    }

    #[tokio::test]
    async fn place_order_errors_on_bad_json() {
        let mut mock = MockHttpTransport::new();
        mock.expect_post()
            .returning(|_, _, _: KucoinAuthHeaders, _| Ok("not json".to_string()));

        let err = make_client(mock)
            .place_order(TradingPair::new("BTC", "USDT"), 1.0, "cid-1")
            .await
            .unwrap_err();

        assert!(matches!(err, ExchangeError2::SerdeError(_)));
    }

    // -------------------------------------------------------------------------
    // get_order_by_id
    // -------------------------------------------------------------------------

    #[tokio::test]
    async fn get_order_by_id_sends_correct_request_and_returns_order() {
        let expected_query = serde_json::json!({ "id": "order-123" }).to_string();

        let mut mock = MockHttpTransport::new();
        mock.expect_get()
            .withf(move |url, headers, query| {
                url == "https://api.kucoin.com/api/v1/hf/orders/order-123"
                    && query == &expected_query
                    && {
                        assert_auth_headers(headers);
                        true
                    }
            })
            .returning(|_, _: KucoinAuthHeaders, _| Ok(get_order_response("order-123")));

        let order = make_client(mock)
            .get_order_by_id("order-123")
            .await
            .unwrap();

        assert_eq!(order.id, "order-123");
        assert_eq!(order.client_oid, "cid-1");
        assert_eq!(order.symbol, "BTC-USDT");
        assert!(!order.active);
        assert_eq!(order.fee, 1.5);
    }

    #[tokio::test]
    async fn get_order_by_id_propagates_http_error() {
        let mut mock = MockHttpTransport::new();
        mock.expect_get()
            .returning(|_, _: KucoinAuthHeaders, _| Err(http_error()));

        let err = make_client(mock)
            .get_order_by_id("order-123")
            .await
            .unwrap_err();

        assert!(matches!(err, ExchangeError2::TransportError { .. }));
    }

    #[tokio::test]
    async fn get_order_by_id_errors_on_bad_json() {
        let mut mock = MockHttpTransport::new();
        mock.expect_get()
            .returning(|_, _: KucoinAuthHeaders, _| Ok("not json".to_string()));

        let err = make_client(mock)
            .get_order_by_id("order-123")
            .await
            .unwrap_err();

        assert!(matches!(err, ExchangeError2::SerdeError(_)));
    }

    // -------------------------------------------------------------------------
    // Helpers / fixtures
    // -------------------------------------------------------------------------

    fn make_client(mock: MockHttpTransport) -> KucoinPublicClient<MockHttpTransport> {
        KucoinPublicClient::new(
            "key".to_string(),
            "secret".to_string(),
            "passphrase".to_string(),
            PairsConverter::new(&*vec![TradingPair::new("BTC", "USDT")], "-"),
            mock,
        )
    }

    fn http_error() -> RestError {
        RestError::HttpStatus {
            status: 429,
            body: "rate limited".to_string(),
        }
    }

    fn public_token_response() -> String {
        r#"{
            "code": "200000",
            "data": {
                "token": "abc123token",
                "instanceServers": [
                    {
                        "endpoint": "wss://ws-api.kucoin.com/endpoint",
                        "encrypt": true,
                        "protocol": "websocket",
                        "pingInterval": 18000,
                        "pingTimeout": 10000
                    }
                ]
            }
        }"#
        .to_string()
    }

    fn place_order_response(order_id: &str) -> String {
        format!(r#"{{"code":"200000","data":{{"orderId":"{}"}}}}"#, order_id)
    }

    fn expected_place_order_body(symbol: &str, side: &str, size: f64) -> serde_json::Value {
        serde_json::json!({
            "clientOid": "cid-1",
            "symbol": symbol,
            "type": "market",
            "side": side,
            "size": size,
        })
    }

    fn get_order_response(order_id: &str) -> String {
        format!(
            r#"{{
                "code": "200000",
                "data": {{
                    "id": "{id}",
                    "clientOid": "cid-1",
                    "symbol": "BTC-USDT",
                    "type": "market",
                    "side": "buy",
                    "price": "50000.0",
                    "size": 0.5,
                    "fee": 1.5,
                    "feeCurrency": "USDT",
                    "active": false
                }}
            }}"#,
            id = order_id
        )
    }

    fn assert_auth_headers(headers: &KucoinAuthHeaders) {
        assert_eq!(headers.kc_api_key, "key");
        assert_eq!(headers.kc_api_key_version, 3);
        assert!(!headers.kc_api_sign.is_empty());
        assert!(!headers.kc_api_passphrase.is_empty());
        assert!(headers.kc_api_timestamp > 0);
    }
}
