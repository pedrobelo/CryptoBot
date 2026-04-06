pub mod binance;
pub mod bitget;
mod exchange;
pub mod exchange_adapter;
mod exchange_error;
mod exchange_error2;
pub mod kucoin;
pub mod mexc;
pub mod network;
mod test_utils;
mod transaction_lock;
pub mod types;
pub mod utils;

#[derive(Debug, Clone, Copy, Eq, Hash, PartialEq)]
pub enum ExchangeName {
    Kucoin,
    Mexc,
}
