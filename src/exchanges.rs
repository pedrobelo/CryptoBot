use strum::Display;

pub mod exchange;
pub mod exchange_adapter;
pub mod exchange_dispatcher;
pub mod kucoin;
pub mod mexc;
pub mod network;
mod test_utils;
pub mod types;
pub mod utils;

#[derive(Debug, Display, Clone, Copy, Eq, Hash, PartialEq)]
pub enum ExchangeName {
    Kucoin,
    Mexc,
}
