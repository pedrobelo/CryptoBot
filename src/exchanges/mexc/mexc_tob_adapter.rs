use crate::create_tob_adapter;
use crate::exchanges::exchange_error::ExchangeError;
use crate::exchanges::exchange_error::ExchangeError::UnexpectedMessageFromExchange;
use crate::exchanges::mexc::mexc_proto::push_data::push_data_v3_api_wrapper::Body::PublicAggreBookTicker;
use crate::exchanges::mexc::mexc_proto::push_data::PushDataV3ApiWrapper;
use crate::exchanges::network::types::WsMessage;
use crate::exchanges::network::ws_adapter::WsAdapter;
use crate::exchanges::types::OrderLevel;
use prost::Message;
use serde::{Deserialize, Serialize};
use tracing::warn;

create_tob_adapter!(exchange = Mexc);

impl WsAdapter for MexcTobAdapter {
    fn initialize(&self) -> Result<(), ExchangeError> {
        Ok(())
    }

    fn shutdown(&self) -> Result<(), ExchangeError> {
        self.get_tob()?.clear();

        Ok(())
    }

    fn get_ws_url(&self) -> String {
        "wss://wbs-api.mexc.com/ws".to_string()
    }

    fn get_subscription_message(&self) -> Option<String> {
        let channels = self
            .pairs_converter
            .get_all_symbols()
            .into_iter()
            .map(|ticker| format!("spot@public.aggre.bookTicker.v3.api.pb@10ms@{}", ticker))
            .collect::<Vec<String>>();

        let subscription = SubscriptionMessage {
            method: "SUBSCRIPTION".to_string(),
            params: channels,
        };

        match serde_json::to_string(&subscription) {
            Ok(json_str) => Some(json_str),
            Err(_) => panic!("Could not serialize subscription message {subscription:?}"),
        }
    }

