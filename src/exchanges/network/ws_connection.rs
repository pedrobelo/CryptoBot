use crate::exchanges::exchange_error::ExchangeError;
use crate::exchanges::exchange_error::ExchangeError::{
    WsClosedByRemote, WsTimeout, WsUnexpectedMessage,
};
use crate::exchanges::network::types::WsMessage;
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::{interval_at, sleep, Instant, Interval, Sleep};
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
use tracing::warn;
use tungstenite::Message;

/** TODO:
 *      - Handle messages and pings / timer independently. Right now, we need to read incoming messages to time out the connection and handle pings
 *      - Rethink Pin<Box<Sleep>>
 *      - Add more logs
 **/

const PING_INTERVAL: Duration = Duration::from_secs(2);
const TIMEOUT_INTERVAL: Duration = Duration::from_secs(5);

pub trait WsConnection: 'static + Send + Sync + Sized {
    fn connect(
        url: String,
        subscription_message: Option<String>,
    ) -> impl Future<Output = Result<Self, ExchangeError>> + Send;

    fn next_event(&mut self) -> impl Future<Output = Result<WsMessage, ExchangeError>> + Send;
}

pub struct WsConnectionImpl {
    ws_stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
    ping_interval: Interval,
    timer: Pin<Box<Sleep>>,
}

impl WsConnectionImpl {
    async fn process_message(&mut self, msg: Message) -> Result<Option<WsMessage>, ExchangeError> {
        match msg {
            Message::Text(text) => Ok(Some(WsMessage::Text(text))),
            Message::Binary(data) => Ok(Some(WsMessage::Binary(data))),
            Message::Ping(ping) => {
                self.ws_stream.send(Message::Pong(ping)).await?;
                Ok(None)
            }
            Message::Close(_) => Err(WsClosedByRemote),
            other => {
                warn!("Unexpected WebSocket message: {:?}", other);
                Err(WsUnexpectedMessage(other))
            }
        }
    }
}

impl WsConnection for WsConnectionImpl {
    async fn connect(
        url: String,
        subscription_message: Option<String>,
    ) -> Result<Self, ExchangeError> {
        let (mut ws_stream, _) = connect_async(url).await?;

        if let Some(subscription_message) = subscription_message {
            ws_stream.send(Message::text(subscription_message)).await?;
        }

        let ping_interval = interval_at(Instant::now() + PING_INTERVAL, PING_INTERVAL);
        Ok(Self {
            ws_stream,
            ping_interval,
            timer: Box::pin(sleep(TIMEOUT_INTERVAL)),
        })
    }

