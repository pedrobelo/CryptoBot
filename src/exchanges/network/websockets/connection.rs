use std::pin::Pin;
use tokio::net::TcpStream;
use tokio::time::{Interval, Sleep};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

pub struct Connection {
    pub(crate) stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
    pub(crate) ping_interval: Interval,
    pub(crate) timeout: Pin<Box<Sleep>>,
}
