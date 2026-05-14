use crate::exchanges::exchange_adapter::WsAdapter2;
use crate::exchanges::exchange_error2::ExchangeError2;
use crate::exchanges::kucoin::kucoin_rest_client::KucoinPublicClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::exchanges::network::types::WsMessage;
use crate::exchanges::types::{OrderLevel, TopOfBook, TradingPair};
use crate::exchanges::utils::pairs_converter::PairsConverter;
use dashmap::DashMap;
use serde::Deserialize;
use std::sync::Arc;
use tracing::warn;

#[allow(dead_code)]
pub struct KucoinTobAdapter<T: HttpTransport> {
    top_of_books: Arc<DashMap<TradingPair, TopOfBook>>,
    pairs_converter: PairsConverter,
    rest_client: KucoinPublicClient<T>,
}

#[allow(dead_code)]
impl<T: HttpTransport> KucoinTobAdapter<T> {
    pub fn new(
        top_of_books: Arc<DashMap<TradingPair, TopOfBook>>,
        pairs_converter: PairsConverter,
        rest_client: KucoinPublicClient<T>,
    ) -> KucoinTobAdapter<T> {
        Self {
            top_of_books,
            pairs_converter,
            rest_client,
        }
    }
}

impl<T: HttpTransport + 'static> WsAdapter2 for KucoinTobAdapter<T> {
    async fn handle_connection_close(&self) {
        self.top_of_books.clear();
    }

    async fn generate_url(&self) -> Result<String, ExchangeError2> {
        let (endpoint, token) = self.rest_client.get_public_token().await?;
        Ok(format!("{endpoint}?token={token}"))
    }

    async fn generate_subscription_message(&self) -> Result<String, ExchangeError2> {
        let pairs_string = self.pairs_converter.get_all_symbols().join(",");

        // Topic: /spotMarket/level1:{symbols}
        let topic = format!("/spotMarket/level1:{}", pairs_string);

        let sub_msg = serde_json::json!({
            "id": chrono::Utc::now().timestamp_millis(),
            "type": "subscribe",
            "topic": topic,
            "response": false
        });

        Ok(sub_msg.to_string())
    }

    async fn handle_message(&self, msg: &WsMessage) -> Result<(), ExchangeError2> {
        match msg {
            WsMessage::Text(text) => {
                if text.contains("\"welcome\"") {
                    return Ok(());
                }

                // Deserialize generic wrapper
                let m: KucoinLevel1Msg = serde_json::from_slice(text.as_ref())?;

                // Only process real update messages
                if m.type_field == "message" {
                    let trading_pair = self.pairs_converter.get_pair(&m.topic_symbol())?;

                    let data = m.data()?;
                    // Build TopOfBook
                    let tob = TopOfBook {
                        best_bid: OrderLevel {
                            price: data.bids[0].parse()?,
                            quantity: data.bids[1].parse()?,
                        },
                        best_ask: OrderLevel {
                            price: data.asks[0].parse()?,
                            quantity: data.asks[1].parse()?,
                        },
                    };

                    self.top_of_books.insert(trading_pair.clone(), tob);
                }
            }
            WsMessage::Binary(bytes) => {
                warn!("Received unexpected binary: {bytes:?}");
            }
        }

        Ok(())
    }
}

/// Raw message for KuCoin Level1 best bid/ask
#[derive(Debug, Deserialize)]
struct KucoinLevel1Msg {
    #[serde(rename = "type")]
    type_field: String,

    // topic like "/spotMarket/level1:BTC-USDT"
    topic: String,

    #[serde(flatten)]
    data_wrapper: serde_json::Value,
}

impl KucoinLevel1Msg {
    /// Derive the symbol and unnest the `data` block
    fn topic_symbol(&self) -> String {
        // after ':' in topic string
        self.topic.split(':').nth(1).unwrap_or_default().to_string()
    }

    /// Extract the Level1 data struct
    fn data(&self) -> Result<Level1Data, ExchangeError2> {
        Ok(serde_json::from_value(self.data_wrapper["data"].clone())?)
    }
}

