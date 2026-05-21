use crate::exchanges::exchange_error2::ExchangeError2::SerdeUrlEncodedError;
use crate::exchanges::mexc::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::{ContentType, HttpTransport};
use crate::exchanges::utils::rest_utils::hmac_sha256;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// todo: add tests

pub const BASE_URL: &str = "https://api.mexc.com";

impl<T: HttpTransport> RestClient<T> {
    pub async fn signed_get<Q: Serialize, R: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        query: &Q,
    ) -> Result<R> {
        let signed = self.sign(query)?;
        let path = format!("{}?{}", path, signed);
        let response = self.transport.get(&path, self.auth_headers()).await?;
        Ok(serde_json::from_str(&response)?)
    }

    pub async fn signed_post<B: Serialize, R: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<R> {
        let signed = self.sign(body)?;
        println!("Signed POST to {}", signed);
        let response = self
            .transport
            .post(path, ContentType::Json, self.auth_headers(), &signed)
            .await?;
        Ok(serde_json::from_str(&response)?)
    }

    fn sign<P: Serialize>(&self, params: &P) -> Result<String> {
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

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrderSide {
    Buy,
    Sell,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrderType {
    Market,
}
