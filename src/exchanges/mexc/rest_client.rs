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

pub struct RestClient<T: HttpTransport> {
    pub(super) api_key: String,
    pub(super) secret_key: String,
    pub(super) transport: T,
}

impl<T: HttpTransport> RestClient<T> {
    pub fn new(api_key: String, secret_key: String, transport: T) -> Self {
        Self {
            api_key,
            secret_key,
            transport,
        }
    }
}
