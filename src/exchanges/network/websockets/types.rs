use std::fmt::Display;
use tungstenite::{Error, Message};

#[derive(Debug)]
pub enum WebsocketError {
    ClosedByRemote,
    ConnectionError(Error),
    Timeout,
    UnexpectedMessage(Message),

    #[allow(dead_code)]
    MissingMessageConfiguration,
}

impl From<Error> for WebsocketError {
    fn from(err: Error) -> WebsocketError {
        WebsocketError::ConnectionError(err)
    }
}

impl Display for WebsocketError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WebsocketError::ClosedByRemote => {
                write!(f, "Websocket is closed by the remote server")
            }
            WebsocketError::ConnectionError(err) => {
                write!(f, "Websocket connection error: {}", err)
            }
            WebsocketError::Timeout => {
                write!(f, "Websocket timed out")
            }
            WebsocketError::UnexpectedMessage(err) => {
                write!(f, "Unexpected message: {}", err)
            }
            WebsocketError::MissingMessageConfiguration => {
                write!(f, "Missing message configuration")
            }
        }
    }
}
