use crate::exchanges::network::rest::rest_errors::RestError;
use prost::DecodeError;
use std::fmt::Display;
use std::num::ParseFloatError;

#[derive(Debug)]
pub enum ExchangeError2 {
    NonExistentPair(String),
    UnexpectedMessageFromExchange(String),
    DecodeError(DecodeError),

    ParsingError(ParseFloatError),
    SerdeError(serde_json::Error),

    MissingSubscriptionMessage,

    TransportError(RestError),
}

impl Display for ExchangeError2 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExchangeError2::NonExistentPair(pair) => {
                write!(f, "Non existent pair: {}", pair)
            }
            ExchangeError2::UnexpectedMessageFromExchange(msg) => {
                write!(f, "Unexpected message from Exchange: {}", msg)
            }
            ExchangeError2::DecodeError(err) => {
                write!(f, "Decode error: {}", err)
            }
            ExchangeError2::ParsingError(parse_error) => {
                write!(f, "Parsing error: {}", parse_error)
            }
            ExchangeError2::SerdeError(e) => {
                write!(f, "Serde Error: {}", e)
            }
            ExchangeError2::MissingSubscriptionMessage => {
                write!(f, "Missing subscription message")
            }
            ExchangeError2::TransportError(rest_error) => {
                write!(f, "Rest error: {}", rest_error)
            }
        }
    }
}

impl PartialEq for ExchangeError2 {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::NonExistentPair(a), Self::NonExistentPair(b)) => a == b,
            (Self::UnexpectedMessageFromExchange(a), Self::UnexpectedMessageFromExchange(b)) => {
                a == b
            }
            (Self::MissingSubscriptionMessage, Self::MissingSubscriptionMessage) => true,

            // Compare by error message string since ParseFloatError doesn't impl PartialEq
            (Self::ParsingError(a), Self::ParsingError(b)) => a.to_string() == b.to_string(),
            (Self::SerdeError(a), Self::SerdeError(b)) => a.to_string() == b.to_string(),

            _ => false,
        }
    }
}

impl From<ParseFloatError> for ExchangeError2 {
    fn from(err: ParseFloatError) -> Self {
        ExchangeError2::ParsingError(err)
    }
}
impl From<serde_json::Error> for ExchangeError2 {
    fn from(err: serde_json::Error) -> Self {
        ExchangeError2::SerdeError(err)
    }
}

impl From<DecodeError> for ExchangeError2 {
    fn from(err: DecodeError) -> ExchangeError2 {
        ExchangeError2::DecodeError(err)
    }
}

impl From<RestError> for ExchangeError2 {
    fn from(err: RestError) -> ExchangeError2 {
        ExchangeError2::TransportError(err)
    }
}
