use crate::define_exchange;
use crate::exchanges::adapters::{OrderLevel, TopOfBook, TradingPair, WebSocketAdapter};
use crate::exchanges::mexc_proto::push_data::push_data_v3_api_wrapper::Body::PublicAggreBookTicker;
use crate::exchanges::mexc_proto::push_data::PushDataV3ApiWrapper;
use bytes::Bytes;
use prost::Message as ProstMessage;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::error::Error;

define_exchange!(Mexc);

impl WebSocketAdapter for Mexc {
    fn get_ws_url(&self) -> String {
        "wss://wbs-api.mexc.com/ws".to_string()
    }

    fn get_subscription_message(&self) -> Option<String> {
        let channels: Vec<String> = self
            .trading_pairs
            .iter()
            .map(|pair| {
                format!(
                    "spot@public.aggre.bookTicker.v3.api.pb@10ms@{}{}",
                    pair.base.to_uppercase(),
                    pair.quote.to_uppercase()
                )
            })
            .collect();

        let subscription = SubscriptionMessage {
            method: "SUBSCRIPTION".to_string(),
            params: channels,
        };

        // Serialize to JSON
        match serde_json::to_string(&subscription) {
            Ok(json_str) => Some(json_str),
            Err(_) => None,
        }
    }

    fn parse_message(
        &self,
        msg: &Bytes,
    ) -> Result<Option<(TradingPair, TopOfBook)>, Box<dyn Error>> {
        // Check if this is a JSON control message (subscription response, ping, etc.)
        if serde_json::from_slice::<Value>(msg.as_ref()).is_ok() {
            return Ok(None);
        }

        let wrapper = PushDataV3ApiWrapper::decode(msg.as_ref())?;

        // Extract the book ticker from the one of body field
        let book_ticker = match wrapper.body {
            Some(PublicAggreBookTicker(aggre)) => aggre,
            _ => return Err("Expected PublicBookTicker in wrapper body".into()),
        };

        // Get symbol from wrapper
        let symbol = wrapper.symbol.as_deref().unwrap_or("");

        // Look up trading pair from the hashmap
        let trading_pair = self
            .string_to_trading_pair
            .get(symbol)
            .ok_or_else(|| format!("Unknown trading pair: {}", symbol))?
            .clone();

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

        Ok(Some((trading_pair, top_of_book)))
    }
}

#[derive(Serialize, Deserialize)]
struct SubscriptionMessage {
    method: String,
    params: Vec<String>,
}
