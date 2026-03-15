use crate::exchanges::exchange_adapter::WsAdapter2;
use crate::exchanges::exchange_error2::ExchangeError2;
use crate::exchanges::exchange_error2::ExchangeError2::UnexpectedMessageFromExchange;
use crate::exchanges::network::types::WsMessage;
use crate::exchanges::types::{OrderLevel, TopOfBook, TradingPair};
use crate::exchanges::utils::pairs_converter::PairsConverter;
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::{debug, warn};

#[allow(dead_code)]
pub struct BitgetTobAdapter {
    top_of_books: Arc<DashMap<TradingPair, TopOfBook>>,
    pairs_converter: PairsConverter,
}

impl BitgetTobAdapter {
    pub fn new(
        top_of_books: Arc<DashMap<TradingPair, TopOfBook>>,
        pairs_converter: PairsConverter,
    ) -> BitgetTobAdapter {
        Self {
            top_of_books,
            pairs_converter,
        }
    }
}

impl WsAdapter2 for BitgetTobAdapter {
    async fn handle_connection_close(&self) {
        self.top_of_books.clear();
    }

    async fn generate_url(&self) -> Result<String, ExchangeError2> {
        Ok("wss://ws.bitget.com/v2/ws/public".to_string())
    }

    async fn generate_subscription_message(&self) -> Result<String, ExchangeError2> {
        let sub_args = self
            .pairs_converter
            .get_all_symbols()
            .into_iter()
            .map(|ticker| SubscribeArgs {
                inst_type: "SPOT".to_string(),
                channel: "books1".to_string(),
                inst_id: ticker,
            })
            .collect::<Vec<SubscribeArgs>>();

        let sub = SubscribeReq {
            op: "subscribe".to_string(),
            args: sub_args,
        };

        Ok(serde_json::to_string(&sub)?)
    }

    async fn handle_message(&self, msg: &WsMessage) -> Result<(), ExchangeError2> {
        match msg {
            WsMessage::Text(text) => {
                let Ok(m) = serde_json::from_slice::<Book1Msg>(text.as_ref()) else {
                    debug!("Ignoring non-orderbook message");
                    return Ok(());
                };
                let trading_pair = self.pairs_converter.get_pair(&m.arg.inst_id)?;

                let entry = m.data.get(0).ok_or(UnexpectedMessageFromExchange(format!(
                    "ToB from Bitget missing data {m:?}"
                )))?;
                let best_bid = entry
                    .bids
                    .get(0)
                    .ok_or(UnexpectedMessageFromExchange(format!(
                        "ToB from Bitget missing bids {m:?}"
                    )))?;
                let best_ask = entry
                    .asks
                    .get(0)
                    .ok_or(UnexpectedMessageFromExchange(format!(
                        "ToB from Bitget missing asks {m:?}"
                    )))?;

                let tob = TopOfBook {
                    best_bid: OrderLevel {
                        price: best_bid[0].parse()?,
                        quantity: best_bid[1].parse()?,
                    },
                    best_ask: OrderLevel {
                        price: best_ask[0].parse()?,
                        quantity: best_ask[1].parse()?,
                    },
                };

                self.top_of_books.insert(trading_pair.clone(), tob);
            }

            WsMessage::Binary(bytes) => {
                warn!("Not expecting binary websocket frames: {bytes:?}");
            }
        }

        Ok(())
    }
}

// Subscription
#[derive(Serialize)]
struct SubscribeArgs {
    inst_type: String,
    channel: String,
    inst_id: String,
}

#[derive(Serialize)]
struct SubscribeReq {
    op: String,
    args: Vec<SubscribeArgs>,
}

// ToB
#[derive(Debug, Deserialize)]
struct Book1Msg {
    arg: Book1Arg,
    data: Vec<Book1Entry>,
}

#[derive(Debug, Deserialize)]
struct Book1Arg {
    #[serde(rename = "instId")]
    inst_id: String,
}

