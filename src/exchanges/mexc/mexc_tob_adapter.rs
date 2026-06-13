use crate::exchanges::exchange_adapter::WsAdapter2;
use crate::exchanges::mexc::mexc_proto::push_data::push_data_v3_api_wrapper::Body::PublicAggreBookTicker;
use crate::exchanges::mexc::mexc_proto::push_data::PushDataV3ApiWrapper;
use crate::exchanges::network::types::WsMessage;
use crate::exchanges::types::top_of_book::{PriceLevel, TopOfBook};
use crate::exchanges::types::top_of_books::TopOfBooksWriter;
use crate::exchanges::utils::pairs_converter::PairsConverter;
use anyhow::{bail, Result};
use prost::Message;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use tracing::warn;

#[allow(dead_code)]
pub struct MexcTobAdapter {
    top_of_books_writer: TopOfBooksWriter,
    pairs_converter: PairsConverter,
}

impl MexcTobAdapter {
    pub fn new(
        top_of_books_writer: TopOfBooksWriter,
        pairs_converter: PairsConverter,
    ) -> MexcTobAdapter {
        Self {
            top_of_books_writer,
            pairs_converter,
        }
    }
}

impl WsAdapter2 for MexcTobAdapter {
    async fn generate_url(&self) -> Result<String> {
        Ok("wss://wbs-api.mexc.com/ws".to_string())
    }

