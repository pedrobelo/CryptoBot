use crate::exchanges::exchange_error2::ExchangeError2;
use crate::exchanges::exchange_error2::ExchangeError2::SerdeError;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use serde::Deserialize;
use std::collections::HashMap;

// todo: revise

const KUCOIN_BASE_URL: &str = "https://api.kucoin.com";

// ---------------------------------------------------------------------------
// Response types
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------

pub struct KucoinPublicClient<T: HttpTransport> {
    transport: T,
}

impl<T: HttpTransport> KucoinPublicClient<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    /// `POST /api/v1/bullet-public`
    ///
    /// Returns the WebSocket token and available instance servers.
    /// No authentication required.
    pub async fn get_public_token(&self) -> Result<PublicTokenData, ExchangeError2> {
        let url = format!("{}/api/v1/bullet-public", KUCOIN_BASE_URL);

        let raw = self
            .transport
            .post(&url, HashMap::new(), String::new())
            .await?;

        let parsed: PublicTokenResponse = serde_json::from_str(&raw).map_err(SerdeError)?;

        Ok(parsed.data)
    }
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
    use mockall::predicate::*;

    fn make_valid_response() -> String {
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

    #[tokio::test]
    async fn get_public_token_returns_token_on_success() {
        let mut mock = MockHttpTransport::new();

        mock.expect_post()
            .with(
                eq("https://api.kucoin.com/api/v1/bullet-public"),
                always(),
                eq(String::new()),
            )
            .returning(|_, _, _| Ok(make_valid_response()));

        let client = KucoinPublicClient::new(mock);
        let data = client.get_public_token().await.unwrap();

        assert_eq!(data.token, "abc123token");
        assert_eq!(data.instance_servers.len(), 1);
        assert_eq!(
            data.instance_servers[0].endpoint,
            "wss://ws-api.kucoin.com/endpoint"
        );
    }

    #[tokio::test]
    async fn get_public_token_propagates_http_error() {
        let mut mock = MockHttpTransport::new();

        mock.expect_post().returning(|_, _, _| {
            Err::<String, RestError>(RestError::HttpStatus {
                status: 429,
                body: "rate limited".to_string(),
            })
        });

        let client = KucoinPublicClient::new(mock);
        let err = client.get_public_token().await.unwrap_err();

        assert!(matches!(err, ExchangeError2::TransportError { .. }));
    }

    #[tokio::test]
    async fn get_public_token_errors_on_bad_json() {
        let mut mock = MockHttpTransport::new();

        mock.expect_post()
            .returning(|_, _, _| Ok("not json".to_string()));

        let client = KucoinPublicClient::new(mock);
        let err = client.get_public_token().await.unwrap_err();

        assert!(matches!(err, SerdeError(_)));
    }
}
