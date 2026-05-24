use crate::exchanges::network::types::WsMessage;
use crate::exchanges::network::websockets::connection::Connection;
use crate::exchanges::network::websockets::transport_layer::WebsocketError::{
    ClosedByRemote, TimeoutError, UnexpectedMessageError,
};
use anyhow::Result;
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use std::future::Future;
use std::time::Duration;
use thiserror::Error;
use tokio::net::TcpStream;
use tokio::time::{interval_at, sleep, Instant};
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
use tracing::warn;
use tungstenite::Message;

#[derive(Debug, Error)]
pub enum WebsocketError {
    #[error("websocket connection error: {0}")]
    ConnectionError(#[source] tungstenite::Error),

    #[error("timeout")]
    TimeoutError,

    #[error("closed by remote")]
    ClosedByRemote,

    #[error("websocket connection error: {0}")]
    UnexpectedMessageError(String),

    #[error("internal error: {0}")]
    InternalError(#[source] anyhow::Error),
}

impl From<tungstenite::Error> for WebsocketError {
    fn from(err: tungstenite::Error) -> WebsocketError {
        WebsocketError::ConnectionError(err)
    }
}

impl From<anyhow::Error> for WebsocketError {
    fn from(e: anyhow::Error) -> Self {
        WebsocketError::InternalError(e)
    }
}

const PING_INTERVAL: Duration = Duration::from_secs(2);
const TIMEOUT_INTERVAL: Duration = Duration::from_secs(5);

pub struct TransportLayer<FUrl, FUrlFut, FInit, FInitFut>
where
    FUrl: Fn() -> FUrlFut,
    FUrlFut: Future<Output = Result<String>>,
    FInit: Fn() -> FInitFut,
    FInitFut: Future<Output = Result<Option<String>>>,
{
    generate_url: FUrl,
    subscription_message: FInit,

    connection: Option<Connection>,
}

impl<FUrl, FUrlFut, FInit, FInitFut> TransportLayer<FUrl, FUrlFut, FInit, FInitFut>
where
    FUrl: Fn() -> FUrlFut,
    FUrlFut: Future<Output = Result<String>>,
    FInit: Fn() -> FInitFut,
    FInitFut: Future<Output = Result<Option<String>>>,
{
    pub fn new(generate_url: FUrl, subscription_message: FInit) -> Self {
        Self {
            generate_url,
            subscription_message,
            connection: None,
        }
    }

    pub async fn next_message(&mut self) -> Result<WsMessage, WebsocketError> {
        if self.connection.is_none() {
            self.connection = Some(Connection {
                stream: self.connect().await?,
                ping_interval: interval_at(Instant::now() + PING_INTERVAL, PING_INTERVAL),
                timeout: Box::pin(sleep(TIMEOUT_INTERVAL)),
            });
        };
        let result = self.next_event().await;
        if result.is_err() {
            self.connection = None; // ensure reconnect on next call
        }
        result
    }

    async fn connect(
        &mut self,
    ) -> Result<WebSocketStream<MaybeTlsStream<TcpStream>>, WebsocketError> {
        let url = (self.generate_url)().await?;
        let (mut ws_stream, _) = connect_async(url).await?;

        if let Some(subscription_message) = (self.subscription_message)().await? {
            ws_stream.send(Message::text(subscription_message)).await?;
        }

        Ok(ws_stream)
    }

    async fn next_event(&mut self) -> Result<WsMessage, WebsocketError> {
        let connection = self.connection.as_mut().unwrap();
        loop {
            tokio::select! {
                // Send a periodic ping
                _ = connection.ping_interval.tick() => connection.stream.send(Message::Ping(Bytes::new())).await?,
                // Timeout if no message is received
                _ = &mut connection.timeout => return Err(TimeoutError),
                // Read messages
                maybe_msg = connection.stream.next() => {
                    let msg = maybe_msg.ok_or(ClosedByRemote)??;
                    connection.timeout.as_mut().reset(Instant::now() + TIMEOUT_INTERVAL);

                    match msg {
                        Message::Text(text) => {
                            return Ok(WsMessage::Text(text));
                        },
                        Message::Binary(data) => {
                            return Ok(WsMessage::Binary(data));
                        },
                        Message::Ping(ping) => {
                            connection.stream.send(Message::Pong(ping)).await?;
                        }
                        Message::Pong(_pong) => {}
                        Message::Close(_) => {
                            self.connection = None;
                            return Err(ClosedByRemote);
                        }
                        other => {
                            warn!("Unexpected WebSocket message: {:?}", other);
                            return Err(UnexpectedMessageError(other.to_string()));
                        }
                     }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::network::websockets::test_utils::test_utils::WebSocketServer;
    use std::sync::{Arc, Mutex};
    use tokio::net::TcpListener;
    use tokio::time::timeout;
    use tokio_tungstenite::accept_async;
    use tungstenite::Message;

    const DUMMY_MESSAGE: &str = "dummy message";
    const DUMMY_SUBSCRIPTION: &str = "dummy subscription";

    #[tokio::test]
    async fn test_connection_without_subscription_receives_text_message() {
        test_receive_message(false, false).await;
    }

    #[tokio::test]
    async fn test_connection_with_subscription_receives_text_message() {
        test_receive_message(true, false).await;
    }

    #[tokio::test]
    async fn test_connection_without_subscription_receives_binary_message() {
        test_receive_message(false, true).await;
    }

    #[tokio::test]
    async fn test_connection_with_subscription_receives_binary_message() {
        test_receive_message(true, true).await;
    }

    async fn test_receive_message(with_subscription: bool, binary_message: bool) {
        let (url, mut server) = WebSocketServer::new().await;

        let mut ws_connection = TransportLayer::new(
            || async { Ok(url.clone()) },
            || async {
                if with_subscription {
                    Ok(Some(DUMMY_SUBSCRIPTION.to_string()))
                } else {
                    Ok(None)
                }
            },
        );

        if !binary_message {
            let text = Message::Text(DUMMY_MESSAGE.into());
            server.send(text).await;
            assert_eq!(
                WsMessage::Text(DUMMY_MESSAGE.into()),
                ws_connection.next_message().await.unwrap()
            );
        } else {
            let text = Message::Binary(DUMMY_MESSAGE.into());
            server.send(text).await;
            assert_eq!(
                WsMessage::Binary(DUMMY_MESSAGE.into()),
                ws_connection.next_message().await.unwrap()
            );
        };

        if with_subscription {
            server
                .assert_received(Message::text(DUMMY_SUBSCRIPTION))
                .await;
        }
    }

    #[tokio::test]
    async fn test_handle_ping_responds_with_pong() {
        let (url, mut server) = WebSocketServer::new().await;
        let mut ws_connection =
            TransportLayer::new(|| async { Ok(url.clone()) }, || async { Ok(None) });

        server.send(Message::Ping(DUMMY_MESSAGE.into())).await;

        let _ = timeout(Duration::from_millis(10), ws_connection.next_message()).await;

        server
            .assert_received(Message::Pong(DUMMY_MESSAGE.into()))
            .await;
    }

    #[tokio::test]
    async fn test_sends_periodic_pings() {
        let (url, mut server) = WebSocketServer::new().await;
        let mut ws_connection =
            TransportLayer::new(|| async { Ok(url.clone()) }, || async { Ok(None) });

        let _ = timeout(Duration::from_secs(3), ws_connection.next_message()).await;

        server.assert_received(Message::Ping("".into())).await;
    }

    #[tokio::test]
    async fn test_close_message_returns_error() {
        let (url, mut server) = WebSocketServer::new().await;
        let mut ws_connection =
            TransportLayer::new(|| async { Ok(url.clone()) }, || async { Ok(None) });

        server.send(Message::Close(None)).await;

        assert!(matches!(
            ws_connection.next_message().await.unwrap_err(),
            ClosedByRemote
        ));
    }

    #[tokio::test]
    async fn test_timeout_when_no_messages() {
        let listener = TcpListener::bind("127.0.0.123:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("ws://{}", addr);

        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let _ws = accept_async(stream).await.unwrap();
            // hold connection open, never read or reply
            std::future::pending::<()>().await;
        });

        let mut ws_connection =
            TransportLayer::new(|| async { Ok(url.clone()) }, || async { Ok(None) });

        assert!(matches!(
            ws_connection.next_message().await.unwrap_err(),
            Timeout
        ));
    }

    #[tokio::test]
    async fn test_invalid_url_fails_connection() {
        let invalid_url = "not-a-valid-url".to_string();

        let mut ws_connection =
            TransportLayer::new(|| async { Ok(invalid_url.clone()) }, || async { Ok(None) });

        assert!(ws_connection.next_message().await.is_err());
    }

    #[tokio::test]
    async fn test_pong_is_handled() {
        let (url, mut server) = WebSocketServer::new().await;
        let mut ws_connection =
            TransportLayer::new(|| async { Ok(url.clone()) }, || async { Ok(None) });

        // Send a Pong followed by a Text message — Pong should be silently
        // ignored and next_message should return the subsequent Text message
        server.send(Message::Pong(DUMMY_MESSAGE.into())).await;
        server.send(Message::Text(DUMMY_MESSAGE.into())).await;

        assert_eq!(
            WsMessage::Text(DUMMY_MESSAGE.into()),
            ws_connection.next_message().await.unwrap()
        );
    }

    #[tokio::test]
    async fn test_reconnects_after_close() {
        // First server — will close the connection
        let (url1, mut server1) = WebSocketServer::new().await;
        // Second server — will serve the reconnection
        let (url2, mut server2) = WebSocketServer::new().await;

        let urls = Arc::new(Mutex::new(vec![url2, url1]));

        let mut ws_connection = TransportLayer::new(
            move || {
                let urls = urls.clone();
                async move { Ok(urls.lock().unwrap().pop().unwrap()) }
            },
            || async { Ok(None) },
        );

        // First connection: server closes it
        server1.send(Message::Close(None)).await;
        assert!(matches!(
            ws_connection.next_message().await.unwrap_err(),
            ClosedByRemote
        ));

        // Second connection: should reconnect and receive a message
        server2.send(Message::Text(DUMMY_MESSAGE.into())).await;
        assert_eq!(
            WsMessage::Text(DUMMY_MESSAGE.into()),
            ws_connection.next_message().await.unwrap()
        );
    }
}
