use crate::exchanges::network::types::WsMessage;

use anyhow::Result;
#[cfg(test)]
use mockall::automock;

#[cfg_attr(test, automock)]
pub trait WsAdapter2: 'static {
    async fn generate_url(&self) -> Result<String>;
    async fn generate_subscription_message(&self) -> Result<Option<String>>;
    async fn handle_message(&self, msg: &WsMessage) -> Result<()>;
    async fn handle_connection_close(&self);
}
