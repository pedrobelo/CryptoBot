use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE};
use reqwest::{Client, Method, StatusCode};
use serde::Serialize;
use serde_json::Value;

use crate::exchanges::network::rest::rest_errors::RestError;
#[cfg(test)]
use mockall::automock;

// ---------------------------------------------------------------------------
// Trait
// ---------------------------------------------------------------------------

#[cfg_attr(test, automock)]
pub trait HttpTransport {
    async fn get<H: Serialize + 'static, Q: Serialize + 'static>(
        &self,
        url: &str,
        headers: H,
        query: Q,
    ) -> Result<String, RestError>;

    async fn post<H: Serialize + 'static, B: Serialize + 'static>(
        &self,
        url: &str,
        content_type: ContentType,
        headers: H,
        body: B,
    ) -> Result<String, RestError>;

    async fn delete<H: Serialize + 'static, Q: Serialize + 'static>(
        &self,
        url: &str,
        headers: H,
        query: Q,
    ) -> Result<String, RestError>;
}

// ---------------------------------------------------------------------------
// ContentType
// ---------------------------------------------------------------------------

pub enum ContentType {
    Json,
    UrlEncoded,
}

// ---------------------------------------------------------------------------
// ReqwestTransport
// ---------------------------------------------------------------------------

pub struct ReqwestTransport {
    client: Client,
}

impl ReqwestTransport {
    pub fn new() -> Result<Self, RestError> {
        let client = Client::builder().build().map_err(RestError::Network)?;
        Ok(Self { client })
    }

    // -----------------------------------------------------------------------
    // Private helpers
    // -----------------------------------------------------------------------

    /// Execute a [`reqwest::RequestBuilder`] and map the response to
    /// `Result<String, RestError>`.
    async fn send(&self, builder: reqwest::RequestBuilder) -> Result<String, RestError> {
        let response = builder.send().await.map_err(RestError::Network)?;

        let status: StatusCode = response.status();
        let body = response.text().await.map_err(RestError::Body)?;

        if status.is_success() {
            Ok(body)
        } else {
            Err(RestError::HttpStatus {
                status: status.as_u16(),
                body,
            })
        }
    }

    /// Serialize any `Serialize` value into a `HeaderMap`.
    /// Panics if the value is not a JSON object or headers are malformed —
    /// callers are expected to pass well-formed header structs/maps.
    fn convert_to_header_map<T: Serialize>(val: T) -> HeaderMap {
        let Value::Object(map) = serde_json::to_value(val).expect("headers must serialize to JSON")
        else {
            panic!("headers must serialize to a JSON object");
        };

        map.into_iter()
            .filter_map(|(k, v)| {
                let key = HeaderName::from_bytes(k.as_bytes()).ok()?;
                let val = HeaderValue::from_str(v.as_str()?).ok()?;
                Some((key, val))
            })
            .collect()
    }
}

impl HttpTransport for ReqwestTransport {
    async fn get<H: Serialize + 'static, Q: Serialize + 'static>(
        &self,
        url: &str,
        headers: H,
        query: Q,
    ) -> Result<String, RestError> {
        let builder = self
            .client
            .request(Method::GET, url)
            .headers(Self::convert_to_header_map(headers))
            .query(&query);
        self.send(builder).await
    }

    async fn post<H: Serialize + 'static, B: Serialize + 'static>(
        &self,
        url: &str,
        content_type: ContentType,
        headers: H,
        body: B,
    ) -> Result<String, RestError> {
        let mut header_map = Self::convert_to_header_map(headers);

        let (content_type_value, serialized_body) = match content_type {
            ContentType::Json => (
                HeaderValue::from_static("application/json"),
                serde_json::to_string(&body).expect("failed to serialize body as JSON"),
            ),
            ContentType::UrlEncoded => (
                HeaderValue::from_static("application/x-www-form-urlencoded"),
                serde_urlencoded::to_string(&body)
                    .expect("failed to serialize body as URL-encoded"),
            ),
        };
        header_map.insert(CONTENT_TYPE, content_type_value);

        let builder = self
            .client
            .request(Method::POST, url)
            .headers(header_map)
            .body(serialized_body);
        self.send(builder).await
    }

