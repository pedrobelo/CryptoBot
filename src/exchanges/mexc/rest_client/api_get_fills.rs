use crate::exchanges::mexc::rest_client::common::BASE_URL;
use crate::exchanges::mexc::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::exchanges::utils::rest_utils::get_timestamp;
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

impl<T: HttpTransport> RestClient<T> {
    pub async fn get_fills(
        &self,
        trading_pair: &TradingPair,
        order_id: &str,
    ) -> Result<Vec<TradeFill>> {
        let req = GetTradesRequest {
            symbol: self.pairs_converter.get_pair_as_str(trading_pair)?,
            order_id: order_id.to_string(),
            timestamp: get_timestamp(),
        };

        let trades: Vec<GetTradeResponse> = self
            .signed_get(format!("{}/api/v3/myTrades", BASE_URL).as_str(), &req)
            .await?;
        Ok(trades.into_iter().map(TradeFill::from).collect())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GetTradesRequest {
    symbol: String,
    order_id: String,
    timestamp: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetTradeResponse {
    #[serde(with = "rust_decimal::serde::str")]
    qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    quote_qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    commission: Decimal,
    commission_asset: String,
}

#[derive(Debug, PartialEq)]
pub struct TradeFill {
    pub base_qty: Decimal,
    pub quote_qty: Decimal,
    pub commission: Decimal,
    pub commission_asset: String,
}

impl From<GetTradeResponse> for TradeFill {
    fn from(t: GetTradeResponse) -> Self {
        Self {
            base_qty: t.qty,
            quote_qty: t.quote_qty,
            commission: t.commission,
            commission_asset: t.commission_asset,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::exchanges::mexc::rest_client::api_get_fills::TradeFill;
    use crate::exchanges::mexc::rest_client::test_utils::{make_client, API_KEY};
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_get_bad_json, mock_get_custom_matcher, mock_get_error,
    };
    use crate::types::trading_pair::TradingPair;
    use rust_decimal::Decimal;
    use std::collections::HashMap;
    use std::str::FromStr;

    const URL_START: &str =
        "https://api.mexc.com/api/v3/myTrades?symbol=BNBBTC&orderId=order123&timestamp=";
    const RESPONSE: &str = r#"[
        {
            "symbol": "BNBBTC",
            "id": "fad2af9e942049b6adbda1a271f990c6",
            "orderId": "bb41e5663e124046bd9497a3f5692f39",
            "orderListId": -1,
            "price": "4.00000100",
            "qty": "12.00000000",
            "quoteQty": "48.000012",
            "commission": "10.10000000",
            "commissionAsset": "BNB",
            "time": 1499865549590,
            "isBuyer": true,
            "isMaker": false,
            "isBestMatch": true,
            "isSelfTrade": true,
            "clientOrderId": null
        }
    ]"#;

    #[tokio::test]
    async fn get_fills_happy_path() {
        let mock = mock_get_custom_matcher(
            |url, headers: &HashMap<String, String>| {
                assert!(url.starts_with(URL_START));
                assert_eq!(
                    headers,
                    &HashMap::from([("X-MEXC-APIKEY".to_string(), API_KEY.to_string())])
                );
                true
            },
            RESPONSE.to_string(),
        );

        let fills = make_client(mock)
            .get_fills(&TradingPair::new("BNB", "BTC"), "order123")
            .await
            .unwrap();

        assert_eq!(
            fills,
            vec![TradeFill {
                base_qty: Decimal::from_str("12.0").unwrap(),
                quote_qty: Decimal::from_str("48.000012").unwrap(),
                commission: Decimal::from_str("10.1").unwrap(),
                commission_asset: "BNB".to_string(),
            }]
        );
    }

    #[tokio::test]
    async fn get_fills_http_error() {
        let mock = mock_get_error::<HashMap<String, String>>();

        let err = make_client(mock)
            .get_fills(&TradingPair::new("BNB", "BTC"), "order123")
            .await
            .unwrap_err();

        assert_eq!(err.to_string(), "GetError");
    }

    #[tokio::test]
    async fn get_fills_bad_json_returns_serde_error() {
        let mock = mock_get_bad_json::<HashMap<String, String>>();

        let err = make_client(mock)
            .get_fills(&TradingPair::new("BNB", "BTC"), "order123")
            .await
            .unwrap_err();

        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }
}
