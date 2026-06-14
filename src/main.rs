use crypto_bot::exchanges::exchange::Exchange;
use crypto_bot::exchanges::kucoin::Kucoin;
use crypto_bot::exchanges::mexc::Mexc;
use crypto_bot::exchanges::network::rest::rest_http::ReqwestTransport;
use crypto_bot::exchanges::{kucoin, mexc};
use crypto_bot::types::trading_pair::TradingPair;
use dotenvy::dotenv;
use std::time::Duration;
use tokio::time::sleep;

const CYBER: &str = "CYBER";
const BTC: &str = "BTC";
const USDT: &str = "USDT";
const TARGET_USDT: f64 = 1.5;

#[tokio::main]
async fn main() {
    let guard = setup_tracing();
    tracing::info!("Some message");

    dotenv().ok();
    let trading_pair = TradingPair::new(BTC, USDT);
    let cyber_trading_pair = TradingPair::new(CYBER, USDT);
    let trading_pairs = [trading_pair.clone(), cyber_trading_pair.clone()]
        .into_iter()
        .collect();

    let kucoin =
        Kucoin::<kucoin::rest_client::RestClient<ReqwestTransport>>::new(&trading_pairs).await;
    let mexc = Mexc::<mexc::rest_client::RestClient<ReqwestTransport>>::new(&trading_pairs).await;

    sleep(Duration::from_secs(2)).await;

    println!("========= Pair Definitions ============================================");
    println!("--------- Kucoin           --------------------------------------------");
    println!("{:#?}", kucoin.get_pair_definition(&trading_pair));
    println!("--------- Mexc             --------------------------------------------");
    println!("{:#?}", mexc.get_pair_definition(&trading_pair));

    println!("========= Funds            ============================================");
    println!("--------- Kucoin           --------------------------------------------");
    println!("{:#?}", kucoin.get_funds().await.unwrap());
    println!("--------- Mexc             --------------------------------------------");
    println!("{:#?}", mexc.get_funds().await.unwrap());

    println!("========= Quotes           ============================================");
    println!("--------- Kucoin           --------------------------------------------");
    println!("{:#?}", kucoin.get_quote(&trading_pair));
    println!("--------- Mexc             --------------------------------------------");
    println!("{:#?}", mexc.get_quote(&trading_pair));
}

fn setup_tracing() -> tracing_appender::non_blocking::WorkerGuard {
    let file_appender = tracing_appender::rolling::hourly("logs", "trading.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_writer(non_blocking)
        .init();

    guard
}
