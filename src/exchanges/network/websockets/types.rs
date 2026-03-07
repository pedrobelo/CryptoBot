use tungstenite::{Error, Message};

#[derive(Debug)]
pub enum WebsocketError {
    ClosedByRemote,
    ConnectionError(Error),
    Timeout,
    UnexpectedMessage(Message),
}

impl From<Error> for WebsocketError {
    fn from(err: Error) -> WebsocketError {
        WebsocketError::ConnectionError(err)
    }
}
