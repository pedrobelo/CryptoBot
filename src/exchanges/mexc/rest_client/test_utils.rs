use crate::exchanges::mexc::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::MockHttpTransport;
use crate::exchanges::utils::pairs_converter::PairsConverter;
use crate::types::trading_pair::TradingPair;

pub const API_KEY: &str = "test_api_key";

pub fn make_client(transport: MockHttpTransport) -> RestClient<MockHttpTransport> {
    let pairs_converter = PairsConverter::new(
        &[
            TradingPair::new("MX", "USDT"),
            TradingPair::new("BNB", "BTC"),
        ],
        "",
    );
    RestClient::new(
        "test_api_key".into(),
        "test_secret_key".into(),
        pairs_converter,
        transport,
    )
}
