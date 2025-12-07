use crate::exchanges::adapters::{OrderLevel, TopOfBook, TradingPair, WebSocketAdapter};
use bytes::Bytes;
use serde::Deserialize;
use std::collections::HashMap;
use std::error::Error;

#[derive(Clone)]
pub struct Binance {
    trading_pairs: Vec<TradingPair>,
    string_to_trading_pair: HashMap<String, TradingPair>,
}

impl Binance {
    pub fn new(trading_pairs: Vec<TradingPair>) -> Self {
        let string_to_trading_pair: HashMap<String, TradingPair> = trading_pairs
            .iter()
            .map(|pair| {
                (
                    format!("{}{}", pair.base.to_uppercase(), pair.quote.to_uppercase()),
                    pair.clone(),
                )
            })
            .collect();

        Binance {
            trading_pairs,
            string_to_trading_pair,
        }
    }
}

impl WebSocketAdapter for Binance {
    fn get_ws_url(&self) -> String {
        assert!(self.trading_pairs.len() <= 1024);
        let pairs_string = self
            .trading_pairs
            .iter()
            .map(|pair| {
                format!(
                    "{}{}@bookTicker",
                    pair.base.to_lowercase(),
                    pair.quote.to_lowercase()
                )
            })
            .collect::<Vec<_>>()
            .join("/");

        format!(
            "{}{}",
            "wss://stream.binance.com:9443/stream?streams=", pairs_string
        )
    }

    fn get_subscription_message(&self) -> Option<String> {
        None
    }

    fn parse_message(
        &self,
        msg: &Bytes,
    ) -> Result<Option<(TradingPair, TopOfBook)>, Box<dyn Error>> {
        let m: BookTickerMsg = serde_json::from_slice(msg.as_ref())?;

        let trading_pair = self
            .string_to_trading_pair
            .get(&m.inner.symbol)
            .ok_or_else(|| format!("Got unexpected symbol: {}", m.inner.symbol))?;

        let tob = TopOfBook {
            best_bid: OrderLevel {
                price: m.inner.bid_price.parse()?,
                quantity: m.inner.bid_qty.parse()?,
            },
            best_ask: OrderLevel {
                price: m.inner.ask_price.parse()?,
                quantity: m.inner.ask_qty.parse()?,
            },
        };

        Ok(Some((trading_pair.clone(), tob)))
    }
}

#[derive(Debug, Deserialize)]
struct BookTickerMsg {
    stream: String,

    #[serde(rename = "data")]
    inner: BookTickerData,
}

#[derive(Debug, Deserialize)]
struct BookTickerData {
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
