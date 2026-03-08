use crate::exchanges::network::types::WsMessage;
use crate::exchanges::network::websockets::types::WebsocketError;

#[cfg(test)]
use mockall::automock;

#[cfg_attr(test, automock)]
pub trait WsAdapter2: 'static + Send + Sync {
    async fn handle_connection_close(&self);

    async fn generate_url(&self) -> Result<String, WebsocketError>;
    async fn generate_subscription_message(&self) -> Result<String, WebsocketError>;
    async fn handle_message(&self, msg: &WsMessage) -> Result<(), WebsocketError>;
}
