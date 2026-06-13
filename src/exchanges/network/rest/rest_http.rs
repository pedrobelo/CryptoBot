use anyhow::{bail, Result};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE};
use reqwest::{Client, Method, StatusCode};
use serde::Serialize;
use serde_json::Value;

#[cfg(test)]
use mockall::automock;

// -------------------------------------------------------------------------------------------------
// Trait
// -------------------------------------------------------------------------------------------------

#[cfg_attr(test, automock)]
pub trait HttpTransport {
    fn get<H: Serialize + Send + 'static>(
        &self,
        url: &str,
        headers: H,
    ) -> impl Future<Output = Result<String>> + Send;

    fn post<H: Serialize + Send + 'static>(
        &self,
        url: &str,
        content_type: ContentType,
        headers: H,
        body: &str,
    ) -> impl Future<Output = Result<String>> + Send;
}

// -------------------------------------------------------------------------------------------------
// ContentType
// -------------------------------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
pub enum ContentType {
    Json,
    UrlEncoded,
}

// -------------------------------------------------------------------------------------------------
// ReqwestTransport
// -------------------------------------------------------------------------------------------------

#[derive(Clone)]
pub struct ReqwestTransport {
    client: Client,
}

impl ReqwestTransport {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: Client::builder().build()?,
        })
    }

    // -----------------------------------------------------------------------
    // Private helpers
    // -----------------------------------------------------------------------

    async fn send(&self, builder: reqwest::RequestBuilder) -> Result<String> {
        let response = builder.send().await?;

        let status: StatusCode = response.status();
        let body = response.text().await?;

        if status.is_success() {
            Ok(body)
        } else {
            bail!(
                "Http call failed with status code {:#?}. Response: {:#?}",
                status,
                body
            );
        }
    }

    fn convert_to_header_map<T: Serialize>(val: T) -> HeaderMap {
        let Value::Object(map) = serde_json::to_value(val).expect("Headers must serialize to JSON")
        else {
            panic!("Headers must serialize to a JSON object");
        };
        assert!(
            !map.contains_key("content-type"),
            "Headers should not specify content-type but did {map:#?}"
        );

        map.into_iter()
            .map(|(k, v)| {
                let key = HeaderName::from_bytes(k.as_bytes())
                    .unwrap_or_else(|_| panic!("Invalid header name: {k:?}"));
                let str_val = match v {
                    Value::String(s) => s,
                    other => other.to_string(), // numbers/bools become their JSON representation
                };
                let val = HeaderValue::from_str(&str_val)
                    .unwrap_or_else(|_| panic!("Invalid header value for {k:?}: {str_val:?}"));
                (key, val)
            })
            .collect()
    }
}

impl HttpTransport for ReqwestTransport {
    async fn get<H: Serialize + 'static>(&self, url: &str, headers: H) -> Result<String> {
        let header_map = Self::convert_to_header_map(headers);

        let builder = self.client.request(Method::GET, url).headers(header_map);
        let response = self.send(builder).await;

