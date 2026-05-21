use crate::exchanges::kucoin::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::{ContentType, HttpTransport};
use crate::exchanges::utils::rest_utils::{get_timestamp, hmac_sha256_base64};
use anyhow::Result;
use serde::{Deserialize, Serialize};

// todo: add tests

pub const KUCOIN_BASE_URL: &str = "https://api.kucoin.com";

impl<T: HttpTransport> RestClient<T> {
    pub(super) async fn signed_get<Q: Serialize, R: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        query: &Q,
    ) -> Result<R> {
        let query_str = serde_urlencoded::to_string(query)?;

        let path_with_query = if query_str.is_empty() {
            path.to_string()
        } else {
            format!("{}?{}", path, query_str)
        };

        let response = self
            .transport
            .get(
                format!("{}{}", KUCOIN_BASE_URL, &path_with_query).as_str(),
                self.auth_headers("GET", &path_with_query, ""),
            )
            .await?;
        Ok(serde_json::from_str(&response)?)
    }

    pub(super) async fn signed_post<B: Serialize, R: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<R> {
        let body_str = serde_json::to_string(body)?;
        let response = self
            .transport
            .post(
                format!("{}{}", KUCOIN_BASE_URL, path).as_str(),
                ContentType::Json,
                self.auth_headers("POST", path, &body_str),
                &body_str,
            )
            .await?;
        Ok(serde_json::from_str(&response)?)
    }

    pub(super) fn auth_headers(
        &self,
        method: &str,
        endpoint: &str,
        body: &str,
    ) -> KucoinAuthHeaders {
        let timestamp = get_timestamp();
        let prehash = format!("{}{}{}{}", timestamp, method.to_uppercase(), endpoint, body);

        let signature = hmac_sha256_base64(&prehash, &self.secret_key);
        let passphrase_signed = hmac_sha256_base64(&self.passphrase, &self.secret_key);

        KucoinAuthHeaders {
            kc_api_key: self.api_key.clone(),
            kc_api_sign: signature,
            kc_api_timestamp: timestamp,
            kc_api_passphrase: passphrase_signed,
            kc_api_key_version: 3,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct KucoinAuthHeaders {
    #[serde(rename = "KC-API-KEY")]
    pub(super) kc_api_key: String,
    #[serde(rename = "KC-API-SIGN")]
    pub(super) kc_api_sign: String,
    #[serde(rename = "KC-API-TIMESTAMP")]
    pub(super) kc_api_timestamp: u64,
    #[serde(rename = "KC-API-PASSPHRASE")]
    pub(super) kc_api_passphrase: String,
    #[serde(rename = "KC-API-KEY-VERSION")]
    pub(super) kc_api_key_version: u64,
}

impl PartialEq for KucoinAuthHeaders {
    // todo: figure a way to compare the signature
    fn eq(&self, other: &Self) -> bool {
        self.kc_api_key == other.kc_api_key
            && self.kc_api_passphrase == other.kc_api_passphrase
            && self.kc_api_key_version == other.kc_api_key_version
            && self.kc_api_timestamp.abs_diff(other.kc_api_timestamp) <= 5
        // signature ignored
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct KucoinResponse<T> {
    pub(super) data: T,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(super) enum OrderSide {
    Buy,
    Sell,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(super) enum OrderType {
    Market,
}