    async fn generate_subscription_message(&self) -> Result<Option<String>> {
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
            Ok(json_str) => Ok(Some(json_str)),
            Err(_) => panic!("Could not serialize subscription message {subscription:?}"),
        }
    }

    // Production code fixes
    async fn handle_message(&self, msg: &WsMessage) -> Result<()> {
        match msg {
            WsMessage::Text(text) => {
                warn!("Not expecting text: {text:?}");
            }
            WsMessage::Binary(bytes) => {
                let wrapper = PushDataV3ApiWrapper::decode(bytes.as_ref())?;

                let book_ticker = match wrapper.body {
                    Some(PublicAggreBookTicker(aggre)) => aggre,
                    _ => bail!("Expected PublicBookTicker in wrapper body: {wrapper:?}"),
                };

                let symbol = wrapper.symbol.as_deref().unwrap_or("");
                let trading_pair = self.pairs_converter.get_pair(symbol)?;

                let snapshot = TopOfBook {
                    bid: PriceLevel {
                        price: Decimal::from_str(&book_ticker.bid_price)?,
                        size: Decimal::from_str(&book_ticker.bid_quantity)?,
                    },
                    ask: PriceLevel {
                        price: Decimal::from_str(&book_ticker.ask_price)?,
                        size: Decimal::from_str(&book_ticker.ask_quantity)?,
                    },
                };

                self.top_of_books_writer.write(&trading_pair, snapshot)?;
            }
        }

        Ok(())
    }

    async fn handle_connection_close(&self) {
        self.top_of_books_writer.clean();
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
    use crate::exchanges::test_utils::{test_create_pairs_converter, test_create_tob_snapshot};
    use crate::exchanges::types::top_of_books::{create_top_of_books, TopOfBooksReader};
    use crate::types::trading_pair::TradingPair;
    use prost::Message;

    const BTC: &str = "BTC";
    const ETH: &str = "ETH";
    const USDT: &str = "USDT";

    // ── Helpers ────────────────────────────────────────────────────────────────

    fn create_test_adapter() -> (TopOfBooksReader, MexcTobAdapter) {
        let pairs = [TradingPair::new(BTC, USDT), TradingPair::new(ETH, USDT)]
            .into_iter()
            .collect();
        let (writer, reader) = create_top_of_books(&pairs);
        let pairs_converter = test_create_pairs_converter(&pairs);
        (reader, MexcTobAdapter::new(writer, pairs_converter))
    }

    fn tob_message(symbol: &str, snap: &TopOfBook) -> WsMessage {
        let TopOfBook {
            bid:
                PriceLevel {
                    price: bid_price,
                    size: bid_size,
                },
            ask:
                PriceLevel {
                    price: ask_price,
                    size: ask_size,
                },
        } = snap;
        let book_ticker = PublicAggreBookTickerV3Api {
            bid_price: bid_price.to_string(),
            bid_quantity: bid_size.to_string(),
            ask_price: ask_price.to_string(),
            ask_quantity: ask_size.to_string(),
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
        WsMessage::Binary(buf.into())
    }

    fn invalid_body_message(symbol: &str) -> WsMessage {
        let wrapper = PushDataV3ApiWrapper {
            channel: "".to_string(),
            symbol: Some(symbol.to_string()),
            symbol_id: None,
            create_time: None,
            send_time: None,
            body: None,
        };
        let mut buf = Vec::new();
        wrapper.encode(&mut buf).unwrap();
        WsMessage::Binary(buf.into())
    }

    fn symbol(pair: &TradingPair) -> String {
        format!("{}_{}", pair.base, pair.quote)
    }

    // ── URL / subscription ─────────────────────────────────────────────────────

    #[tokio::test]
    async fn ws_url_has_correct_format() {
        let (_, adapter) = create_test_adapter();
        assert_eq!(
            adapter.generate_url().await.unwrap(),
            "wss://wbs-api.mexc.com/ws"
        );
    }

    #[tokio::test]
    async fn subscription_message_has_correct_format() {
        let (_, adapter) = create_test_adapter();
        let msg: serde_json::Value = serde_json::from_str(
            &adapter
                .generate_subscription_message()
                .await
                .unwrap()
                .unwrap(),
        )
        .unwrap();

        assert_eq!(msg["method"], "SUBSCRIPTION");

        let mut params: Vec<&str> = msg["params"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        params.sort();

        assert_eq!(
            params,
            [
                "spot@public.aggre.bookTicker.v3.api.pb@10ms@BTC_USDT",
                "spot@public.aggre.bookTicker.v3.api.pb@10ms@ETH_USDT",
            ]
        );
    }

    // ── Message handling ───────────────────────────────────────────────────────

    #[tokio::test]
    async fn writes_tob_on_valid_message() {
        let (reader, adapter) = create_test_adapter();
        let pair = TradingPair::new(BTC, USDT);
        let snap = test_create_tob_snapshot(1);

        adapter
            .handle_message(&tob_message(&symbol(&pair), &snap))
            .await
            .unwrap();

        assert_eq!(snap, reader.read(&pair).unwrap());
    }

    #[tokio::test]
    async fn overwrites_tob_on_subsequent_message() {
        let (reader, adapter) = create_test_adapter();
        let pair = TradingPair::new(BTC, USDT);

        adapter
            .handle_message(&tob_message(&symbol(&pair), &test_create_tob_snapshot(1)))
            .await
            .unwrap();
        adapter
            .handle_message(&tob_message(&symbol(&pair), &test_create_tob_snapshot(2)))
            .await
            .unwrap();

        assert_eq!(test_create_tob_snapshot(2), reader.read(&pair).unwrap());
    }

    #[tokio::test]
    async fn tracks_multiple_pairs_independently() {
        let (reader, adapter) = create_test_adapter();
        let btc = TradingPair::new(BTC, USDT);
        let eth = TradingPair::new(ETH, USDT);
        let btc_snap = test_create_tob_snapshot(1);
        let eth_snap = test_create_tob_snapshot(2);

        adapter
            .handle_message(&tob_message(&symbol(&btc), &btc_snap))
            .await
            .unwrap();
        adapter
            .handle_message(&tob_message(&symbol(&eth), &eth_snap))
            .await
            .unwrap();

        assert_eq!(btc_snap, reader.read(&btc).unwrap());
        assert_eq!(eth_snap, reader.read(&eth).unwrap());
    }

    #[tokio::test]
    async fn ignores_text_message() {
        let (_, adapter) = create_test_adapter();
        adapter
            .handle_message(&WsMessage::Text("some text".into()))
            .await
            .unwrap();
    }

    // ── Rejection / error cases ────────────────────────────────────────────────

    #[tokio::test]
    async fn rejects_invalid_protobuf() {
        let (_, adapter) = create_test_adapter();
        let result = adapter
            .handle_message(&WsMessage::Binary(vec![0xFF, 0xFF, 0xFF, 0xFF].into()))
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn rejects_unknown_symbol() {
        let (_, adapter) = create_test_adapter();
        assert!(
            adapter
                .handle_message(&tob_message("UNKNOWN", &test_create_tob_snapshot(1)))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn rejects_non_numeric_price() {
        let (_, adapter) = create_test_adapter();
        let snap = test_create_tob_snapshot(1);
        // Build a ticker with a bad bid_price by hand
        let book_ticker = PublicAggreBookTickerV3Api {
            bid_price: "not_a_number".to_string(),
            bid_quantity: snap.bid.size.to_string(),
            ask_price: snap.ask.price.to_string(),
            ask_quantity: snap.ask.price.to_string(),
        };
        let wrapper = PushDataV3ApiWrapper {
            channel: "".to_string(),
            symbol: Some("BTC_USDT".to_string()),
            symbol_id: None,
            create_time: None,
            send_time: None,
            body: Some(PublicAggreBookTicker(book_ticker)),
        };
        let mut buf = Vec::new();
        wrapper.encode(&mut buf).unwrap();

        assert!(
            adapter
                .handle_message(&WsMessage::Binary(buf.into()))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn rejects_missing_body() {
        let (_, adapter) = create_test_adapter();
        assert!(
            adapter
                .handle_message(&invalid_body_message("BTC_USDT"))
                .await
                .is_err()
        );
    }

    // ── Connection lifecycle ───────────────────────────────────────────────────

    #[tokio::test]
    async fn connection_close_clears_all_tobs() {
        let (reader, adapter) = create_test_adapter();
        let btc = TradingPair::new(BTC, USDT);
        let eth = TradingPair::new(ETH, USDT);

        adapter
            .handle_message(&tob_message(&symbol(&btc), &test_create_tob_snapshot(1)))
            .await
            .unwrap();
        adapter
            .handle_message(&tob_message(&symbol(&eth), &test_create_tob_snapshot(2)))
            .await
            .unwrap();

        adapter.handle_connection_close().await;

        assert_eq!(TopOfBook::default(), reader.read(&btc).unwrap());
        assert_eq!(TopOfBook::default(), reader.read(&eth).unwrap());
    }
}