    fn handle_message(&self, msg: &WsMessage) -> Result<(), ExchangeError> {
        match msg {
            WsMessage::Text(text) => {
                warn!("Not expecting bytes: {text:?}");
            }
            WsMessage::Binary(bytes) => {
                let wrapper = PushDataV3ApiWrapper::decode(bytes.as_ref())?;

                // Extract the book ticker from the one of body field
                let book_ticker = match wrapper.body {
                    Some(PublicAggreBookTicker(aggre)) => aggre,
                    _ => {
                        return Err(UnexpectedMessageFromExchange(format!(
                            "Expected PublicBookTicker in wrapper body: {wrapper:?}"
                        )));
                    }
                };

                // Get symbol from wrapper
                let symbol = wrapper.symbol.as_deref().unwrap_or("");

                // Look up trading pair from the hashmap
                let trading_pair = self.pairs_converter.get_pair(symbol)?;

                let top_of_book = TopOfBook {
                    best_bid: OrderLevel {
                        price: book_ticker.bid_price.parse()?,
                        quantity: book_ticker.bid_quantity.parse()?,
                    },
                    best_ask: OrderLevel {
                        price: book_ticker.ask_price.parse()?,
                        quantity: book_ticker.ask_quantity.parse()?,
                    },
                };

                self.get_tob()?.insert(trading_pair, top_of_book);
            }
        }

        Ok(())
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct SubscriptionMessage {
    method: String,
    params: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::mexc::mexc_proto::push_data::push_data_v3_api_wrapper::Body;
    use crate::exchanges::mexc::mexc_proto::push_data::{
        PublicAggreBookTickerV3Api, PushDataV3ApiWrapper,
    };
    use crate::exchanges::network::types::WsMessage;
    use crate::exchanges::test_utils::{
        assert_tobs_are_equal, test_create_pair, test_create_tob, test_create_tob_entry,
    };
    use crate::exchanges::types::{OrderLevel, TopOfBook, TradingPair};
    use prost::Message;
    use std::sync::Arc;

    const BTC: &str = "BTC";
    const ETH: &str = "ETH";
    const USDT: &str = "USDT";

    fn create_tob_protobuf(symbol: &str, entry: &TopOfBook) -> Vec<u8> {
        let TopOfBook {
            best_bid:
                OrderLevel {
                    price: bid_price,
                    quantity: bid_qty,
                },
            best_ask:
                OrderLevel {
                    price: ask_price,
                    quantity: ask_qty,
                },
        } = entry;

        let book_ticker = PublicAggreBookTickerV3Api {
            bid_price: bid_price.to_string(),
            bid_quantity: bid_qty.to_string(),
            ask_price: ask_price.to_string(),
            ask_quantity: ask_qty.to_string(),
        };

        let wrapper = PushDataV3ApiWrapper {
            channel: "".to_string(),
            symbol: Some(symbol.to_string()),
            symbol_id: None,
            create_time: None,
            send_time: None,
            body: Some(PublicAggreBookTicker(book_ticker)),
        };

        let mut buf = Vec::new();
        wrapper.encode(&mut buf).unwrap();
        buf
    }

    fn create_test_adapter() -> (Arc<DashMap<TradingPair, TopOfBook>>, MexcTobAdapter) {
        let rest_client = Arc::new(MexcRestClient::new());
        let top_of_books = Arc::new(DashMap::new());
        let pairs_converter = PairsConverter::new(
            &[test_create_pair(BTC, USDT), test_create_pair(ETH, USDT)],
            "",
        );
        let mexc_tob_adapter =
            MexcTobAdapter::new(rest_client, Arc::downgrade(&top_of_books), pairs_converter);
        (top_of_books, mexc_tob_adapter)
    }

    fn create_binary_message(bytes: Vec<u8>) -> WsMessage {
        WsMessage::Binary(bytes.into())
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
        assert_eq!(url, "wss://wbs-api.mexc.com/ws");
    }

    #[test]
    fn subscription_message_has_correct_format() {
        let (_, adapter) = create_test_adapter();
        let subscription = adapter.get_subscription_message();

        assert!(subscription.is_some());
        let sub_json = subscription.unwrap();

        let parsed: SubscriptionMessage = serde_json::from_str(&sub_json).unwrap();
        assert_eq!(parsed.method, "SUBSCRIPTION");
        assert_eq!(parsed.params.len(), 2);

        // Check that both expected channels are present
        let mut params = parsed.params.clone();
        params.sort();

        let mut expected = vec![
            "spot@public.aggre.bookTicker.v3.api.pb@10ms@BTCUSDT",
            "spot@public.aggre.bookTicker.v3.api.pb@10ms@ETHUSDT",
        ];
        expected.sort();

        assert_eq!(params, expected);
    }

    #[test]
    fn handles_valid_message() {
        let (tob, adapter) = create_test_adapter();

        let pair = test_create_pair(BTC, USDT);
        let tob_entry = test_create_tob_entry(1);
        let symbol = pair.base.clone() + &pair.quote;
        let tob_binary = create_tob_protobuf(&symbol, &tob_entry);

        adapter
            .handle_message(&create_binary_message(tob_binary))
            .unwrap();

        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair, tob_entry)]));
    }

    #[test]
    fn updates_existing_tob() {
        let (tob, adapter) = create_test_adapter();

        let pair = test_create_pair(BTC, USDT);
        let symbol = pair.base.clone() + &pair.quote;

        let tob_entry_1 = test_create_tob_entry(1);
        let tob_binary_1 = create_tob_protobuf(&symbol, &tob_entry_1);

        let tob_entry_2 = test_create_tob_entry(2);
        let tob_binary_2 = create_tob_protobuf(&symbol, &tob_entry_2);

        adapter
            .handle_message(&create_binary_message(tob_binary_1))
            .unwrap();
        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair.clone(), tob_entry_1)]));

        adapter
            .handle_message(&create_binary_message(tob_binary_2))
            .unwrap();
        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair, tob_entry_2)]));
    }

    #[test]
    fn rejects_invalid_protobuf() {
        let (_, adapter) = create_test_adapter();
        let invalid_bytes = vec![0xFF, 0xFF, 0xFF, 0xFF];
        let result = adapter.handle_message(&create_binary_message(invalid_bytes));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_invalid_price_format() {
        let (_, adapter) = create_test_adapter();

        let book_ticker = PublicAggreBookTickerV3Api {
            bid_price: "not_a_number".to_string(),
            bid_quantity: "1.0".to_string(),
            ask_price: "50001.0".to_string(),
            ask_quantity: "1.0".to_string(),
        };

        let wrapper = PushDataV3ApiWrapper {
            channel: "".to_string(),
            symbol: Some("BTCUSDT".to_string()),
            symbol_id: None,
            create_time: None,
            send_time: None,
            body: Some(Body::PublicAggreBookTicker(book_ticker)),
        };

        let mut buf = Vec::new();
        wrapper.encode(&mut buf).unwrap();

        let result = adapter.handle_message(&create_binary_message(buf));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_unknown_symbol() {
        let (_, adapter) = create_test_adapter();
        let tob_entry = test_create_tob_entry(1);
        let tob_binary = create_tob_protobuf("UNKNOWN", &tob_entry);

        let result = adapter.handle_message(&create_binary_message(tob_binary));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_message_with_wrong_body_type() {
        let (_, adapter) = create_test_adapter();

        let wrapper = PushDataV3ApiWrapper {
            channel: "".to_string(),
            symbol: Some("BTCUSDT".to_string()),
            symbol_id: None,
            create_time: None,
            send_time: None,
            body: None, // Wrong body type
        };

        let mut buf = Vec::new();
        wrapper.encode(&mut buf).unwrap();

        let result = adapter.handle_message(&create_binary_message(buf));
        assert!(result.is_err());
    }

    #[test]
    fn handles_text_message_without_error() {
        let (_, adapter) = create_test_adapter();
        let msg = WsMessage::Text("Some text".into());

        // Should complete without error, just log warning
        adapter.handle_message(&msg).unwrap();
    }

    #[test]
    fn handles_multiple_pairs_independently() {
        let (tob, adapter) = create_test_adapter();

        let btc_pair = test_create_pair(BTC, USDT);
        let btc_symbol = btc_pair.base.clone() + &btc_pair.quote;
        let btc_tob_entry = test_create_tob_entry(1);
        let btc_tob_binary = create_tob_protobuf(&btc_symbol, &btc_tob_entry);

        let eth_pair = test_create_pair(ETH, USDT);
        let eth_symbol = eth_pair.base.clone() + &eth_pair.quote;
        let eth_tob_entry = test_create_tob_entry(2);
        let eth_tob_binary = create_tob_protobuf(&eth_symbol, &eth_tob_entry);

        adapter
            .handle_message(&create_binary_message(btc_tob_binary))
            .unwrap();
        adapter
            .handle_message(&create_binary_message(eth_tob_binary))
            .unwrap();

        assert_tobs_are_equal(
            &tob,
            &test_create_tob(vec![(btc_pair, btc_tob_entry), (eth_pair, eth_tob_entry)]),
        );
    }
}
