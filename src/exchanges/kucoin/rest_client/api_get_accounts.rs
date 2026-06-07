use crate::exchanges::kucoin::rest_client::api_get_accounts::AccountType::Trade;
use crate::exchanges::kucoin::rest_client::common::KucoinResponse;
use crate::exchanges::kucoin::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::types::funds::Funds;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::Deserialize;
use std::collections::HashMap;

/**
 * URL: https://www.kucoin.com/docs-new/rest/account-info/account-funding/get-account-list-spot
 */

impl<T: HttpTransport> RestClient<T> {
    pub async fn get_accounts(&self) -> Result<HashMap<String, Funds>> {
        let path = "/api/v1/accounts";

        let res: KucoinResponse<Vec<AccountEntry>> = self
            .signed_get(path, &HashMap::<String, String>::new())
            .await?;

        let mut map: HashMap<String, Funds> = HashMap::new();
        for entry in &res.data {
            if entry.r#type == Trade
                && map
                    .insert(
                        entry.currency.clone(),
                        Funds {
                            free: entry.available,
                            locked: entry.holds,
                        },
                    )
                    .is_some()
            {
                panic!(
                    "There shouldn't be several accounts for the same pair but there were: {:#?}",
                    res
                );
            }
        }

        Ok(map)
    }
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum AccountType {
    Main,
    Trade,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountEntry {
    pub id: String,
    pub currency: String,
    pub r#type: AccountType,
    #[serde(with = "rust_decimal::serde::str")]
    pub available: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub holds: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub balance: Decimal,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::kucoin::rest_client::common::KucoinAuthHeaders;
    use crate::exchanges::kucoin::rest_client::test_utils::{get_auth_headers, make_client};
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_get, mock_get_bad_json, mock_get_error,
    };
    use rust_decimal_macros::dec;

    #[tokio::test]
    async fn get_accounts_sends_correct_request_and_returns_funds() {
        let mock = mock_get(
            "https://api.kucoin.com/api/v1/accounts".to_string(),
            get_auth_headers(),
            get_accounts_response(),
        );
        let response = make_client(mock).get_accounts().await.unwrap();

        let expected: HashMap<String, Funds> = HashMap::from([(
            "USDT".to_string(),
            Funds {
                free: dec!(26.66759503),
                locked: dec!(0),
            },
        )]);

        assert_eq!(response, expected);
    }

    #[tokio::test]
    async fn get_accounts_returns_all_currencies() {
        let mock = mock_get(
            "https://api.kucoin.com/api/v1/accounts".to_string(),
            get_auth_headers(),
            get_accounts_multi_currency_response(),
        );
        let response = make_client(mock).get_accounts().await.unwrap();

        let expected: HashMap<String, Funds> = HashMap::from([
            (
                "USDT".to_string(),
                Funds {
                    free: dec!(26.66759503),
                    locked: dec!(0),
                },
            ),
            (
                "BTC".to_string(),
                Funds {
                    free: dec!(0.005),
                    locked: dec!(0),
                },
            ),
            (
                "ETH".to_string(),
                Funds {
                    free: dec!(1.23),
                    locked: dec!(0),
                },
            ),
        ]);

        assert_eq!(response, expected);
    }

    #[tokio::test]
    #[should_panic(expected = "There shouldn't be several accounts for the same pair")]
    async fn get_accounts_panics_on_duplicate_currency() {
        let mock = mock_get(
            "https://api.kucoin.com/api/v1/accounts".to_string(),
            get_auth_headers(),
            get_accounts_duplicate_currency_response(),
        );
        make_client(mock).get_accounts().await.unwrap();
    }

    #[tokio::test]
    async fn get_accounts_propagates_http_error() {
        let mock = mock_get_error::<KucoinAuthHeaders>();
        let err = make_client(mock).get_accounts().await.unwrap_err();
        assert_eq!(err.to_string(), "GetError");
    }

    #[tokio::test]
    async fn get_accounts_errors_on_bad_json() {
        let mock = mock_get_bad_json::<KucoinAuthHeaders>();
        let err = make_client(mock).get_accounts().await.unwrap_err();
        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }

    fn get_accounts_response() -> String {
        r#"{
            "code": "200000",
            "data": [
                {
                    "id": "548674591753",
                    "currency": "USDT",
                    "type": "trade",
                    "balance": "26.66759503",
                    "available": "26.66759503",
                    "holds": "0"
                },
                {
                    "id": "63355cd156298d0001b66e61",
                    "currency": "USDT",
                    "type": "main",
                    "balance": "0.01",
                    "available": "0.01",
                    "holds": "0"
                }
            ]
        }"#
        .to_string()
    }

    fn get_accounts_multi_currency_response() -> String {
        r#"{
            "code": "200000",
            "data": [
                {
                    "id": "111",
                    "currency": "USDT",
                    "type": "trade",
                    "balance": "26.66759503",
                    "available": "26.66759503",
                    "holds": "0"
                },
                {
                    "id": "222",
                    "currency": "BTC",
                    "type": "trade",
                    "balance": "0.005",
                    "available": "0.005",
                    "holds": "0"
                },
                {
                    "id": "333",
                    "currency": "ETH",
                    "type": "trade",
                    "balance": "1.23",
                    "available": "1.23",
                    "holds": "0"
                }
            ]
        }"#
        .to_string()
    }

    fn get_accounts_duplicate_currency_response() -> String {
        r#"{
            "code": "200000",
            "data": [
                {
                    "id": "111",
                    "currency": "USDT",
                    "type": "trade",
                    "balance": "26.66759503",
                    "available": "26.66759503",
                    "holds": "0"
                },
                {
                    "id": "222",
                    "currency": "USDT",
                    "type": "trade",
                    "balance": "5.00",
                    "available": "5.00",
                    "holds": "0"
                }
            ]
        }"#
        .to_string()
    }
}
