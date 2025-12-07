use crate::exchanges::connectivity::error::WsError;
use crate::exchanges::connectivity::error::WsError::{
    ClosedByRemote, TerminatedStream, UnexpectedMessage,
};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use std::future::Future;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::{interval, Interval};
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
use tracing::warn;
use tungstenite::Message;

pub trait WebSocketWrapper: 'static + Send + Sync + Sized {
    fn connect(
        url: String,
        subscription_message: Option<String>,
    ) -> impl Future<Output = Result<Self, WsError>> + Send;
    fn next_event(&mut self) -> impl Future<Output = Result<Bytes, WsError>> + Send;
}

pub struct WebSocketHandler {
    ws_stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
    ping_interval: Interval,
}
impl WebSocketHandler {
    async fn process_message(&mut self, msg: Message) -> Result<Option<Bytes>, WsError> {
        match msg {
            Message::Text(txt) => Ok(Some(Bytes::from(txt))),
            Message::Binary(txt) => Ok(Some(txt)),
            Message::Ping(ping) => {
                self.ws_stream.send(Message::Pong(ping)).await?;
                Ok(None)
            }
            Message::Close(_) => Err(ClosedByRemote),
            other => {
                warn!("Unexpected WebSocket message: {:?}", other);
                Err(UnexpectedMessage(other))
            }
        }
    }
}

impl WebSocketWrapper for WebSocketHandler {
    async fn connect(url: String, subscription_message: Option<String>) -> Result<Self, WsError> {
        let (mut ws_stream, _) = connect_async(url).await?;

        if let Some(subscription_message) = subscription_message {
            ws_stream.send(Message::text(subscription_message)).await?;
        }

        let ping_interval = interval(Duration::from_secs(15));
        Ok(Self {
            ws_stream,
            ping_interval,
        })
    }

    async fn next_event(&mut self) -> Result<Bytes, WsError> {
        loop {
            tokio::select! {
                _ = self.ping_interval.tick() => self.ws_stream.send(Message::Ping(Bytes::new())).await?,
                maybe_msg = self.ws_stream.next() => {
                    let msg = maybe_msg.ok_or(TerminatedStream)??;
                    let result = self.process_message(msg).await?;
                    if let Some(processed_msg) = result {
                        return Ok(processed_msg);
                    }
                }
            }
        }
    }
}
