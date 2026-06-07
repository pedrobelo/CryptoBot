use crate::exchanges::mexc::rest_client::common::BASE_URL;
use crate::exchanges::mexc::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::exchanges::utils::rest_utils::get_timestamp;
use crate::types::funds::Funds;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/**
 * URL: https://www.mexc.com/api-docs/spot-v3/spot-account-trade/account-information
 */

impl<T: HttpTransport> RestClient<T> {
    pub async fn get_account_information(&self) -> Result<HashMap<String, Funds>> {
        let req = AccountInformationRequest {
            timestamp: get_timestamp(),
        };

        let res: AccountInformation = self
            .signed_get(format!("{}/api/v3/account", BASE_URL).as_str(), &req)
            .await?;

        let mut map: HashMap<String, Funds> = HashMap::new();
        for balance in &res.balances {
            if map
                .insert(
                    balance.asset.clone(),
                    Funds {
                        free: balance.free,
                        locked: balance.locked,
                    },
                )
                .is_some()
            {
                panic!(
                    "There shouldn't be several accounts for the same coin but there were: {:#?}",
                    res
                );
            }
        }

        Ok(map)
    }
}

#[derive(Debug, Serialize)]
struct AccountInformationRequest {
    timestamp: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountInformation {
    pub balances: Vec<Balance>,
}

#[derive(Debug, Deserialize)]
struct Balance {
    pub asset: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub free: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub locked: Decimal,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::mexc::rest_client::test_utils::{make_client, API_KEY};
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_get_bad_json, mock_get_custom_matcher, mock_get_error,
    };
    use rust_decimal_macros::dec;
    use std::collections::HashMap;

    const URL: &str = "https://api.mexc.com/api/v3/account";
    const RESPONSE: &str = r#"
        {
            "makerCommission": null,
            "takerCommission": null,
            "buyerCommission": null,
            "sellerCommission": null,
            "canTrade": true,
            "canWithdraw": true,
            "canDeposit": true,
            "updateTime": null,
            "accountType": "SPOT",
            "balances": [
                {
                    "asset": "NBNTEST",
                    "free": "1111078",
                    "locked": "33",
                    "available": "1"
                },
                {
                    "asset": "MAIN",
                    "free": "1020000",
                    "locked": "0",
                    "available": "102000"
                }
            ],
            "permissions": ["SPOT"]
        }
    "#;

    #[tokio::test]
    async fn get_account_information_happy_path() {
        let mock = mock_get_custom_matcher(
            |url, headers: &HashMap<String, String>| {
                url.starts_with(URL)
                    && headers
                        == &HashMap::from([("X-MEXC-APIKEY".to_string(), API_KEY.to_string())])
            },
            RESPONSE.to_string(),
        );

        let response = make_client(mock).get_account_information().await.unwrap();

        let expected: HashMap<String, Funds> = HashMap::from([
            (
                "NBNTEST".to_string(),
                Funds {
                    free: dec!(1111078),
                    locked: dec!(33),
                },
            ),
            (
                "MAIN".to_string(),
                Funds {
                    free: dec!(1020000),
                    locked: dec!(0),
                },
            ),
        ]);

        assert_eq!(response, expected);
    }

    #[tokio::test]
    #[should_panic(expected = "There shouldn't be several accounts for the same coin")]
    async fn get_account_information_panics_on_duplicate_coin() {
        let duplicate_response = r#"
            {
                "balances": [
                    {"asset": "USDT", "free": "10", "locked": "0", "available": "10"},
                    {"asset": "USDT", "free": "5",  "locked": "0", "available": "5"}
                ]
            }
        "#;
        let mock = mock_get_custom_matcher(
            |_url, _headers: &HashMap<String, String>| true,
            duplicate_response.to_string(),
        );
        make_client(mock).get_account_information().await.unwrap();
    }

    #[tokio::test]
    async fn get_account_information_http_error() {
        let mock = mock_get_error::<HashMap<String, String>>();

        let err = make_client(mock)
            .get_account_information()
            .await
            .unwrap_err();

        assert_eq!(err.to_string(), "GetError");
    }

    #[tokio::test]
    async fn get_account_information_bad_json_returns_serde_error() {
        let mock = mock_get_bad_json::<HashMap<String, String>>();

        let err = make_client(mock)
            .get_account_information()
            .await
            .unwrap_err();

        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }
}
