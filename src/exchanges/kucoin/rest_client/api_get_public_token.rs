use crate::exchanges::kucoin::kucoin_rest_client::InstanceServer;
use crate::exchanges::kucoin::rest_client::common::KUCOIN_BASE_URL;
use crate::exchanges::kucoin::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::{ContentType, HttpTransport};
use anyhow::{anyhow, Result};
use serde::Deserialize;
use std::collections::HashMap;

impl<T: HttpTransport> RestClient<T> {
    pub async fn get_public_token(&self) -> Result<(String, String)> {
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

        let parsed: PublicTokenResponse = serde_json::from_str(&raw)?;

        if parsed.code != "200000" {
            return Err(anyhow!("KuCoin API error: code {}", parsed.code));
        }

        let server = parsed
            .data
            .instance_servers
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("Missing instance servers"))?;
        Ok((server.endpoint, parsed.data.token))
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::network::rest::rest_http::ContentType::Json;
    use crate::exchanges::network::rest::rest_http::MockHttpTransport;
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_post, mock_post_bad_json, mock_post_blind_return, mock_post_error,
    };
    use crate::exchanges::types::TradingPair;
    use crate::exchanges::utils::pairs_converter::PairsConverter;

    #[tokio::test]
    async fn get_public_token_single_instance_returns_token_and_endpoint() {
        let mock = setup_post_proper_response(1);

        let client = make_client(mock);
        let (endpoint, token) = client.get_public_token().await.unwrap();

        assert_eq!(token, "abc123token");
        assert_eq!(endpoint, "wss://ws-api.kucoin.com/endpoint0");
    }

    #[tokio::test]
    async fn get_public_token_double_instance_returns_first_token_and_endpoint() {
        let mock = setup_post_proper_response(2);

        let client = make_client(mock);
        let (endpoint, token) = client.get_public_token().await.unwrap();

        assert_eq!(token, "abc123token");
        assert_eq!(endpoint, "wss://ws-api.kucoin.com/endpoint0");
    }

    #[tokio::test]
    async fn get_public_token_empty_instances_returns_err() {
        let mock = setup_post_proper_response(0);

        let client = make_client(mock);
        let err = client.get_public_token().await.unwrap_err();

        assert_eq!(err.to_string(), "Missing instance servers");
    }

    #[tokio::test]
    async fn get_public_token_errors_on_non_success_code() {
        let response = r#"{
            "code": "400100",
            "data": {
                "token": "abc123token",
                "instanceServers": []
            }
        }"#;

        let mock = mock_post_blind_return::<HashMap<String, String>>(response.to_string());

        let err = make_client(mock).get_public_token().await.unwrap_err();
        assert_eq!(err.to_string(), "KuCoin API error: code 400100");
    }

    #[tokio::test]
    async fn get_public_token_propagates_http_error() {
        let mock = mock_post_error::<HashMap<String, String>>();
        let err = make_client(mock).get_public_token().await.unwrap_err();
        assert_eq!(err.to_string(), "PostError");
    }

    #[tokio::test]
    async fn get_public_token_errors_on_bad_json() {
        let mock = mock_post_bad_json::<HashMap<String, String>>();
        let err = make_client(mock).get_public_token().await.unwrap_err();
        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }

    fn make_client(mock: MockHttpTransport) -> RestClient<MockHttpTransport> {
        RestClient::new(
            "key".to_string(),
            "secret".to_string(),
            "passphrase".to_string(),
            PairsConverter::new(&*vec![TradingPair::new("BTC", "USDT")], "-"),
            mock,
        )
    }

    fn setup_post_proper_response(instance_server_count: u16) -> MockHttpTransport {
        let servers: String = (0..instance_server_count)
            .map(|i| {
                format!(
                    r#"{{
                    "endpoint": "wss://ws-api.kucoin.com/endpoint{}",
                    "encrypt": true,
                    "protocol": "websocket",
                    "pingInterval": 18000,
                    "pingTimeout": 10000
                }}"#,
                    i
                )
            })
            .collect::<Vec<_>>()
            .join(",\n");

        let response = format!(
            r#"{{
            "code": "200000",
            "data": {{
                "token": "abc123token",
                "instanceServers": [{}]
            }}
        }}"#,
            servers
        );

        mock_post(
            "https://api.kucoin.com/api/v1/bullet-public".to_string(),
            Json,
            HashMap::<String, String>::new(),
            "".to_string(),
            response,
        )
    }
}
