use crate::exchanges::exchange_adapter::WsAdapter2;
use crate::exchanges::kucoin::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::exchanges::network::types::WsMessage;
use crate::exchanges::types::top_of_book::{PriceLevel, TopOfBook};
use crate::exchanges::types::top_of_books::TopOfBooksWriter;
use crate::exchanges::utils::pairs_converter::PairsConverter;
use anyhow::Result;
use rust_decimal::Decimal;
use serde::Deserialize;
use tracing::warn;

#[allow(dead_code)]
pub struct KucoinTobAdapter<T: HttpTransport> {
    top_of_books_writer: TopOfBooksWriter,
    pairs_converter: PairsConverter,
    rest_client: RestClient<T>,
}

#[allow(dead_code)]
impl<T: HttpTransport> KucoinTobAdapter<T> {
    pub fn new(
        top_of_books_writer: TopOfBooksWriter,
        pairs_converter: PairsConverter,
        rest_client: RestClient<T>,
    ) -> KucoinTobAdapter<T> {
        Self {
            top_of_books_writer,
            pairs_converter,
            rest_client,
        }
    }
}

impl<T: HttpTransport + 'static> WsAdapter2 for KucoinTobAdapter<T> {
    async fn generate_url(&self) -> Result<String> {
        let (endpoint, token) = self.rest_client.get_public_token().await?;
        Ok(format!("{endpoint}?token={token}"))
    }

    async fn generate_subscription_message(&self) -> Result<Option<String>> {
        let pairs_string = self.pairs_converter.get_all_symbols().join(",");

        // Topic: /spotMarket/level1:{symbols}
        let topic = format!("/spotMarket/level1:{}", pairs_string);

        let sub_msg = serde_json::json!({
            "id": chrono::Utc::now().timestamp_millis(),
            "type": "subscribe",
            "topic": topic,
            "response": false
        });

        Ok(Some(sub_msg.to_string()))
    }

    async fn handle_message(&self, msg: &WsMessage) -> Result<()> {
        match msg {
            WsMessage::Text(text) => {
                if text.contains("\"welcome\"") {
                    return Ok(());
                }

                // Deserialize generic wrapper
                let message: KucoinLevel1Msg = serde_json::from_slice(text.as_ref())?;

                // Only process real update messages
                if message.r#type == "message" {
                    let trading_pair_str = message.topic.split(':').nth(1).ok_or_else(|| {
                        anyhow::anyhow!("Failed to parse trading pair str from {}", message.topic)
                    })?;
                    let trading_pair = self.pairs_converter.get_pair(trading_pair_str)?;

                    let data = message.data;
                    self.top_of_books_writer.write(
                        &trading_pair,
                        TopOfBook {
                            bid: PriceLevel {
                                price: data.bids.0,
                                size: data.bids.1,
                            },
                            ask: PriceLevel {
                                price: data.asks.0,
                                size: data.asks.1,
                            },
                        },
                    )?;
                }
            }
            WsMessage::Binary(bytes) => {
                warn!("Received unexpected binary: {bytes:?}");
            }
        }

        Ok(())
    }

    async fn handle_connection_close(&self) {
        self.top_of_books_writer.clean();
    }
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct KucoinLevel1Msg {
    topic: String,
    r#type: String,
    subject: String,
    data: Level1Data,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct Level1Data {
    #[serde(deserialize_with = "deserialize_decimal_pair")]
    bids: (Decimal, Decimal),
    #[serde(deserialize_with = "deserialize_decimal_pair")]
    asks: (Decimal, Decimal),
    timestamp: u64,
}

fn deserialize_decimal_pair<'de, D>(deserializer: D) -> Result<(Decimal, Decimal), D::Error>
where
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(deserializer)
}