#[derive(Debug, Deserialize)]
struct Level1Data {
    bids: Vec<String>,
    asks: Vec<String>,
}

//noinspection DuplicatedCode
#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::network::rest::rest_http::MockHttpTransport;
    use crate::exchanges::network::types::WsMessage;
    use crate::exchanges::test_utils::{
        assert_tobs_are_equal, test_create_pair, test_create_tob, test_create_tob_entry,
    };
    use crate::exchanges::types::{OrderLevel, TopOfBook, TradingPair};
    use std::collections::HashMap;

    const BTC: &str = "BTC";
    const ETH: &str = "ETH";
    const USDT: &str = "USDT";

    fn create_tob_json(pair: &TradingPair, entry: &TopOfBook) -> String {
        let TopOfBook {
            best_bid:
                OrderLevel {
                    price: b_price,
                    quantity: b_qty,
                },
            best_ask:
                OrderLevel {
                    price: a_price,
                    quantity: a_qty,
                },
        } = entry;
        let symbol = format!("{}-{}", pair.base, pair.quote);
        format!(
            r#"{{
                "type": "message",
                "topic": "/spotMarket/level1:{symbol}",
                "data": {{
                    "bids": ["{b_price:.1}", "{b_qty:.1}"],
                    "asks": ["{a_price:.1}", "{a_qty:.1}"]
                }}
            }}"#,
        )
    }

    fn create_test_adapter() -> (
        Arc<DashMap<TradingPair, TopOfBook>>,
        KucoinTobAdapter<MockHttpTransport>,
    ) {
        let top_of_books = Arc::new(DashMap::new());
        let pairs_converter = PairsConverter::new(
            &[test_create_pair(BTC, USDT), test_create_pair(ETH, USDT)],
            "-",
        );
        let mut mock_http_transport = MockHttpTransport::default();
        mock_http_transport
            .expect_post()
            .withf(|url, _content_type, _headers, body| {
                let body_str = serde_urlencoded::to_string(body).unwrap_or_default();
                url == "https://api.kucoin.com/api/v1/bullet-public" && body_str.is_empty()
            })
            .returning(|_, _, _: HashMap<String, String>, _| Ok(make_valid_response()));

        let kucoin_tob_adapter = KucoinTobAdapter::new(
            top_of_books.clone(),
            pairs_converter.clone(),
            KucoinPublicClient::new(
                "".to_string(),
                "".to_string(),
                "".to_string(),
                pairs_converter,
                mock_http_transport,
            ),
        );
        (top_of_books, kucoin_tob_adapter)
    }

    fn create_text_message(json: &str) -> WsMessage {
        WsMessage::Text(json.into())
    }

    #[tokio::test]
    async fn shutdown_clears_tob() {
        let (tob, adapter) = create_test_adapter();
        let pair = test_create_pair(BTC, USDT);

        let tob_entry = test_create_tob_entry(1);
        tob.insert(pair.clone(), tob_entry);

        assert!(!tob.is_empty());
        adapter.handle_connection_close().await;
        assert!(tob.is_empty());
    }

    #[tokio::test]
    async fn ws_url_has_correct_format() {
        let (_, adapter) = create_test_adapter();
        let url = adapter.generate_url().await.unwrap();

        assert_eq!(url, "wss://ws-api.kucoin.com/endpoint?token=abc123token");
    }

    #[tokio::test]
    async fn subscription_message_has_correct_format() {
        let (_, adapter) = create_test_adapter();
        let sub_msg = adapter.generate_subscription_message().await.unwrap();

        let msg_json: serde_json::Value = serde_json::from_str(&sub_msg).unwrap();

        assert_eq!(msg_json["type"], "subscribe");
        assert_eq!(msg_json["response"], false);
        assert!(msg_json["id"].is_number());

        let topic = msg_json["topic"].as_str().unwrap();
        assert!(topic.starts_with("/spotMarket/level1:"));

        // Extract and check symbols
        let symbols_part = topic.split(':').nth(1).unwrap();
        let mut symbols: Vec<&str> = symbols_part.split(',').collect();
        symbols.sort();

        let mut expected = vec!["BTC-USDT", "ETH-USDT"];
        expected.sort();

        assert_eq!(symbols, expected);
    }

    #[tokio::test]
    async fn handles_valid_message() {
        let (tob, adapter) = create_test_adapter();

        let pair = test_create_pair(BTC, USDT);
        let tob_entry = test_create_tob_entry(1);
        let tob_json = create_tob_json(&pair, &tob_entry);

        adapter
            .handle_message(&create_text_message(&tob_json))
            .await
            .unwrap();

        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair, tob_entry)]));
    }

    #[tokio::test]
    async fn updates_existing_tob() {
        let (tob, adapter) = create_test_adapter();

        let pair = test_create_pair(BTC, USDT);

        let tob_entry_1 = test_create_tob_entry(1);
        let tob_json_1 = create_tob_json(&pair, &tob_entry_1);

        let tob_entry_2 = test_create_tob_entry(2);
        let tob_json_2 = create_tob_json(&pair, &tob_entry_2);

        adapter
            .handle_message(&create_text_message(&tob_json_1))
            .await
            .unwrap();
        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair.clone(), tob_entry_1)]));

        adapter
            .handle_message(&create_text_message(&tob_json_2))
            .await
            .unwrap();
        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair, tob_entry_2)]));
    }

    #[tokio::test]
    async fn rejects_invalid_json() {
        let (_, adapter) = create_test_adapter();
        let result = adapter
            .handle_message(&create_text_message("invalid json"))
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_invalid_price_format() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "type": "message",
            "topic": "/spotMarket/level1:BTC-USDT",
            "data": {
                "bids": ["not_a_number", "1.0"],
                "asks": ["50001.0", "1.0"]
            }
        }"#;

        let result = adapter.handle_message(&create_text_message(json)).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_unknown_symbol() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "type": "message",
            "topic": "/spotMarket/level1:UNKNOWN-PAIR",
            "data": {
                "bids": ["50000.0", "1.0"],
                "asks": ["50001.0", "1.0"]
            }
        }"#;

        let result = adapter.handle_message(&create_text_message(json)).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn handles_binary_message_without_error() {
        let (_, adapter) = create_test_adapter();
        let msg = WsMessage::Binary("Some string".into());

        // Should complete without error, just log warning
        adapter.handle_message(&msg).await.unwrap();
    }

    #[tokio::test]
    async fn handles_multiple_pairs_independently() {
        let (tob, adapter) = create_test_adapter();

        let btc_pair = test_create_pair(BTC, USDT);
        let btc_tob_entry = test_create_tob_entry(1);
        let btc_tob_json = create_tob_json(&btc_pair, &btc_tob_entry);

        let eth_pair = test_create_pair(ETH, USDT);
        let eth_tob_entry = test_create_tob_entry(2);
        let eth_tob_json = create_tob_json(&eth_pair, &eth_tob_entry);

        adapter
            .handle_message(&create_text_message(&btc_tob_json))
            .await
            .unwrap();
        adapter
            .handle_message(&create_text_message(&eth_tob_json))
            .await
            .unwrap();

        assert_tobs_are_equal(
            &tob,
            &test_create_tob(vec![(btc_pair, btc_tob_entry), (eth_pair, eth_tob_entry)]),
        );
    }

    #[tokio::test]
    async fn rejects_missing_bids_field() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "type": "message",
            "topic": "/spotMarket/level1:BTC-USDT",
            "data": {
                "asks": ["50001.0", "1.0"]
            }
        }"#;

        let result = adapter.handle_message(&create_text_message(json)).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_missing_asks_field() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "type": "message",
            "topic": "/spotMarket/level1:BTC-USDT",
            "data": {
                "bids": ["50000.0", "1.0"]
            }
        }"#;

        let result = adapter.handle_message(&create_text_message(json)).await;
        assert!(result.is_err());
    }

    pub fn make_valid_response() -> String {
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
}
