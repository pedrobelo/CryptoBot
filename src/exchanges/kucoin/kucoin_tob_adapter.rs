use crate::create_tob_adapter;
use crate::exchanges::exchange_error::ExchangeError;
use crate::exchanges::network::types::WsMessage;
use crate::exchanges::network::ws_adapter::WsAdapter;
use crate::exchanges::types::OrderLevel;
use serde::Deserialize;
use tracing::warn;

create_tob_adapter!(exchange = Kucoin);

impl WsAdapter for KucoinTobAdapter {
    fn initialize(&self) -> Result<(), ExchangeError> {
        Ok(())
    }

    fn shutdown(&self) -> Result<(), ExchangeError> {
        self.get_tob()?.clear();

        Ok(())
    }

    fn get_ws_url(&self) -> String {
        // KuCoin public spot WebSocket endpoint
        "wss://ws-api-spot.kucoin.com".to_string()
    }

    fn get_subscription_message(&self) -> Option<String> {
        let pairs_string = self.pairs_converter.get_all_symbols().join(",");

        // Topic: /spotMarket/level1:{symbols}
        let topic = format!("/spotMarket/level1:{}", pairs_string);

        let sub_msg = serde_json::json!({
            "id": chrono::Utc::now().timestamp_millis(),
            "type": "subscribe",
            "topic": topic,
            "response": false
        });

        Some(sub_msg.to_string())
    }

    fn handle_message(&self, msg: &WsMessage) -> Result<(), ExchangeError> {
        match msg {
            WsMessage::Text(text) => {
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

                    self.top_of_books
                        .upgrade()
                        .ok_or(ExchangeError::Dropped)?
                        .insert(trading_pair.clone(), tob);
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
    fn data(&self) -> Result<Level1Data, ExchangeError> {
        Ok(serde_json::from_value(self.data_wrapper["data"].clone())?)
    }
}

#[derive(Debug, Deserialize)]
struct Level1Data {
    bids: Vec<String>,
    asks: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::network::types::WsMessage;
    use crate::exchanges::test_utils::{
        assert_tobs_are_equal, test_create_pair, test_create_tob, test_create_tob_entry,
    };
    use crate::exchanges::types::{OrderLevel, TopOfBook, TradingPair};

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

    fn create_test_adapter() -> (Arc<DashMap<TradingPair, TopOfBook>>, KucoinTobAdapter) {
        let rest_client = Arc::new(KucoinRestClient::new());
        let top_of_books = Arc::new(DashMap::new());
        let pairs_converter = PairsConverter::new(
            &[test_create_pair(BTC, USDT), test_create_pair(ETH, USDT)],
            "-",
        );
        let kucoin_tob_adapter =
            KucoinTobAdapter::new(rest_client, Arc::downgrade(&top_of_books), pairs_converter);
        (top_of_books, kucoin_tob_adapter)
    }

    fn create_text_message(json: &str) -> WsMessage {
        WsMessage::Text(json.into())
    }

    #[test]
    fn initialize_succeeds() {
        let (_, adapter) = create_test_adapter();
        assert!(adapter.initialize().is_ok());
    }

    #[test]
    fn shutdown_clears_tob() {
        let (tob, adapter) = create_test_adapter();
        let pair = test_create_pair(BTC, USDT);

        let tob_entry = test_create_tob_entry(1);
        tob.insert(pair.clone(), tob_entry);

        assert!(!tob.is_empty());
        adapter.shutdown().unwrap();
        assert!(tob.is_empty());
    }

    #[test]
    fn ws_url_has_correct_format() {
        let (_, adapter) = create_test_adapter();
        let url = adapter.get_ws_url();

        assert_eq!(url, "wss://ws-api-spot.kucoin.com");
    }

    #[test]
    fn subscription_message_has_correct_format() {
        let (_, adapter) = create_test_adapter();
        let sub_msg = adapter.get_subscription_message();

        assert!(sub_msg.is_some());

        let msg_json: serde_json::Value = serde_json::from_str(&sub_msg.unwrap()).unwrap();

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

    #[test]
    fn handles_valid_message() {
        let (tob, adapter) = create_test_adapter();

        let pair = test_create_pair(BTC, USDT);
        let tob_entry = test_create_tob_entry(1);
        let tob_json = create_tob_json(&pair, &tob_entry);

        adapter
            .handle_message(&create_text_message(&tob_json))
            .unwrap();

        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair, tob_entry)]));
    }

    #[test]
    fn updates_existing_tob() {
        let (tob, adapter) = create_test_adapter();

        let pair = test_create_pair(BTC, USDT);

        let tob_entry_1 = test_create_tob_entry(1);
        let tob_json_1 = create_tob_json(&pair, &tob_entry_1);

        let tob_entry_2 = test_create_tob_entry(2);
        let tob_json_2 = create_tob_json(&pair, &tob_entry_2);

        adapter
            .handle_message(&create_text_message(&tob_json_1))
            .unwrap();
        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair.clone(), tob_entry_1)]));

        adapter
            .handle_message(&create_text_message(&tob_json_2))
            .unwrap();
        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair, tob_entry_2)]));
    }

    #[test]
    fn rejects_invalid_json() {
        let (_, adapter) = create_test_adapter();
        let result = adapter.handle_message(&create_text_message("invalid json"));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_invalid_price_format() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "type": "message",
            "topic": "/spotMarket/level1:BTC-USDT",
            "data": {
                "bids": ["not_a_number", "1.0"],
                "asks": ["50001.0", "1.0"]
            }
        }"#;

        let result = adapter.handle_message(&create_text_message(json));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_unknown_symbol() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "type": "message",
            "topic": "/spotMarket/level1:UNKNOWN-PAIR",
            "data": {
                "bids": ["50000.0", "1.0"],
                "asks": ["50001.0", "1.0"]
            }
        }"#;

        let result = adapter.handle_message(&create_text_message(json));
        assert!(result.is_err());
    }

    #[test]
    fn handles_binary_message_without_error() {
        let (_, adapter) = create_test_adapter();
        let msg = WsMessage::Binary("Some string".into());

        // Should complete without error, just log warning
        adapter.handle_message(&msg).unwrap();
    }

    #[test]
    fn handles_multiple_pairs_independently() {
        let (tob, adapter) = create_test_adapter();

        let btc_pair = test_create_pair(BTC, USDT);
        let btc_tob_entry = test_create_tob_entry(1);
        let btc_tob_json = create_tob_json(&btc_pair, &btc_tob_entry);

        let eth_pair = test_create_pair(ETH, USDT);
        let eth_tob_entry = test_create_tob_entry(2);
        let eth_tob_json = create_tob_json(&eth_pair, &eth_tob_entry);

        adapter
            .handle_message(&create_text_message(&btc_tob_json))
            .unwrap();
        adapter
            .handle_message(&create_text_message(&eth_tob_json))
            .unwrap();

        assert_tobs_are_equal(
            &tob,
            &test_create_tob(vec![(btc_pair, btc_tob_entry), (eth_pair, eth_tob_entry)]),
        );
    }

    #[test]
    fn rejects_missing_bids_field() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "type": "message",
            "topic": "/spotMarket/level1:BTC-USDT",
            "data": {
                "asks": ["50001.0", "1.0"]
            }
        }"#;

        let result = adapter.handle_message(&create_text_message(json));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_missing_asks_field() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "type": "message",
            "topic": "/spotMarket/level1:BTC-USDT",
            "data": {
                "bids": ["50000.0", "1.0"]
            }
        }"#;

        let result = adapter.handle_message(&create_text_message(json));
        assert!(result.is_err());
    }
}
