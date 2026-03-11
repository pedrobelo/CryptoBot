use crate::exchanges::network::types::WsMessage;

use crate::exchanges::exchange_error2::ExchangeError2;
#[cfg(test)]
use mockall::automock;

#[cfg_attr(test, automock)]
pub trait WsAdapter2: 'static + Send + Sync {
    async fn handle_connection_close(&self);

    async fn generate_url(&self) -> Result<String, ExchangeError2>;
    async fn generate_subscription_message(&self) -> Result<String, ExchangeError2>;
    async fn handle_message(&self, msg: &WsMessage) -> Result<(), ExchangeError2>;
}
