use crate::exchanges::exchange_adapter::WsAdapter2;
use crate::exchanges::exchange_error2::ExchangeError2;
use crate::exchanges::exchange_error2::ExchangeError2::UnexpectedMessageFromExchange;
use crate::exchanges::mexc::mexc_proto::push_data::push_data_v3_api_wrapper::Body::PublicAggreBookTicker;
use crate::exchanges::mexc::mexc_proto::push_data::PushDataV3ApiWrapper;
use crate::exchanges::network::types::WsMessage;
use crate::exchanges::types::{OrderLevel, TopOfBook, TradingPair};
use crate::exchanges::utils::pairs_converter::PairsConverter;
use dashmap::DashMap;
use prost::Message;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::warn;

#[allow(dead_code)]
pub struct MexcTobAdapter {
    top_of_books: Arc<DashMap<TradingPair, TopOfBook>>,
    pairs_converter: PairsConverter,
}

impl MexcTobAdapter {
    pub fn new(
        top_of_books: Arc<DashMap<TradingPair, TopOfBook>>,
        pairs_converter: PairsConverter,
    ) -> MexcTobAdapter {
        Self {
            top_of_books,
            pairs_converter,
        }
    }
}

impl WsAdapter2 for MexcTobAdapter {
    async fn handle_connection_close(&self) {
        self.top_of_books.clear();
    }

    async fn generate_url(&self) -> Result<String, ExchangeError2> {
        Ok("wss://wbs-api.mexc.com/ws".to_string())
    }

    async fn generate_subscription_message(&self) -> Result<String, ExchangeError2> {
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
            Ok(json_str) => Ok(json_str),
            Err(_) => panic!("Could not serialize subscription message {subscription:?}"),
        }
    }

    async fn handle_message(&self, msg: &WsMessage) -> Result<(), ExchangeError2> {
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

                self.top_of_books.insert(trading_pair, top_of_book);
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
        let top_of_books = Arc::new(DashMap::new());
        let pairs_converter = PairsConverter::new(
            &[test_create_pair(BTC, USDT), test_create_pair(ETH, USDT)],
            "",
        );
        let mexc_tob_adapter = MexcTobAdapter::new(top_of_books.clone(), pairs_converter);
        (top_of_books, mexc_tob_adapter)
    }

    fn create_binary_message(bytes: Vec<u8>) -> WsMessage {
        WsMessage::Binary(bytes.into())
    }

    //noinspection DuplicatedCode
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
    async fn generate_url_returns_correct_format() {
        let (_, adapter) = create_test_adapter();
        let url = adapter.generate_url().await.unwrap();
        assert_eq!(url, "wss://wbs-api.mexc.com/ws");
    }

    #[tokio::test]
    async fn subscription_message_has_correct_format() {
        let (_, adapter) = create_test_adapter();
        let subscription = adapter.generate_subscription_message().await.unwrap();

        let expected = r#"
            {
                "method": "SUBSCRIPTION",
                "params": [
                    "spot@public.aggre.bookTicker.v3.api.pb@10ms@BTCUSDT",
                    "spot@public.aggre.bookTicker.v3.api.pb@10ms@ETHUSDT"
                ]
            }
            "#;

        let actual: serde_json::Value = serde_json::from_str(&subscription).unwrap();
        let expected: serde_json::Value = serde_json::from_str(expected).unwrap();

        assert_eq!(actual, expected);
    }

    #[tokio::test]
    async fn handles_valid_message() {
        let (tob, adapter) = create_test_adapter();

        let pair = test_create_pair(BTC, USDT);
        let tob_entry = test_create_tob_entry(1);
        let symbol = pair.base.clone() + &pair.quote;
        let tob_binary = create_tob_protobuf(&symbol, &tob_entry);

        adapter
            .handle_message(&create_binary_message(tob_binary))
            .await
            .expect("Should not panic!");

        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair, tob_entry)]));
    }

    #[tokio::test]
    async fn updates_existing_tob() {
        let (tob, adapter) = create_test_adapter();

        let pair = test_create_pair(BTC, USDT);
        let symbol = pair.base.clone() + &pair.quote;

        let tob_entry_1 = test_create_tob_entry(1);
        let tob_binary_1 = create_tob_protobuf(&symbol, &tob_entry_1);

        let tob_entry_2 = test_create_tob_entry(2);
        let tob_binary_2 = create_tob_protobuf(&symbol, &tob_entry_2);

        adapter
            .handle_message(&create_binary_message(tob_binary_1))
            .await
            .expect("Should not panic!");
        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair.clone(), tob_entry_1)]));

        adapter
            .handle_message(&create_binary_message(tob_binary_2))
            .await
            .expect("Should not panic!");
        assert_tobs_are_equal(&tob, &test_create_tob(vec![(pair, tob_entry_2)]));
    }

    #[tokio::test]
    async fn rejects_invalid_protobuf() {
        let (_, adapter) = create_test_adapter();
        let invalid_bytes = vec![0xFF, 0xFF, 0xFF, 0xFF];
        let result = adapter
            .handle_message(&create_binary_message(invalid_bytes))
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_invalid_price_format() {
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
            body: Some(PublicAggreBookTicker(book_ticker)),
        };

        let mut buf = Vec::new();
        wrapper.encode(&mut buf).unwrap();

        let result = adapter.handle_message(&create_binary_message(buf)).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_unknown_symbol() {
        let (_, adapter) = create_test_adapter();
        let tob_entry = test_create_tob_entry(1);
        let tob_binary = create_tob_protobuf("UNKNOWN", &tob_entry);

        let result = adapter
            .handle_message(&create_binary_message(tob_binary))
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_message_with_wrong_body_type() {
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

        let result = adapter.handle_message(&create_binary_message(buf)).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn handles_text_message_without_error() {
        let (_, adapter) = create_test_adapter();
        let msg = WsMessage::Text("Some text".into());

        // Should complete without error, just log warning
        adapter.handle_message(&msg).await.unwrap();
    }

    #[tokio::test]
    async fn handles_multiple_pairs_independently() {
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
            .await
            .expect("Should not panic!");
        adapter
            .handle_message(&create_binary_message(eth_tob_binary))
            .await
            .expect("Should not panic!");

        assert_tobs_are_equal(
            &tob,
            &test_create_tob(vec![(btc_pair, btc_tob_entry), (eth_pair, eth_tob_entry)]),
        );
    }
}
