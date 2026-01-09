use crate::create_tob_adapter;
use crate::exchanges::exchange_error::ExchangeError;
use crate::exchanges::network::types::WsMessage;
use crate::exchanges::network::ws_adapter::WsAdapter;
use crate::exchanges::types::OrderLevel;
use serde::Deserialize;
use tracing::warn;

create_tob_adapter!(exchange = Binance);

impl WsAdapter for BinanceTobAdapter {
    fn initialize(&self) -> Result<(), ExchangeError> {
        Ok(())
    }

    fn shutdown(&self) -> Result<(), ExchangeError> {
        self.get_tob()?.clear();

        Ok(())
    }

    fn get_ws_url(&self) -> String {
        let pairs_string = self.pairs_converter.get_all_symbols().join("/");

        format!(
            "wss://stream.binance.com:9443/stream?streams={}",
            pairs_string
        )
    }

    fn get_subscription_message(&self) -> Option<String> {
        None
    }

    fn handle_message(&self, msg: &WsMessage) -> Result<(), ExchangeError> {
        match msg {
            WsMessage::Text(text) => {
                let message: BinanceMessage = serde_json::from_slice(text.as_ref())?;
                let data = message.data;
                let trading_pair = self.pairs_converter.get_pair(&data.symbol)?;

                let tob = TopOfBook {
                    best_bid: OrderLevel {
                        price: data.bid_price.parse()?,
                        quantity: data.bid_qty.parse()?,
                    },
                    best_ask: OrderLevel {
                        price: data.ask_price.parse()?,
                        quantity: data.ask_qty.parse()?,
                    },
                };

                self.top_of_books
                    .upgrade()
                    .ok_or(ExchangeError::Dropped)?
                    .insert(trading_pair.clone(), tob);
            }
            WsMessage::Binary(bytes) => {
                warn!("Not expecting bytes: {bytes:?}");
            }
        }

        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct BinanceMessage {
    data: BinanceData,
}

#[derive(Debug, Deserialize)]
struct BinanceData {
    #[serde(rename = "s")]
    symbol: String,

    #[serde(rename = "b")]
    bid_price: String,

    #[serde(rename = "B")]
    bid_qty: String,

    #[serde(rename = "a")]
    ask_price: String,

    #[serde(rename = "A")]
    ask_qty: String,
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
                    price: b_lower,
                    quantity: b_upper,
                },
            best_ask:
                OrderLevel {
                    price: a_lower,
                    quantity: a_upper,
                },
        } = entry;
        let pair = pair.base.clone() + &pair.quote;
        format!(
            r#"{{
                "data": {{
                    "s": "{pair}",
                    "b": "{b_lower:.1}",
                    "B": "{b_upper:.1}",
                    "a": "{a_lower:.1}",
                    "A": "{a_upper:.1}"
                }}
            }}"#,
        )
    }

    fn create_test_adapter() -> (Arc<DashMap<TradingPair, TopOfBook>>, BinanceTobAdapter) {
        let rest_client = Arc::new(BinanceRestClient::new());
        let top_of_books = Arc::new(DashMap::new());
        let pairs_converter = PairsConverter::new(
            &[test_create_pair(BTC, USDT), test_create_pair(ETH, USDT)],
            "",
        );
        let binance_tob_adapter =
            BinanceTobAdapter::new(rest_client, Arc::downgrade(&top_of_books), pairs_converter);
        (top_of_books, binance_tob_adapter)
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

        // Check base URL
        assert!(url.starts_with("wss://stream.binance.com:9443/stream?streams="));

        // Extract and check streams
        let streams_part = url.split("streams=").nth(1).unwrap();
        let mut streams: Vec<&str> = streams_part.split('/').collect();
        streams.sort();

        let mut expected = vec!["BTCUSDT", "ETHUSDT"];
        expected.sort();

        assert_eq!(streams, expected);
    }

    #[test]
    fn subscription_message_is_none() {
        let (_, adapter) = create_test_adapter();
        assert!(adapter.get_subscription_message().is_none());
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
            "data": {
                "s": "BTCUSDT",
                "b": "not_a_number",
                "B": "1.0",
                "a": "50001.00",
                "A": "1.0"
            }
        }"#;

        let result = adapter.handle_message(&create_text_message(json));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_unknown_symbol() {
        let (_, adapter) = create_test_adapter();
        let json = r#"{
            "data": {
                "s": "UNKNOWN",
                "b": "50000.00",
                "B": "1.0",
                "a": "50001.00",
                "A": "1.0"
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
}
