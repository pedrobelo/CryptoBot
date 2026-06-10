use crate::exchanges::mexc::rest_client::RestClient;
use crate::exchanges::network::rest::rest_http::MockHttpTransport;

pub const API_KEY: &str = "test_api_key";

pub fn make_client(transport: MockHttpTransport) -> RestClient<MockHttpTransport> {
    RestClient::new("test_api_key".into(), "test_secret_key".into(), transport)
}