    async fn delete<H: Serialize + 'static, Q: Serialize + 'static>(
        &self,
        url: &str,
        headers: H,
        query: Q,
    ) -> Result<String, RestError> {
        let builder = self
            .client
            .request(Method::DELETE, url)
            .headers(Self::convert_to_header_map(headers))
            .query(&query);
        self.send(builder).await
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use wiremock::matchers::{body_string, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    // ------------------------------------------------------------------
    // Helpers
    // ------------------------------------------------------------------

    async fn setup() -> (MockServer, ReqwestTransport) {
        let server = MockServer::start().await;
        let transport = ReqwestTransport::new().expect("failed to build transport");
        (server, transport)
    }

    fn url(server: &MockServer, p: &str) -> String {
        format!("{}{}", server.uri(), p)
    }

    // ------------------------------------------------------------------
    // GET
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn get_returns_response_body() {
        let (server, transport) = setup().await;

        Mock::given(method("GET"))
            .and(path("/ping"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"pong":true}"#))
            .mount(&server)
            .await;

        let body = transport
            .get(
                &url(&server, "/ping"),
                HashMap::<String, String>::new(),
                HashMap::<String, String>::new(),
            )
            .await
            .unwrap();

        assert_eq!(body, r#"{"pong":true}"#);
    }

    #[tokio::test]
    async fn get_sends_query_params() {
        let (server, transport) = setup().await;

        Mock::given(method("GET"))
            .and(path("/search"))
            .and(query_param("symbol", "BTCUSDT"))
            .and(query_param("limit", "10"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .mount(&server)
            .await;

        let query = HashMap::from([
            ("symbol".to_string(), "BTCUSDT".to_string()),
            ("limit".to_string(), "10".to_string()),
        ]);

        transport
            .get(
                &url(&server, "/search"),
                HashMap::<String, String>::new(),
                query,
            )
            .await
            .unwrap();

        // wiremock asserts the mock was matched — test fails if params weren't sent
    }

    #[tokio::test]
    async fn get_sends_extra_headers() {
        let (server, transport) = setup().await;

        Mock::given(method("GET"))
            .and(path("/secure"))
            .and(header("x-api-key", "secret"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .mount(&server)
            .await;

        let headers = HashMap::from([("x-api-key".to_string(), "secret".to_string())]);

        transport
            .get(
                &url(&server, "/secure"),
                headers,
                HashMap::<String, String>::new(),
            )
            .await
            .unwrap();
    }

    // ------------------------------------------------------------------
    // POST
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn post_sends_json_body_and_content_type() {
        let (server, transport) = setup().await;

        // The body passed is a pre-serialized JSON string, so when
        // ReqwestTransport re-serializes it via serde_json it becomes a
        // JSON string literal (quoted). Use a proper map instead.
        let body = HashMap::from([
            ("symbol".to_string(), "BTCUSDT".to_string()),
            ("qty".to_string(), "1".to_string()),
        ]);

        Mock::given(method("POST"))
            .and(path("/order"))
            .and(header("content-type", "application/json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"id":"99"}"#))
            .mount(&server)
            .await;

        let response = transport
            .post(
                &url(&server, "/order"),
                ContentType::Json,
                HashMap::<String, String>::new(),
                body,
            )
            .await
            .unwrap();

        assert_eq!(response, r#"{"id":"99"}"#);
    }

    #[tokio::test]
    async fn post_sends_url_encoded_body_and_content_type() {
        let (server, transport) = setup().await;

        Mock::given(method("POST"))
            .and(path("/order"))
            .and(header("content-type", "application/x-www-form-urlencoded"))
            .and(body_string("symbol=BTCUSDT&qty=1"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"id":"99"}"#))
            .mount(&server)
            .await;

        // Use an indexmap/vec of tuples to guarantee key order in URL encoding
        let body = vec![
            ("symbol".to_string(), "BTCUSDT".to_string()),
            ("qty".to_string(), "1".to_string()),
        ];

        let response = transport
            .post(
                &url(&server, "/order"),
                ContentType::UrlEncoded,
                HashMap::<String, String>::new(),
                body,
            )
            .await
            .unwrap();

        assert_eq!(response, r#"{"id":"99"}"#);
    }

    // ------------------------------------------------------------------
    // DELETE
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn delete_sends_query_params() {
        let (server, transport) = setup().await;

        Mock::given(method("DELETE"))
            .and(path("/order"))
            .and(query_param("id", "42"))
            .respond_with(ResponseTemplate::new(200).set_body_string("deleted"))
            .mount(&server)
            .await;

        let query = HashMap::from([("id".to_string(), "42".to_string())]);

        let body = transport
            .delete(
                &url(&server, "/order"),
                HashMap::<String, String>::new(),
                query,
            )
            .await
            .unwrap();

        assert_eq!(body, "deleted");
    }

    // ------------------------------------------------------------------
    // Error handling
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn non_2xx_yields_http_status_error() {
        let (server, transport) = setup().await;

        Mock::given(method("POST"))
            .and(path("/order"))
            .respond_with(ResponseTemplate::new(429).set_body_string("rate limited"))
            .mount(&server)
            .await;

        let err = transport
            .post(
                &url(&server, "/order"),
                ContentType::Json,
                HashMap::<String, String>::new(),
                HashMap::<String, String>::new(),
            )
            .await
            .unwrap_err();

        match err {
            RestError::HttpStatus { status, body } => {
                assert_eq!(status, 429);
                assert_eq!(body, "rate limited");
            }
            other => panic!("expected HttpStatus, got: {other:?}"),
        }
    }

    #[tokio::test]
    async fn network_error_on_unreachable_host() {
        let transport = ReqwestTransport::new().unwrap();

        // Port 1 is conventionally not bound to anything
        let err = transport
            .get(
                "http://127.0.0.1:1/nope",
                HashMap::<String, String>::new(),
                HashMap::<String, String>::new(),
            )
            .await
            .unwrap_err();

        assert!(matches!(err, RestError::Network(_)));
    }
}