    async fn next_event(&mut self) -> Result<WsMessage, ExchangeError> {
        loop {
            tokio::select! {
                // Send a periodic ping
                _ = self.ping_interval.tick() => self.ws_stream.send(Message::Ping(Bytes::new())).await?,
                // Read messages
                maybe_msg = self.ws_stream.next() => {
                    self.timer.as_mut().reset(Instant::now() + TIMEOUT_INTERVAL);
                    let msg = maybe_msg.ok_or(WsClosedByRemote)??;
                    let result = self.process_message(msg).await?;
                    if let Some(processed_msg) = result {
                        return Ok(processed_msg);
                    }
                }
                // Timeout if no message has been received in a while
                _ = self.timer.as_mut() => {Err(WsTimeout)?}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;
    use tokio::time::timeout;
    use tokio_tungstenite::accept_async;
    use tungstenite::Message;

    const DUMMY_MESSAGE: &str = "dummy message";

    pub struct WebSocketServer {
        pub rx: mpsc::UnboundedReceiver<Message>,
        pub tx: mpsc::UnboundedSender<Message>,
    }

    impl WebSocketServer {
        pub async fn new() -> (String, WebSocketServer) {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let url = format!("ws://{}", addr);

            let (msg_tx, msg_rx) = mpsc::unbounded_channel();
            let (send_tx, mut send_rx) = mpsc::unbounded_channel();

            tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let ws = accept_async(stream).await.unwrap();
                let (mut tx, mut rx) = ws.split();

                tokio::spawn(async move {
                    while let Some(Ok(msg)) = rx.next().await {
                        let _ = msg_tx.send(msg);
                    }
                });

                tokio::spawn(async move {
                    while let Some(msg) = send_rx.recv().await {
                        let _ = tx.send(msg).await;
                    }
                });
            });

            (
                url,
                Self {
                    rx: msg_rx,
                    tx: send_tx,
                },
            )
        }

        pub async fn assert_received(&mut self, msg: Message) {
            sleep(Duration::from_millis(100)).await;
            assert_eq!(1, self.rx.len());
            assert_eq!(msg, self.rx.try_recv().unwrap());
        }

        pub async fn send(&mut self, msg: Message) {
            self.tx.send(msg);
            sleep(Duration::from_millis(100)).await;
        }
    }

    #[tokio::test]
    async fn test_connect_without_subscription() {
        let (url, _) = WebSocketServer::new().await;
        let result = WsConnectionImpl::connect(url, None).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_connect_with_subscription() {
        let (url, mut server) = WebSocketServer::new().await;

        let result = WsConnectionImpl::connect(url, Some(DUMMY_MESSAGE.to_string())).await;

        server.assert_received(Message::text(DUMMY_MESSAGE)).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_receive_text_message() {
        let (url, mut server) = WebSocketServer::new().await;
        let mut ws_connection = WsConnectionImpl::connect(url, None).await.unwrap();

        server.send(Message::Text(DUMMY_MESSAGE.into())).await;

        assert_eq!(
            WsMessage::Text(DUMMY_MESSAGE.into()),
            ws_connection.next_event().await.unwrap()
        );
    }

    #[tokio::test]
    async fn test_receive_binary_message() {
        let (url, mut server) = WebSocketServer::new().await;
        let mut ws_connection = WsConnectionImpl::connect(url, None).await.unwrap();

        server.send(Message::Binary(DUMMY_MESSAGE.into())).await;

        assert_eq!(
            WsMessage::Binary(DUMMY_MESSAGE.into()),
            ws_connection.next_event().await.unwrap()
        );
    }

    #[tokio::test]
    async fn test_handle_ping_responds_with_pong() {
        let (url, mut server) = WebSocketServer::new().await;
        let mut ws_connection = WsConnectionImpl::connect(url, None).await.unwrap();

        server.send(Message::Ping(DUMMY_MESSAGE.into())).await;

        timeout(Duration::from_millis(100), ws_connection.next_event()).await;

        server
            .assert_received(Message::Pong(DUMMY_MESSAGE.into()))
            .await;
    }

    #[tokio::test]
    async fn test_sends_periodic_pings() {
        let (url, mut server) = WebSocketServer::new().await;
        let mut ws_connection = WsConnectionImpl::connect(url, None).await.unwrap();

        timeout(Duration::from_secs(3), ws_connection.next_event()).await;

        server.assert_received(Message::Ping("".into())).await;
    }

    #[tokio::test]
    async fn test_close_message_returns_error() {
        let (url, mut server) = WebSocketServer::new().await;
        let mut ws_connection = WsConnectionImpl::connect(url, None).await.unwrap();

        server.send(Message::Close(None)).await;

        assert!(matches!(
            ws_connection.next_event().await.unwrap_err(),
            WsClosedByRemote
        ));
    }

    #[tokio::test]
    async fn test_timeout_when_no_messages() {
        let (url, server) = WebSocketServer::new().await;
        let mut ws_connection = WsConnectionImpl::connect(url, None).await.unwrap();

        sleep(Duration::from_secs(6)).await;

        assert!(matches!(
            ws_connection.next_event().await.unwrap_err(),
            WsTimeout
        ));
    }

    #[tokio::test]
    async fn test_invalid_url_fails_connection() {
        let invalid_url = "not-a-valid-url".to_string();

        let result = WsConnectionImpl::connect(invalid_url, None).await;

        assert!(result.is_err());
    }
}
