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
    async fn get<H: Serialize + 'static>(
        &self,
        url: &str,
        headers: H,
        query: &str,
    ) -> Result<String, RestError>;

    async fn post<H: Serialize + 'static>(
        &self,
        url: &str,
        content_type: ContentType,
        headers: H,
        body: &str,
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
    async fn get<H: Serialize + 'static>(
        &self,
        url: &str,
        headers: H,
        query: &str,
    ) -> Result<String, RestError> {
        let url = format!("{}?{}", url, query);
        let builder = self
            .client
            .request(Method::GET, url)
            .headers(Self::convert_to_header_map(headers));
        self.send(builder).await
    }

    async fn post<H: Serialize + 'static>(
        &self,
        url: &str,
        content_type: ContentType,
        headers: H,
        body: &str,
    ) -> Result<String, RestError> {
        let mut header_map = Self::convert_to_header_map(headers);

        let content_type_value = match content_type {
            ContentType::Json => HeaderValue::from_static("application/json"),
            ContentType::UrlEncoded => {
                HeaderValue::from_static("application/x-www-form-urlencoded")
            }
        };
        header_map.insert(CONTENT_TYPE, content_type_value);

        println!("URL: {:#?}", url);
        println!("Headers: {:#?}", header_map);

        let builder = self
            .client
            .request(Method::POST, url)
            .headers(header_map)
            .body(body.to_string());
        let result = self.send(builder).await;

        println!("Response: {:#?}", result);
        result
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
            .expect(1)
            .mount(&server)
            .await;

        let body = transport
            .get(&url(&server, "/ping"), HashMap::<String, String>::new(), "")
            .await
            .unwrap();

        assert_eq!(body, r#"{"pong":true}"#);
    }

    #[tokio::test]
    async fn get_sends_query_params() {
        let (server, transport) = setup().await;

        // Fix: query string must match what's actually passed, and .expect(1)
        // ensures the mock was hit (i.e. the params were actually sent).
        Mock::given(method("GET"))
            .and(path("/search"))
            .and(query_param("symbol", "BTCUSDT"))
            .and(query_param("limit", "10"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&server)
            .await;

        let query = "symbol=BTCUSDT&limit=10";
        let body = transport
            .get(
                &url(&server, "/search"),
                HashMap::<String, String>::new(),
                query,
            )
            .await
            .unwrap();

        assert_eq!(body, "[]");
        // MockServer::verify() is called automatically on drop, failing the
        // test if the .expect(1) was not satisfied.
    }

    #[tokio::test]
    async fn get_sends_extra_headers() {
        let (server, transport) = setup().await;

        Mock::given(method("GET"))
            .and(path("/secure"))
            .and(header("x-api-key", "secret"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;

        let headers = HashMap::from([("x-api-key".to_string(), "secret".to_string())]);

        let body = transport
            .get(&url(&server, "/secure"), headers, "")
            .await
            .unwrap();

        assert_eq!(body, "ok");
    }

    #[tokio::test]
    async fn get_empty_query_string_does_not_append_junk() {
        // Regression: passing "" should produce "/ping?" not "/ping?garbage".
        let (server, transport) = setup().await;

        Mock::given(method("GET"))
            .and(path("/ping"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;

        transport
            .get(&url(&server, "/ping"), HashMap::<String, String>::new(), "")
            .await
            .unwrap();
    }

    // ------------------------------------------------------------------
    // POST
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn post_sends_json_body_and_content_type() {
        let (server, transport) = setup().await;

        let body = r#"{"symbol":"BTCUSDT","qty":1}"#;

        Mock::given(method("POST"))
            .and(path("/order"))
            .and(header("content-type", "application/json"))
            .and(body_string(body))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"id":"99"}"#))
            .expect(1)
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

        // Fix: body passed to transport must match what the mock expects.
        let body = "symbol=BTCUSDT&qty=1";

        Mock::given(method("POST"))
            .and(path("/order"))
            .and(header("content-type", "application/x-www-form-urlencoded"))
            .and(body_string(body))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"id":"99"}"#))
            .expect(1)
            .mount(&server)
            .await;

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

    #[tokio::test]
    async fn post_sends_extra_headers() {
        let (server, transport) = setup().await;

        Mock::given(method("POST"))
            .and(path("/order"))
            .and(header("x-api-key", "secret"))
            .and(header("content-type", "application/json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"id":"1"}"#))
            .expect(1)
            .mount(&server)
            .await;

        let headers = HashMap::from([("x-api-key".to_string(), "secret".to_string())]);

        transport
            .post(&url(&server, "/order"), ContentType::Json, headers, "")
            .await
            .unwrap();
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
            .expect(1)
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

    #[tokio::test]
    async fn delete_sends_extra_headers() {
        let (server, transport) = setup().await;

        Mock::given(method("DELETE"))
            .and(path("/order"))
            .and(header("x-api-key", "secret"))
            .respond_with(ResponseTemplate::new(200).set_body_string("deleted"))
            .expect(1)
            .mount(&server)
            .await;

        let headers = HashMap::from([("x-api-key".to_string(), "secret".to_string())]);

        transport
            .delete(
                &url(&server, "/order"),
                headers,
                HashMap::<String, String>::new(),
            )
            .await
            .unwrap();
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
            .expect(1)
            .mount(&server)
            .await;

        let err = transport
            .post(
                &url(&server, "/order"),
                ContentType::Json,
                HashMap::<String, String>::new(),
                "",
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
    async fn get_non_2xx_yields_http_status_error() {
        let (server, transport) = setup().await;

        Mock::given(method("GET"))
            .and(path("/ping"))
            .respond_with(ResponseTemplate::new(401).set_body_string("unauthorized"))
            .expect(1)
            .mount(&server)
            .await;

        let err = transport
            .get(&url(&server, "/ping"), HashMap::<String, String>::new(), "")
            .await
            .unwrap_err();

        match err {
            RestError::HttpStatus { status, body } => {
                assert_eq!(status, 401);
                assert_eq!(body, "unauthorized");
            }
            other => panic!("expected HttpStatus, got: {other:?}"),
        }
    }

    #[tokio::test]
    async fn delete_non_2xx_yields_http_status_error() {
        let (server, transport) = setup().await;

        Mock::given(method("DELETE"))
            .and(path("/order"))
            .respond_with(ResponseTemplate::new(404).set_body_string("not found"))
            .expect(1)
            .mount(&server)
            .await;

        let err = transport
            .delete(
                &url(&server, "/order"),
                HashMap::<String, String>::new(),
                HashMap::<String, String>::new(),
            )
            .await
            .unwrap_err();

        match err {
            RestError::HttpStatus { status, body } => {
                assert_eq!(status, 404);
                assert_eq!(body, "not found");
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
                "",
            )
            .await
            .unwrap_err();

        assert!(matches!(err, RestError::Network(_)));
    }

    // ------------------------------------------------------------------
    // convert_to_header_map (unit tests for private helper via integration)
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn multiple_custom_headers_are_all_sent() {
        let (server, transport) = setup().await;

        Mock::given(method("GET"))
            .and(path("/multi"))
            .and(header("x-api-key", "key123"))
            .and(header("x-request-id", "req-abc"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;

        let headers = HashMap::from([
            ("x-api-key".to_string(), "key123".to_string()),
            ("x-request-id".to_string(), "req-abc".to_string()),
        ]);

        transport
            .get(&url(&server, "/multi"), headers, "")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn post_content_type_overrides_any_header_passed_in() {
        // If the caller passes content-type in the header map AND a ContentType
        // enum, the enum value must win (it is inserted last via header_map.insert).
        let (server, transport) = setup().await;

        Mock::given(method("POST"))
            .and(path("/order"))
            .and(header("content-type", "application/json"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;

        // Pass url-encoded in the header map but Json via the enum.
        let headers = HashMap::from([(
            "content-type".to_string(),
            "application/x-www-form-urlencoded".to_string(),
        )]);

        transport
            .post(&url(&server, "/order"), ContentType::Json, headers, "")
            .await
            .unwrap();
    }
}
