use std::error::Error;
use std::fmt::Display;
use tungstenite::Message;

#[derive(Debug)]
pub enum WsError {
    TopOfBooksDropped,
    ClosedByRemote,
    UnexpectedMessage(Message),
    TerminatedStream,
    TungsteniteError(tungstenite::Error),
}

impl Display for WsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WsError::TopOfBooksDropped => {
                write!(f, "Top of books dropped")
            }
            WsError::ClosedByRemote => {
                write!(f, "Closed by remote")
            }
            WsError::UnexpectedMessage(msg) => {
                write!(f, "Unexpected message: {msg:?}")
            }
            WsError::TerminatedStream => {
                write!(f, "Stream terminated")
            }
            WsError::TungsteniteError(err) => {
                write!(f, "WebSocket error: {err:?}")
            }
        }
    }
}

impl From<tungstenite::Error> for WsError {
    fn from(err: tungstenite::Error) -> Self {
        WsError::TungsteniteError(err)
    }
}

impl Error for WsError {}
