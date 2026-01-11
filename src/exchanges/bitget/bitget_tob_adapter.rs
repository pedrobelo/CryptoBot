use crate::create_tob_adapter;
use crate::exchanges::exchange_error::ExchangeError;
use crate::exchanges::exchange_error::ExchangeError::UnexpectedMessageFromExchange;
use crate::exchanges::network::types::WsMessage;
use crate::exchanges::network::ws_adapter::WsAdapter;
use crate::exchanges::types::OrderLevel;
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

create_tob_adapter!(exchange = Bitget);

impl WsAdapter for BitgetTobAdapter {
    fn initialize(&self) -> Result<(), ExchangeError> {
        Ok(())
    }

    fn shutdown(&self) -> Result<(), ExchangeError> {
        self.get_tob()?.clear();

        Ok(())
    }

    fn get_ws_url(&self) -> String {
        "wss://ws.bitget.com/v2/ws/public".to_string()
    }

    fn get_subscription_message(&self) -> Option<String> {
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

        Some(serde_json::to_string(&sub).unwrap())
    }

    fn handle_message(&self, msg: &WsMessage) -> Result<(), ExchangeError> {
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

                self.top_of_books
                    .upgrade()
                    .ok_or(ExchangeError::Dropped)?
                    .insert(trading_pair.clone(), tob);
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
        let rest_client = Arc::new(BitgetRestClient::new());
        let top_of_books = Arc::new(DashMap::new());
        let pairs_converter = PairsConverter::new(
            &[test_create_pair(BTC, USDT), test_create_pair(ETH, USDT)],
            "",
        );
        let bitget_tob_adapter =
            BitgetTobAdapter::new(rest_client, Arc::downgrade(&top_of_books), pairs_converter);
        (top_of_books, bitget_tob_adapter)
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

        assert_eq!(url, "wss://ws.bitget.com/v2/ws/public");
    }

    #[test]
    fn subscription_message_has_correct_format() {
        let (_, adapter) = create_test_adapter();
        let sub_msg = adapter.get_subscription_message();

        assert!(sub_msg.is_some());
        let msg_str = sub_msg.unwrap();

        // Verify it's valid JSON
        let parsed: serde_json::Value = serde_json::from_str(&msg_str).unwrap();

        // Check structure
        assert_eq!(parsed["op"], "subscribe");
        assert!(parsed["args"].is_array());

        let args = parsed["args"].as_array().unwrap();
        assert_eq!(args.len(), 2); // BTC and ETH pairs

        // Check that both expected symbols are present
        let symbols: Vec<&str> = args
            .iter()
            .map(|arg| arg["inst_id"].as_str().unwrap())
            .collect();
        assert!(symbols.contains(&"BTCUSDT"));
        assert!(symbols.contains(&"ETHUSDT"));

        // Check channel and inst_type for first arg
        assert_eq!(args[0]["channel"], "books1");
        assert_eq!(args[0]["inst_type"], "SPOT");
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
    fn ignores_non_orderbook_message() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{"event":"login","code":"0"}"#;

        // Should complete without error
        let result = adapter.handle_message(&create_text_message(json));
        assert!(result.is_ok());
    }

    #[test]
    fn rejects_message_with_empty_data() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "arg": {
                "instId": "BTCUSDT"
            },
            "data": []
        }"#;

        let result = adapter.handle_message(&create_text_message(json));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_message_with_empty_bids() {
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

        let result = adapter.handle_message(&create_text_message(json));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_message_with_empty_asks() {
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

        let result = adapter.handle_message(&create_text_message(json));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_invalid_price_format() {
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

        let result = adapter.handle_message(&create_text_message(json));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_unknown_symbol() {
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
}
