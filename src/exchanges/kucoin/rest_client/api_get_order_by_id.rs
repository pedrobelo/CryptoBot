use crate::exchanges::kucoin::rest_client::common::{KucoinResponse, OrderSide, OrderType};
use crate::exchanges::kucoin::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

impl<T: HttpTransport> RestClient<T> {
    pub async fn get_order_by_id(
        &self,
        order_id: &str,
        trading_pair: &str,
    ) -> Result<KucoinOrderStatus> {
        let path = format!("/api/v1/hf/orders/{}", order_id);
        let query = GetOrderRequest {
            symbol: trading_pair.to_string(),
        };

        let res: KucoinResponse<GetOrderResponse> = self.signed_get(&path, &query).await?;
        Ok(res.data.into())
    }
}

#[derive(Debug, PartialEq)]
pub struct KucoinOrderStatus {
    pub active: bool,
    pub base_qty: Decimal,
    pub quote_qty: Decimal,
    pub fee: Decimal,
    pub fee_coin: String,
}

impl From<GetOrderResponse> for KucoinOrderStatus {
    fn from(o: GetOrderResponse) -> Self {
        Self {
            active: o.active,
            base_qty: o.deal_size,
            quote_qty: o.deal_funds,
            fee: o.fee,
            fee_coin: o.fee_currency,
        }
    }
}

#[derive(Debug, Serialize)]
struct GetOrderRequest {
    symbol: String,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GetOrderResponse {
    pub id: String,
    pub client_oid: String,
    pub symbol: String,
    pub r#type: OrderType,
    pub side: OrderSide,
    #[serde(with = "rust_decimal::serde::str")]
    pub deal_funds: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub deal_size: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub fee: Decimal,
    pub fee_currency: String,
    pub active: bool,
}

#[cfg(test)]
mod tests {
    use crate::exchanges::kucoin::rest_client::api_get_order_by_id::KucoinOrderStatus;
    use crate::exchanges::kucoin::rest_client::common::KucoinAuthHeaders;
    use crate::exchanges::kucoin::rest_client::test_utils::{get_auth_headers, make_client};
    use crate::exchanges::network::rest::rest_test_utils::{
        mock_get, mock_get_bad_json, mock_get_error,
    };
    use rust_decimal::Decimal;

    const ORDER_ID: &str = "5c52e11203aa677f33e493fb";

    #[tokio::test]
    async fn get_order_by_id_sends_correct_request_and_returns_order() {
        let mock = mock_get(
            format!("https://api.kucoin.com/api/v1/hf/orders/{ORDER_ID}?symbol=BTC-USDT"),
            get_auth_headers(),
            get_order_response(),
        );

        let order = make_client(mock)
            .get_order_by_id(ORDER_ID, "BTC-USDT")
            .await
            .unwrap();

        assert_eq!(order, get_order_output());
    }

    #[tokio::test]
    async fn get_public_token_propagates_http_error() {
        let mock = mock_get_error::<KucoinAuthHeaders>();
        let err = make_client(mock)
            .get_order_by_id(ORDER_ID, "BTC-USDT")
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "GetError");
    }

    #[tokio::test]
    async fn get_public_token_errors_on_bad_json() {
        let mock = mock_get_bad_json::<KucoinAuthHeaders>();
        let err = make_client(mock)
            .get_order_by_id(ORDER_ID, "BTC-USDT")
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "expected value at line 1 column 1");
    }

    fn get_order_response() -> String {
        format!(
            r#"{{
                "code": "200000",
                "data": {{
                    "id": "{ORDER_ID}",
                    "symbol": "BTC-USDT",
                    "opType": "DEAL",
                    "type": "market",
                    "side": "buy",
                    "price": "100000",
                    "size": "0.00001",
                    "funds": "1",
                    "dealSize": "0",
                    "dealFunds": "0",
                    "fee": "0",
                    "feeCurrency": "USDT",
                    "stp": null,
                    "timeInForce": "GTC",
                    "postOnly": false,
                    "hidden": false,
                    "iceberg": false,
                    "visibleSize": "0",
                    "cancelAfter": 0,
                    "channel": "API",
                    "clientOid": "5c52e11203aa677f33e493fb",
                    "remark": "order remarks",
                    "tags": null,
                    "cancelExist": true,
                    "createdAt": 1755572253338,
                    "lastUpdatedAt": 1755572263485,
                    "tradeType": "TRADE",
                    "inOrderBook": false,
                    "cancelledSize": "0.00001",
                    "cancelledFunds": "1",
                    "remainSize": "0",
                    "remainFunds": "0",
                    "tax": "0",
                    "cancelReason": 0,
                    "active": false
                }}
            }}"#
        )
    }

    fn get_order_output() -> KucoinOrderStatus {
        KucoinOrderStatus {
            active: false,
            base_qty: Decimal::ZERO,
            quote_qty: Decimal::ZERO,
            fee: Decimal::ZERO,
            fee_coin: "USDT".to_string(),
        }
    }
}
