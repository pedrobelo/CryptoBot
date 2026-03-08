use tungstenite::{Bytes, Utf8Bytes};

#[derive(Clone, Debug, PartialEq)]
pub enum WsMessage {
    Text(Utf8Bytes),
    Binary(Bytes),
}