//noinspection DuplicatedCode
#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::network::rest::rest_http::MockHttpTransport;
    use crate::exchanges::network::types::WsMessage;
    use crate::exchanges::test_utils::{test_create_pair, test_create_tob_snapshot};
    use crate::exchanges::types::top_of_books::{create_top_of_books, TopOfBooksReader};
    use crate::types::trading_pair::TradingPair;
    use std::collections::HashMap;

    const BTC: &str = "BTC";
    const ETH: &str = "ETH";
    const USDT: &str = "USDT";

    // ── Helpers ────────────────────────────────────────────────────────────────

    fn make_ws_token_response() -> String {
        r#"{
            "code": "200000",
            "data": {
                "token": "abc123token",
                "instanceServers": [{
                    "endpoint": "wss://ws-api.kucoin.com/endpoint",
                    "encrypt": true,
                    "protocol": "websocket",
                    "pingInterval": 18000,
                    "pingTimeout": 10000
                }]
            }
        }"#
        .to_string()
    }

    fn create_test_adapter() -> (TopOfBooksReader, KucoinTobAdapter<MockHttpTransport>) {
        let pairs = &[test_create_pair(BTC, USDT), test_create_pair(ETH, USDT)];
        let (writer, reader) = create_top_of_books(pairs);
        let pairs_converter = PairsConverter::new(pairs, "-");

        let mut mock_transport = MockHttpTransport::default();
        mock_transport
            .expect_post()
            .returning(|_, _, _: HashMap<String, String>, _| Ok(make_ws_token_response()));

        let adapter = KucoinTobAdapter::new(
            writer,
            pairs_converter.clone(),
            RestClient::new(
                "".into(),
                "".into(),
                "".into(),
                pairs_converter,
                mock_transport,
            ),
        );
        (reader, adapter)
    }

    fn tob_message(pair: &TradingPair, snap: &TopOfBook) -> WsMessage {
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

        let symbol = format!("{}-{}", pair.base, pair.quote);

        let json = serde_json::json!({
            "type": "message",
            "subject": "level1",
            "topic": format!("/spotMarket/level1:{symbol}"),
            "data": {
                "bids": [format!("{bid_price:.1}"), format!("{bid_size:.1}")],
                "asks": [format!("{ask_price:.1}"), format!("{ask_size:.1}")],
                "timestamp": 1729816058766u64,
            }
        });

        WsMessage::Text(json.to_string().into())
    }

    fn invalid_data_message(data_json: &str) -> WsMessage {
        let json = format!(
            r#"{{"type":"message","topic":"/spotMarket/level1:BTC-USDT","data":{data_json}}}"#
        );
        WsMessage::Text(json.into())
    }

    // ── URL / subscription ─────────────────────────────────────────────────────

    #[tokio::test]
    async fn ws_url_has_correct_format() {
        let (_, adapter) = create_test_adapter();
        let url = adapter.generate_url().await.unwrap();
        assert_eq!(url, "wss://ws-api.kucoin.com/endpoint?token=abc123token");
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

        assert_eq!(msg["type"], "subscribe");
        assert_eq!(msg["response"], false);
        assert!(msg["id"].is_number());

        let topic = msg["topic"].as_str().unwrap();
        assert!(topic.starts_with("/spotMarket/level1:"));

        let mut symbols: Vec<&str> = topic.split(':').nth(1).unwrap().split(',').collect();
        symbols.sort();
        assert_eq!(symbols, ["BTC-USDT", "ETH-USDT"]);
    }

    // ── Message handling ───────────────────────────────────────────────────────

    #[tokio::test]
    async fn writes_tob_on_valid_message() {
        let (reader, adapter) = create_test_adapter();
        let pair = test_create_pair(BTC, USDT);
        let snap = test_create_tob_snapshot(1);

        adapter
            .handle_message(&tob_message(&pair, &snap))
            .await
            .unwrap();

        assert_eq!(snap, reader.read(&pair).unwrap());
    }

    #[tokio::test]
    async fn overwrites_tob_on_subsequent_message() {
        let (reader, adapter) = create_test_adapter();
        let pair = test_create_pair(BTC, USDT);

        adapter
            .handle_message(&tob_message(&pair, &test_create_tob_snapshot(1)))
            .await
            .unwrap();
        adapter
            .handle_message(&tob_message(&pair, &test_create_tob_snapshot(2)))
            .await
            .unwrap();

        assert_eq!(test_create_tob_snapshot(2), reader.read(&pair).unwrap());
    }

    #[tokio::test]
    async fn tracks_multiple_pairs_independently() {
        let (reader, adapter) = create_test_adapter();
        let btc = test_create_pair(BTC, USDT);
        let eth = test_create_pair(ETH, USDT);
        let btc_snap = test_create_tob_snapshot(1);
        let eth_snap = test_create_tob_snapshot(2);

        adapter
            .handle_message(&tob_message(&btc, &btc_snap))
            .await
            .unwrap();
        adapter
            .handle_message(&tob_message(&eth, &eth_snap))
            .await
            .unwrap();

        assert_eq!(btc_snap, reader.read(&btc).unwrap());
        assert_eq!(eth_snap, reader.read(&eth).unwrap());
    }

    #[tokio::test]
    async fn ignores_welcome_message() {
        let (_, adapter) = create_test_adapter();
        let msg = WsMessage::Text(r#"{"type":"welcome"}"#.into());
        adapter.handle_message(&msg).await.unwrap();
    }

    #[tokio::test]
    async fn ignores_binary_message() {
        let (_, adapter) = create_test_adapter();
        adapter
            .handle_message(&WsMessage::Binary("bytes".into()))
            .await
            .unwrap();
    }

    // ── Rejection / error cases ────────────────────────────────────────────────

    #[tokio::test]
    async fn rejects_invalid_json() {
        let (_, adapter) = create_test_adapter();
        let msg = WsMessage::Text("not json".into());
        assert!(adapter.handle_message(&msg).await.is_err());
    }

    #[tokio::test]
    async fn rejects_unknown_symbol() {
        let (_, adapter) = create_test_adapter();
        let msg = WsMessage::Text(
            r#"{"type":"message","topic":"/spotMarket/level1:UNKNOWN-PAIR","data":{"bids":["1.0","1.0"],"asks":["1.0","1.0"]}}"#.into()
        );
        assert!(adapter.handle_message(&msg).await.is_err());
    }

    #[tokio::test]
    async fn rejects_non_numeric_price() {
        let (_, adapter) = create_test_adapter();
        assert!(
            adapter
                .handle_message(&invalid_data_message(
                    r#"{"bids":["NaN","1.0"],"asks":["1.0","1.0"]}"#
                ))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn rejects_missing_bids() {
        let (_, adapter) = create_test_adapter();
        assert!(
            adapter
                .handle_message(&invalid_data_message(r#"{"asks":["1.0","1.0"]}"#))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn rejects_missing_asks() {
        let (_, adapter) = create_test_adapter();
        assert!(
            adapter
                .handle_message(&invalid_data_message(r#"{"bids":["1.0","1.0"]}"#))
                .await
                .is_err()
        );
    }

    // ── Connection lifecycle ───────────────────────────────────────────────────

    #[tokio::test]
    async fn connection_close_clears_all_tobs() {
        let (reader, adapter) = create_test_adapter();
        let btc = test_create_pair(BTC, USDT);
        let eth = test_create_pair(ETH, USDT);

        adapter
            .handle_message(&tob_message(&btc, &test_create_tob_snapshot(1)))
            .await
            .unwrap();
        adapter
            .handle_message(&tob_message(&eth, &test_create_tob_snapshot(2)))
            .await
            .unwrap();

        adapter.handle_connection_close().await;

        assert_eq!(TopOfBook::default(), reader.read(&btc).unwrap());
        assert_eq!(TopOfBook::default(), reader.read(&eth).unwrap());
    }
}
