use thiserror::Error;

#[derive(Debug, Error)]
pub enum RestError {
    /// The server returned a non-2xx status code.
    #[error("HTTP {status}: {body}")]
    HttpStatus { status: u16, body: String },

    /// A network-level failure (connection refused, timeout, DNS, …).
    #[error("Network error: {0}")]
    Network(#[source] reqwest::Error),

    /// The response body could not be read.
    #[error("Failed to read response body: {0}")]
    Body(#[source] reqwest::Error),
}