        response
    }

    async fn post<H: Serialize + 'static>(
        &self,
        url: &str,
        content_type: ContentType,
        headers: H,
        body: &str,
    ) -> Result<String> {
        let mut header_map = Self::convert_to_header_map(headers);

        let content_type_value = match content_type {
            ContentType::Json => HeaderValue::from_static("application/json"),
            ContentType::UrlEncoded => {
                HeaderValue::from_static("application/x-www-form-urlencoded")
            }
        };
        header_map.insert(CONTENT_TYPE, content_type_value);

        let builder = self
            .client
            .request(Method::POST, url)
            .headers(header_map)
            .body(body.to_string());
        let result = self.send(builder).await;

        result
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::network::rest::rest_http::ContentType::{Json, UrlEncoded};
    use std::collections::HashMap;
    use wiremock::matchers::{body_string, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    // ------------------------------------------------------------------
    // Helpers
    // ------------------------------------------------------------------

    const GET: &str = "GET";
    const POST: &str = "POST";

    const DUMMY_PATH: &str = "/dummy_path";
    const DUMMY_BODY: &str = r#"{"symbol":"BTCUSDT","qty":1}"#;
    const DUMMY_RESPONSE: &str = r#"{"id":"1"}"#;
    const DUMMY_ERROR_MESSAGE: &str = "dummy error!";

    const DUMMY_HEADER_KEY_1: &str = "dummy-header-key-1";
    const DUMMY_HEADER_VALUE_1: &str = "dummy-header-value-1";
    const DUMMY_HEADER_KEY_2: &str = "dummy-header-key-2";
    const DUMMY_HEADER_VALUE_2: &str = "dummy-header-value-2";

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

        Mock::given(method(GET))
            .and(path(DUMMY_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_string(DUMMY_RESPONSE))
            .expect(1)
            .mount(&server)
            .await;

        let body = transport
            .get(&url(&server, DUMMY_PATH), HashMap::<String, String>::new())
            .await
            .unwrap();

        assert_eq!(body, DUMMY_RESPONSE);
    }

    #[tokio::test]
    async fn get_multiple_custom_headers_are_all_sent() {
        let (server, transport) = setup().await;

        Mock::given(method(GET))
            .and(path(DUMMY_PATH))
            .and(header(DUMMY_HEADER_KEY_1, DUMMY_HEADER_VALUE_1))
            .and(header(DUMMY_HEADER_KEY_2, DUMMY_HEADER_VALUE_2))
            .respond_with(ResponseTemplate::new(200).set_body_string(DUMMY_RESPONSE))
            .expect(1)
            .mount(&server)
            .await;

        let headers = HashMap::from([
            (DUMMY_HEADER_KEY_1, DUMMY_HEADER_VALUE_1),
            (DUMMY_HEADER_KEY_2, DUMMY_HEADER_VALUE_2),
        ]);
        transport
            .get(&url(&server, DUMMY_PATH), headers)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn get_non_2xx_yields_http_status_error() {
        let (server, transport) = setup().await;

        Mock::given(method(GET))
            .and(path(DUMMY_PATH))
            .respond_with(ResponseTemplate::new(429).set_body_string(DUMMY_ERROR_MESSAGE))
            .expect(1)
            .mount(&server)
            .await;

        let err = transport
            .get(&url(&server, DUMMY_PATH), HashMap::<String, String>::new())
            .await
            .unwrap_err();

        let msg = format!("{err}");
        assert!(msg.contains("429"), "Expected 429 in error, got: {msg}");
        assert!(
            msg.contains(DUMMY_ERROR_MESSAGE),
            "Expected '{DUMMY_ERROR_MESSAGE}' in error, got: {msg}"
        );
    }

    #[tokio::test]
    async fn get_network_error_on_unreachable_host() {
        let transport = ReqwestTransport::new().unwrap();

        let err = transport
            .get("http://127.0.0.1:1/nope", HashMap::<String, String>::new())
            .await
            .unwrap_err();

        let expected_msg = "error sending request for url (http://127.0.0.1:1/nope)";
        let msg = format!("{err}");
        assert!(
            msg.contains(expected_msg),
            "Expected [{expected_msg}] in error, got: [{msg}]"
        );
    }

    #[tokio::test]
    #[should_panic(expected = "Headers should not specify content-type but did")]
    async fn get_content_type_overrides_any_header_passed_in() {
        let (server, transport) = setup().await;

        let headers = HashMap::from([(
            "content-type".to_string(),
            "application/x-www-form-urlencoded".to_string(),
        )]);
        transport
            .get(&url(&server, DUMMY_PATH), headers)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn get_numeric_header_value_is_sent_correctly() {
        let (server, transport) = setup().await;

        Mock::given(method(GET))
            .and(path(DUMMY_PATH))
            .and(header("x-request-id", "42"))
            .respond_with(ResponseTemplate::new(200).set_body_string(DUMMY_RESPONSE))
            .expect(1)
            .mount(&server)
            .await;

        transport
            .get(&url(&server, DUMMY_PATH), NumericHeaders { request_id: 42 })
            .await
            .unwrap();
    }

    // ------------------------------------------------------------------
    // POST
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn post_sends_json_body_and_content_type() {
        post_sends_body_and_content_type(Json).await;
    }

    #[tokio::test]
    async fn post_sends_url_encoded_body_and_content_type() {
        post_sends_body_and_content_type(UrlEncoded).await;
    }

    async fn post_sends_body_and_content_type(content_type: ContentType) {
        let (server, transport) = setup().await;

        let content_type_str = match content_type {
            Json => "application/json",
            UrlEncoded => "application/x-www-form-urlencoded",
        };

        Mock::given(method(POST))
            .and(path(DUMMY_PATH))
            .and(header("content-type", content_type_str))
            .and(body_string(DUMMY_BODY))
            .respond_with(ResponseTemplate::new(200).set_body_string(DUMMY_RESPONSE))
            .expect(1)
            .mount(&server)
            .await;

        let response = transport
            .post(
                &url(&server, DUMMY_PATH),
                content_type,
                HashMap::<String, String>::new(),
                DUMMY_BODY,
            )
            .await
            .unwrap();

        assert_eq!(response, DUMMY_RESPONSE);
    }

    #[tokio::test]
    async fn post_sends_extra_headers() {
        let (server, transport) = setup().await;

        Mock::given(method(POST))
            .and(path(DUMMY_PATH))
            .and(header(DUMMY_HEADER_KEY_1, DUMMY_HEADER_VALUE_1))
            .and(header(DUMMY_HEADER_KEY_2, DUMMY_HEADER_VALUE_2))
            .and(header("content-type", "application/json"))
            .and(body_string(DUMMY_BODY))
            .respond_with(ResponseTemplate::new(200).set_body_string(DUMMY_RESPONSE))
            .expect(1)
            .mount(&server)
            .await;

        let headers = HashMap::from([
            (DUMMY_HEADER_KEY_1, DUMMY_HEADER_VALUE_1),
            (DUMMY_HEADER_KEY_2, DUMMY_HEADER_VALUE_2),
        ]);
        transport
            .post(&url(&server, DUMMY_PATH), Json, headers, DUMMY_BODY)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn post_sends_empty_body() {
        let (server, transport) = setup().await;

        Mock::given(method(POST))
            .and(path(DUMMY_PATH))
            .and(header("content-type", "application/json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(DUMMY_RESPONSE))
            .expect(1)
            .mount(&server)
            .await;

        transport
            .post(
                &url(&server, DUMMY_PATH),
                Json,
                HashMap::<String, String>::new(),
                "",
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn non_2xx_yields_http_status_error() {
        let (server, transport) = setup().await;

        Mock::given(method(POST))
            .and(path(DUMMY_PATH))
            .respond_with(ResponseTemplate::new(429).set_body_string(DUMMY_ERROR_MESSAGE))
            .expect(1)
            .mount(&server)
            .await;

        let err = transport
            .post(
                &url(&server, DUMMY_PATH),
                Json,
                HashMap::<String, String>::new(),
                "",
            )
            .await
            .unwrap_err();

        let msg = format!("{err}");
        assert!(msg.contains("429"), "Expected 429 in error, got: {msg}");
        assert!(
            msg.contains(DUMMY_ERROR_MESSAGE),
            "Expected '{DUMMY_ERROR_MESSAGE}' in error, got: {msg}"
        );
    }

    #[tokio::test]
    async fn post_network_error_on_unreachable_host() {
        let transport = ReqwestTransport::new().unwrap();

        let err = transport
            .get("http://127.0.0.1:1/nope", HashMap::<String, String>::new())
            .await
            .unwrap_err();

        let expected_msg = "error sending request for url (http://127.0.0.1:1/nope)";
        let msg = format!("{err}");
        assert!(
            msg.contains(expected_msg),
            "Expected [{expected_msg}] in error, got: [{msg}]"
        );
    }

    #[tokio::test]
    #[should_panic(expected = "Headers should not specify content-type but did")]
    async fn post_content_type_overrides_any_header_passed_in() {
        let (server, transport) = setup().await;

        let headers = HashMap::from([(
            "content-type".to_string(),
            "application/x-www-form-urlencoded".to_string(),
        )]);
        transport
            .post(&url(&server, DUMMY_PATH), Json, headers, "")
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn post_numeric_header_value_is_sent_correctly() {
        let (server, transport) = setup().await;

        Mock::given(method(POST))
            .and(path(DUMMY_PATH))
            .and(header("x-request-id", "42"))
            .respond_with(ResponseTemplate::new(200).set_body_string(DUMMY_RESPONSE))
            .expect(1)
            .mount(&server)
            .await;

        transport
            .post(
                &url(&server, DUMMY_PATH),
                Json,
                NumericHeaders { request_id: 42 },
                "",
            )
            .await
            .unwrap();
    }

    #[derive(Serialize)]
    struct NumericHeaders {
        #[serde(rename = "x-request-id")]
        request_id: u64,
    }
}
