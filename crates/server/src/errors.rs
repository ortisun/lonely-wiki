//! What goes wrong while the wiki answers, and what the answer says.
//!
//! A function that may refuse returns [`Result`]. A refusal that the person or the agent must
//! read is an [`Error::Wiki`], made with [`Error::wiki`]; anything that the code did not expect
//! becomes [`Error::Internal`] with `?`, is written to the log, and answers with a sentence that
//! says nothing about the inside of the server.

use std::fmt;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tokio_postgres::error::SqlState;

/// What a function of the server returns.
pub type Result<T> = std::result::Result<T, Error>;

/// Why a request has no answer of its own.
#[derive(Debug)]
pub enum Error {
    /// A request the wiki refuses, with a message for the person or the agent that made it.
    Wiki {
        /// One of 400, 401, 403, 404, 409, 422, 429 and 502.
        status: StatusCode,
        /// The sentence that the screens show.
        message: String,
        /// More about the refusal, for a program, when there is any.
        details: Option<Value>,
    },
    /// The body is JSON and is not what the address takes: what [`crate::input`] refuses.
    /// The text is the message of the first thing that is wrong.
    Invalid(String),
    /// The body is not JSON.
    NotJson,
    /// The body is larger than the wiki takes.
    TooLarge,
    /// Anything else. The text goes to the log and never to the answer.
    Internal(String),
}

impl Error {
    /// A refusal with a status and a message.
    ///
    /// ```
    /// use lonely_wiki_server::errors::Error;
    /// let refused = Error::wiki(404, "There is no such group.");
    /// assert_eq!(refused.status(), 404);
    /// assert_eq!(refused.to_string(), "There is no such group.");
    /// ```
    #[must_use]
    pub fn wiki(status: u16, message: impl Into<String>) -> Self {
        Self::Wiki {
            status: StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            message: message.into(),
            details: None,
        }
    }

    /// A refusal that also carries details for a program.
    #[must_use]
    pub fn with_details(status: u16, message: impl Into<String>, details: Value) -> Self {
        Self::Wiki {
            status: StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            message: message.into(),
            details: Some(details),
        }
    }

    /// Something that the code did not expect, with words for the log.
    #[must_use]
    pub fn internal(reason: impl fmt::Display) -> Self {
        Self::Internal(reason.to_string())
    }

    /// The status of the answer.
    #[must_use]
    pub fn status(&self) -> u16 {
        match self {
            Self::Wiki { status, .. } => status.as_u16(),
            Self::Invalid(_) | Self::NotJson | Self::TooLarge => 400,
            Self::Internal(_) => 500,
        }
    }

    /// The body of the answer.
    #[must_use]
    pub fn body(&self) -> Value {
        match self {
            Self::Wiki { message, details: Some(details), .. } => json!({ "error": message, "details": details }),
            Self::Wiki { message, details: None, .. } => json!({ "error": message }),
            Self::Invalid(message) => json!({ "error": format!("The request is not valid: {message}") }),
            Self::NotJson => json!({ "error": "The request is not JSON." }),
            Self::TooLarge => json!({ "error": "The request is larger than 24 MiB." }),
            Self::Internal(_) => json!({ "error": "The wiki failed to answer. The error is in its log." }),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wiki { message, .. } | Self::Invalid(message) | Self::Internal(message) => formatter.write_str(message),
            Self::NotJson => formatter.write_str("The request is not JSON."),
            Self::TooLarge => formatter.write_str("The request is larger than 24 MiB."),
        }
    }
}

impl std::error::Error for Error {}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        if let Self::Internal(reason) = &self {
            eprintln!("{reason}");
        }
        let status = StatusCode::from_u16(self.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (status, [(CONTENT_TYPE, "application/json")], self.body().to_string()).into_response()
    }
}

/// What a request is told when one of its texts has the character U+0000.
pub const ZERO: &str = "A text of the request has the character U+0000, which the wiki does not keep.";

/// What a request is told when one of its numbers is past what the database holds.
pub const LARGE: &str = "A number of the request is outside what the wiki holds.";

impl From<tokio_postgres::Error> for Error {
    fn from(error: tokio_postgres::Error) -> Self {
        // The words of PostgreSQL say which statement and which rule, which the log needs.
        match error.as_db_error() {
            // PostgreSQL cut it at the limit of the pool: the log says which setting that is.
            Some(database) if *database.code() == SqlState::QUERY_CANCELED => Self::Internal(format!(
                "The database cut a statement that passed its limit of time, which is STATEMENT_TIMEOUT_SECONDS: {database}"
            )),
            // PostgreSQL holds no text with the character zero. Such a text came in a request,
            // since the server writes none itself, so the request is refused and nothing is kept.
            Some(database) if *database.code() == SqlState::CHARACTER_NOT_IN_REPERTOIRE => Self::wiki(400, ZERO),
            // A number that an address or a body names, past what a column holds.
            Some(database) if *database.code() == SqlState::NUMERIC_VALUE_OUT_OF_RANGE => Self::wiki(400, LARGE),
            Some(database) => Self::Internal(format!("The database refused a statement: {database}")),
            None => Self::Internal(format!("The database did not answer: {error}")),
        }
    }
}

impl From<deadpool_postgres::PoolError> for Error {
    fn from(error: deadpool_postgres::PoolError) -> Self {
        Self::Internal(format!("No connection to the database: {error}"))
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Internal(error.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Internal(format!("A value is not what the code expects: {error}"))
    }
}

impl From<tokio::task::JoinError> for Error {
    fn from(error: tokio::task::JoinError) -> Self {
        Self::Internal(format!("A task ended before its answer: {error}"))
    }
}
