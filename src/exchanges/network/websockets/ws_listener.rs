use crate::exchanges::network::websockets::exchange_adapter::WsAdapter2;
use crate::exchanges::network::websockets::transport_layer::TransportLayer;
use tracing::{error, warn};

#[allow(dead_code)]
pub async fn listen_to_ws<A: WsAdapter2>(adapter: A) {
    loop {
        let mut transport_layer = TransportLayer::new(
            || adapter.generate_url(),
            || adapter.generate_subscription_message(),
        );

        loop {
            match transport_layer.next_message().await {
                Ok(message) => {
                    let handling_result = adapter.handle_message(&message).await;
                    if let Err(error) = handling_result {
                        error!("Failed to handle message from websocket: {}", error);
                        break;
                    }
                }
                Err(error) => {
                    warn!("Connection was closed: {}", error);
                    break;
                }
            }
        }

        adapter.handle_connection_close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::network::types::WsMessage;
    use crate::exchanges::network::websockets::exchange_adapter::MockWsAdapter2;
    use crate::exchanges::network::websockets::test_utils::test_utils::WebSocketServer;
    use crate::exchanges::network::websockets::types::WebsocketError;
    use mockall::predicate::eq;
    use std::time::Duration;
    use tokio::time::sleep;
    use tungstenite::Message;

    const DUMMY_MESSAGE: &str = "dummy message";
    const DUMMY_SUBSCRIPTION: &str = "dummy subscription";

    async fn run_listener(adapter: MockWsAdapter2) {
        tokio::select! {
            _ = sleep(Duration::from_millis(10)) => {},
            _ = listen_to_ws(adapter) => {},
        }
    }

    fn setup_adapter(urls: Vec<String>) -> MockWsAdapter2 {
        let mut adapter = MockWsAdapter2::new();
        let n = urls.len();

        let mut url_iter = urls.into_iter();
        adapter
            .expect_generate_url()
            .times(n)
            .returning(move || Ok(url_iter.next().unwrap()));

        adapter
            .expect_generate_subscription_message()
            .times(n)
            .returning(|| Ok(DUMMY_SUBSCRIPTION.to_string()));

        adapter
    }

    #[tokio::test]
    async fn test_simple_message_is_handled() {
        let (url, mut server) = WebSocketServer::new().await;
        let mut adapter = setup_adapter(vec![url]);

        adapter
            .expect_handle_message()
            .once()
            .with(eq(WsMessage::Text(DUMMY_MESSAGE.into())))
            .returning(|_| Ok(()));

        server.send(Message::text(DUMMY_MESSAGE)).await;
        run_listener(adapter).await;
        server
            .assert_received(Message::text(DUMMY_SUBSCRIPTION))
            .await;
    }

    #[tokio::test]
    async fn test_connection_error_triggers_reconnect() {
        let (url1, mut server1) = WebSocketServer::new().await;
        let (url2, mut server2) = WebSocketServer::new().await;
        let mut adapter = setup_adapter(vec![url1, url2]);

        adapter
            .expect_handle_message()
            .once()
            .returning(|_| Err(WebsocketError::ClosedByRemote));
        adapter
            .expect_handle_message()
            .once()
            .with(eq(WsMessage::Text(DUMMY_MESSAGE.into())))
            .returning(|_| Ok(()));
        adapter
            .expect_handle_connection_close()
            .once()
            .returning(|| ());

        server1.send(Message::text(DUMMY_MESSAGE)).await;
        server2.send(Message::text(DUMMY_MESSAGE)).await;
        run_listener(adapter).await;
    }

    #[tokio::test]
    async fn test_server_close_triggers_reconnect() {
        let (url1, mut server1) = WebSocketServer::new().await;
        let (url2, mut server2) = WebSocketServer::new().await;
        let mut adapter = setup_adapter(vec![url1, url2]);

        adapter
            .expect_handle_message()
            .times(2)
            .with(eq(WsMessage::Text(DUMMY_MESSAGE.into())))
            .returning(|_| Ok(()));
        adapter
            .expect_handle_connection_close()
            .once()
            .returning(|| ());

        server1.send(Message::text(DUMMY_MESSAGE)).await;
        server1.tx.send(Message::Close(None)).unwrap();
        server2.send(Message::text(DUMMY_MESSAGE)).await;
        run_listener(adapter).await;

        server1
            .assert_received(Message::text(DUMMY_SUBSCRIPTION))
            .await;
        server2
            .assert_received(Message::text(DUMMY_SUBSCRIPTION))
            .await;
    }
}
