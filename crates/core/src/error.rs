use reqwest::StatusCode;
use serde::{Serialize, Serializer};

pub type Result<T> = std::result::Result<T, Error>;

/// Messages are shown to players as they are, so they are written for them.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Message(String),
    #[error("This was cancelled")]
    Stopped,
    #[error("Couldn't read or write a file: {0}")]
    Io(#[from] std::io::Error),
    #[error("{}", explain(.0))]
    Network(#[from] reqwest::Error),
    #[error("The server sent something that couldn't be understood. Try again later.")]
    BadReply(serde_json::Error),
    #[error("The server is busy. Wait a minute and try again.")]
    RateLimited,
    #[error("A data file couldn't be understood: {0}")]
    Json(#[from] serde_json::Error),
    #[error("This pack file is damaged or isn't a zip file: {0}")]
    Zip(#[from] zip::result::ZipError),
}

impl Error {
    pub fn msg(text: impl Into<String>) -> Self {
        Self::Message(text.into())
    }

    /// A message with what only helps someone who looks into it.
    pub(crate) fn detailed(text: &str, details: &str) -> Self {
        Self::Message(format!("{text}{DETAILS}{details}"))
    }

    /// Whether the server answered that what was asked for doesn't exist.
    pub(crate) fn is_not_found(&self) -> bool {
        matches!(self, Self::Network(e) if e.status() == Some(StatusCode::NOT_FOUND))
    }

    /// Whether no server could be reached at all.
    pub(crate) fn is_offline(&self) -> bool {
        matches!(self, Self::Network(e) if e.is_connect() || e.is_timeout())
    }

    /// Whether the server couldn't be reached, or is having trouble of its own.
    pub(crate) fn is_down(&self) -> bool {
        let trouble = |e: &reqwest::Error| e.status().is_some_and(|s| s.is_server_error());
        self.is_offline() || matches!(self, Self::Network(e) if trouble(e))
    }

    /// Whether the connection was lost after the server had begun to answer.
    pub(crate) fn is_cut_off(&self) -> bool {
        matches!(self, Self::Network(e) if cut_off(e))
    }
}

fn cut_off(error: &reqwest::Error) -> bool {
    error.is_body() || error.is_decode()
}

/// Only blames the internet connection when that can be the cause.
fn explain(error: &reqwest::Error) -> &'static str {
    match error.status() {
        Some(StatusCode::NOT_FOUND | StatusCode::GONE) => {
            "The server doesn't have this. It may have been removed."
        }
        Some(status) if status.is_server_error() => {
            "The server has a problem of its own. Try again later."
        }
        Some(_) => "The server refused the request.",
        None if cut_off(error) => {
            "The connection was lost halfway. Check your internet connection and try again."
        }
        None => "Couldn't reach the server. Check your internet connection.",
    }
}

/// What only helps someone who looks into it: an error with everything behind it.
fn technical(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut next = error.source();
    while let Some(error) = next {
        let more = error.to_string();
        if !text.contains(&more) {
            text = format!("{text}: {more}");
        }
        next = error.source();
    }
    text
}

/// The window shows what comes after `DETAILS` only when someone asks for it, see
/// `Problem` in `ui.tsx`.
const DETAILS: &str = "\n\nDetails: ";

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let details = match self {
            Self::Network(error) => technical(error),
            Self::BadReply(error) => technical(error),
            _ => return serializer.serialize_str(&self.to_string()),
        };
        serializer.serialize_str(&format!("{self}{DETAILS}{details}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn keeps_technical_text_apart() {
        // Nothing listens there.
        let failed = reqwest::get("http://127.0.0.1:1/x").await.unwrap_err();
        let error = Error::from(failed);
        let plain = "Couldn't reach the server. Check your internet connection.";
        assert_eq!(error.to_string(), plain);
        let sent = serde_json::to_value(&error).unwrap();
        let (first, details) = sent.as_str().unwrap().split_once(DETAILS).unwrap();
        assert_eq!(first, plain);
        assert!(details.contains("127.0.0.1"), "{details}");
        assert_eq!(serde_json::to_value(Error::msg("No")).unwrap(), "No");
    }
}
