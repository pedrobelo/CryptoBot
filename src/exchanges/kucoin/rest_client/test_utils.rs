use crate::exchanges::kucoin::rest_client::common::KucoinAuthHeaders;
use crate::exchanges::kucoin::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::MockHttpTransport;
use crate::exchanges::utils::pairs_converter::PairsConverter;
use crate::exchanges::utils::rest_utils::get_timestamp;
use crate::types::trading_pair::TradingPair;

pub fn get_auth_headers() -> KucoinAuthHeaders {
    KucoinAuthHeaders {
        kc_api_key: "key".to_string(),
        kc_api_sign: "FQY5LFIjD8hovi4PBTsoFKD8s1sltHbuqv3p5II4+pI=".to_string(),
        kc_api_timestamp: get_timestamp(),
        kc_api_passphrase: "sWd5rQWAxDzYJTY6K2sov6seA0l3uNP70anWxITg8IA=".to_string(),
        kc_api_key_version: 3,
    }
}

pub fn make_client(mock: MockHttpTransport) -> RestClient<MockHttpTransport> {
    RestClient::new(
        "key".to_string(),
        "secret".to_string(),
        "passphrase".to_string(),
        PairsConverter::new(&*vec![TradingPair::new("BTC", "USDT")], "-"),
        mock,
    )
}
