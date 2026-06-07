use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::exchanges::utils::pairs_converter::PairsConverter;

mod api_get_accounts;
mod api_get_fees;
mod api_get_order_by_id;
mod api_get_public_token;
mod api_get_symbols;
mod api_place_order;
mod common;
#[cfg(test)]
mod test_utils;

#[derive(Clone)]
pub struct RestClient<T: HttpTransport> {
    pub(super) api_key: String,
    pub(super) secret_key: String,
    pub(super) passphrase: String,
    pub(super) pairs_converter: PairsConverter,
    pub(super) transport: T,
}

impl<T: HttpTransport> RestClient<T> {
    pub fn new(
        api_key: String,
        secret_key: String,
        passphrase: String,
        pairs_converter: PairsConverter,
        transport: T,
    ) -> Self {
        Self {
            api_key,
            secret_key,
            passphrase,
            pairs_converter,
            transport,
        }
    }
}