#[derive(Debug, Deserialize)]
struct Book1Entry {
    bids: Vec<[String; 2]>,
    asks: Vec<[String; 2]>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::network::types::WsMessage;
    use crate::exchanges::test_utils::{
        assert_tobs_are_equal, test_create_pair, test_create_tob, test_create_tob_entry,
    };
    use crate::exchanges::types::{OrderLevel, TopOfBook, TradingPair};
    use serde_json::{json, Value};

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
        let symbol = pair.base.clone() + &pair.quote;
        format!(
            r#"{{
                "arg": {{
                    "instId": "{symbol}"
                }},
                "data": [{{
                    "bids": [["{b_price:.1}", "{b_qty:.1}"]],
                    "asks": [["{a_price:.1}", "{a_qty:.1}"]]
                }}]
            }}"#,
        )
    }

    fn create_test_adapter() -> (Arc<DashMap<TradingPair, TopOfBook>>, BitgetTobAdapter) {
        let top_of_books = Arc::new(DashMap::new());
        let pairs_converter = PairsConverter::new(
            &[test_create_pair(BTC, USDT), test_create_pair(ETH, USDT)],
            "",
        );
        let bitget_tob_adapter = BitgetTobAdapter::new(top_of_books.clone(), pairs_converter);
        (top_of_books, bitget_tob_adapter)
    }

    fn create_text_message(json: &str) -> WsMessage {
        WsMessage::Text(json.into())
    }

    #[tokio::test]
    async fn handle_connection_close_clears_tob() {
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
        let url = adapter.generate_url().await;

        assert_eq!(url, Ok("wss://ws.bitget.com/v2/ws/public".into()));
    }

    #[tokio::test]
    async fn subscription_message_has_correct_format() {
        fn sort_args(mut v: Value) -> Value {
            if let Some(args) = v["args"].as_array_mut() {
                args.sort_by_key(|item| item["inst_id"].as_str().unwrap().to_string());
            }

            v
        }

        let (_, adapter) = create_test_adapter();

        let expected = json!({
            "op": "subscribe",
            "args": [
                {
                    "inst_type": "SPOT",
                    "channel": "books1",
                    "inst_id": "BTCUSDT"
                },
                {
                    "inst_type": "SPOT",
                    "channel": "books1",
                    "inst_id": "ETHUSDT"
                }
            ]
        });

        let actual = adapter.generate_subscription_message().await.unwrap();
        let actual: Value = serde_json::from_str(&actual).unwrap();

        assert_eq!(sort_args(actual), sort_args(expected));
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
    async fn ignores_non_orderbook_message() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{"event":"login","code":"0"}"#;

        // Should complete without error
        let result = adapter.handle_message(&create_text_message(json)).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn rejects_message_with_empty_data() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "arg": {
                "instId": "BTCUSDT"
            },
            "data": []
        }"#;

        let result = adapter.handle_message(&create_text_message(json)).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_message_with_empty_bids() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "arg": {
                "instId": "BTCUSDT"
            },
            "data": [{
                "bids": [],
                "asks": [["50001.0", "1.0"]]
            }]
        }"#;

        let result = adapter.handle_message(&create_text_message(json)).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_message_with_empty_asks() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "arg": {
                "instId": "BTCUSDT"
            },
            "data": [{
                "bids": [["50000.0", "1.0"]],
                "asks": []
            }]
        }"#;

        let result = adapter.handle_message(&create_text_message(json)).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_invalid_price_format() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "arg": {
                "instId": "BTCUSDT"
            },
            "data": [{
                "bids": [["not_a_number", "1.0"]],
                "asks": [["50001.0", "1.0"]]
            }]
        }"#;

        let result = adapter.handle_message(&create_text_message(json)).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_unknown_symbol() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "arg": {
                "instId": "UNKNOWN"
            },
            "data": [{
                "bids": [["50000.0", "1.0"]],
                "asks": [["50001.0", "1.0"]]
            }]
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
}
