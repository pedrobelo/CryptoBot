mod api_get_account_info;
mod api_get_exchange_information;
mod api_get_fills;
mod api_get_symbol_commission;
mod api_is_order_complete;
mod api_place_order;
mod common;
#[cfg(test)]
mod test_utils;

use crate::exchanges::network::rest::rest_http::HttpTransport;
use crate::exchanges::utils::pairs_converter::PairsConverter;

pub struct RestClient<T: HttpTransport> {
    pub(super) api_key: String,
    pub(super) secret_key: String,
    pub(super) pairs_converter: PairsConverter,
    pub(super) transport: T,
}

impl<T: HttpTransport> RestClient<T> {
    pub fn new(
        api_key: String,
        secret_key: String,
        pairs_converter: PairsConverter,
        transport: T,
    ) -> Self {
        Self {
            api_key,
            secret_key,
            pairs_converter,
            transport,
        }
    }
}
