use crypto_bot::exchanges::adapters::TradingPair;
use crypto_bot::exchanges::binance::Binance;
use crypto_bot::exchanges::connectivity::web_socket_handler::WebSocketHandler;
use crypto_bot::exchanges::connectivity::ws_client::WsClient;
use crypto_bot::exchanges::mexc::Mexc;
use std::time::Duration;
use tokio::time::sleep;

macro_rules! create_client {
    ($exchange:ident) => {{
        let adapter = $exchange::new(vec![TradingPair {
            base: "CYBER".to_string(),
            quote: "USDT".to_string(),
        }]);
        WsClient::<$exchange, WebSocketHandler>::listen(adapter)
    }};
}

#[tokio::main]
async fn main() {
    let tob_binance = create_client!(Binance);
    let tob_mexc = create_client!(Mexc);

    sleep(Duration::from_secs(5)).await;

    println!("Binance ===> {:?}", tob_binance);
    println!("Mexc ======> {:?}", tob_mexc);
}
