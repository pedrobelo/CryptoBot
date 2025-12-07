use std::collections::HashMap;
use std::error::Error;
use tokio_tungstenite::tungstenite::Message;
use tungstenite::Utf8Bytes;

pub struct HttpRequest {
    pub url: String,
    pub method: String, // e.g., "GET", "POST"
}

#[derive(Debug, Clone, Default, Eq, Hash, PartialEq)]
pub struct TradingPair {
    pub base: String,
    pub quote: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OrderLevel {
    pub price: f64,
    pub quantity: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TopOfBook {
    pub best_bid: OrderLevel,
    pub best_ask: OrderLevel,
}
pub struct Trade {}

pub trait RestAdapter {
    fn build_fetch_pairs_request() -> Result<HttpRequest, Box<dyn Error>>;
    fn parse_fetch_pairs_response(body: &str) -> Result<Vec<TradingPair>, Box<dyn Error>>;
}

pub trait WebSocketAdapter: Send {
    fn get_ws_url(&self) -> String;
    fn get_subscription_message(&self) -> Option<Message>;
    fn parse_message(&self, msg: &Utf8Bytes) -> Result<(TradingPair, TopOfBook), Box<dyn Error>>;
}
