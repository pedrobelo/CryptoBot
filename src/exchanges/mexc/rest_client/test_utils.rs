use crate::exchanges::mexc::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::MockHttpTransport;
use crate::exchanges::utils::pairs_converter::PairsConverter;
use crate::types::trading_pair::TradingPair;

pub const API_KEY: &str = "test_api_key";

pub fn make_client(transport: MockHttpTransport) -> RestClient<MockHttpTransport> {
    make_client_with_custom_trading_pairs(
        transport,
        &[
            TradingPair::new("MX", "USDT"),
            TradingPair::new("BNB", "BTC"),
            TradingPair::new("BTC", "USDT"),
            TradingPair::new("ETH", "USDT"),
        ],
    )
}

pub fn make_client_with_custom_trading_pairs(
    transport: MockHttpTransport,
    pairs: &[TradingPair],
) -> RestClient<MockHttpTransport> {
    RestClient::new(
        "test_api_key".into(),
        "test_secret_key".into(),
        PairsConverter::new(pairs, ""),
        transport,
    )
}
