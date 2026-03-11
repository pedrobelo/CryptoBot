use crate::exchanges::exchange_error2::ExchangeError2;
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

    DependencyError(ExchangeError2),
}

impl From<Error> for WebsocketError {
    fn from(err: Error) -> WebsocketError {
        WebsocketError::ConnectionError(err)
    }
}

impl From<ExchangeError2> for WebsocketError {
    fn from(err: ExchangeError2) -> WebsocketError {
        WebsocketError::DependencyError(err)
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
            WebsocketError::DependencyError(err) => {
                write!(f, "Dependency error: {}", err)
            }
        }
    }
}
