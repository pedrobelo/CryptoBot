use crypto_bot::exchanges::adapters::TradingPair;
use crypto_bot::exchanges::binance::Binance;
use crypto_bot::exchanges::web_socket_client::WebSocketClient;
use std::time::Duration;
use tokio::time::sleep;

#[tokio::main]
async fn main() {
    let adapter = Binance::new(vec![TradingPair {
        base: "BTC".to_string(),
        quote: "USDT".to_string(),
    }]);
    let mut client = WebSocketClient::new(adapter);

    let top = client.listen();

    sleep(Duration::from_secs(5)).await;

    println!("Listening...");

    println!("{:?}", top);
}
