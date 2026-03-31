use async_trait::async_trait;
use reqwest::{Client, Method, StatusCode};
use std::collections::HashMap;

use crate::exchanges::network::rest::rest_errors::RestError;
#[cfg(test)]
use mockall::automock;

// todo: revise

// ---------------------------------------------------------------------------
// Trait
// ---------------------------------------------------------------------------

/// A thin, async HTTP abstraction.
///
/// Every method receives:
/// - `url`     – absolute URL
/// - `headers` – extra headers merged on top of any defaults
/// - `query`   – URL query parameters (GET / DELETE) or body payload (POST)
///
/// Implementors must be `Send + Sync` so they can be shared across threads
/// and stored behind `Arc<dyn HttpTransport>` if needed.
#[cfg_attr(test, automock)]
#[async_trait]
pub trait HttpTransport: Send + Sync {
    async fn get(
        &self,
        url: &str,
        headers: HashMap<String, String>,
        query: HashMap<String, String>,
    ) -> Result<String, RestError>;

    async fn post(
        &self,
        url: &str,
        headers: HashMap<String, String>,
        body: String,
    ) -> Result<String, RestError>;

    async fn delete(
        &self,
        url: &str,
        headers: HashMap<String, String>,
        query: HashMap<String, String>,
    ) -> Result<String, RestError>;
}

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

    /// Execute any [`reqwest::RequestBuilder`] and map the response to
    /// `Result<String, RestError>`.
    async fn send(
        &self,
        mut builder: reqwest::RequestBuilder,
        headers: HashMap<String, String>,
    ) -> Result<String, RestError> {
        for (k, v) in headers {
            builder = builder.header(k, v);
        }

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
}

#[async_trait]
impl HttpTransport for ReqwestTransport {
    async fn get(
        &self,
        url: &str,
        headers: HashMap<String, String>,
        query: HashMap<String, String>,
    ) -> Result<String, RestError> {
        let builder = self.client.request(Method::GET, url).query(&query);
        self.send(builder, headers).await
    }

    async fn post(
        &self,
        url: &str,
        headers: HashMap<String, String>,
        body: String,
    ) -> Result<String, RestError> {
        let builder = self
            .client
            .request(Method::POST, url)
            .header("Content-Type", "application/json")
            .body(body);
        self.send(builder, headers).await
    }

    async fn delete(
        &self,
        url: &str,
        headers: HashMap<String, String>,
        query: HashMap<String, String>,
    ) -> Result<String, RestError> {
        let builder = self.client.request(Method::DELETE, url).query(&query);
        self.send(builder, headers).await
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{body_string, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    // ------------------------------------------------------------------
    // Helpers
    // ------------------------------------------------------------------

    /// Spin up a fresh MockServer and a ReqwestTransport pointed at it.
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
            .get(&url(&server, "/ping"), HashMap::new(), HashMap::new())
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

        let mut query = HashMap::new();
        query.insert("symbol".into(), "BTCUSDT".into());
        query.insert("limit".into(), "10".into());

        transport
            .get(&url(&server, "/search"), HashMap::new(), query)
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

        let mut headers = HashMap::new();
        headers.insert("x-api-key".into(), "secret".into());

        transport
            .get(&url(&server, "/secure"), headers, HashMap::new())
            .await
            .unwrap();
    }

    // ------------------------------------------------------------------
    // POST
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn post_sends_json_body_and_content_type() {
        let (server, transport) = setup().await;

        Mock::given(method("POST"))
            .and(path("/order"))
            .and(header("content-type", "application/json"))
            .and(body_string(r#"{"symbol":"BTCUSDT","qty":1}"#))
            .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"id":"99"}"#))
            .mount(&server)
            .await;

        let body = transport
            .post(
                &url(&server, "/order"),
                HashMap::new(),
                r#"{"symbol":"BTCUSDT","qty":1}"#.to_string(),
            )
            .await
            .unwrap();

        assert_eq!(body, r#"{"id":"99"}"#);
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

        let mut query = HashMap::new();
        query.insert("id".into(), "42".into());

        let body = transport
            .delete(&url(&server, "/order"), HashMap::new(), query)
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
            .post(&url(&server, "/order"), HashMap::new(), String::new())
            .await
            .unwrap_err();

        match err {
            RestError::HttpStatus { status, body } => {
                assert_eq!(status, 429);
                assert_eq!(body, "rate limited");
            }
            other => panic!("expected HttpStatus, got: {other}"),
        }
    }

    #[tokio::test]
    async fn network_error_on_unreachable_host() {
        let transport = ReqwestTransport::new().unwrap();

        // Port 1 is conventionally not bound to anything
        let err = transport
            .get("http://127.0.0.1:1/nope", HashMap::new(), HashMap::new())
            .await
            .unwrap_err();

        assert!(matches!(err, RestError::Network(_)));
    }
}
