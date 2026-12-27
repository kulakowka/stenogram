use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

/// What went wrong, in terms a caller can act on. Each kind has its own exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Failed = 1,
    Usage = 2,
    /// The chat is not on the allow list, or the person said no.
    Denied = 3,
    NotLoggedIn = 4,
    /// The message may or may not have been delivered.
    DeliveryUnknown = 5,
}

#[derive(Debug, Clone)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
    /// Error code from TDLib, when the error came from there.
    pub code: Option<i64>,
}

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into(), code: None }
    }
    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(Kind::Failed, message)
    }
    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(Kind::Usage, message)
    }
    pub fn denied(message: impl Into<String>) -> Self {
        Self::new(Kind::Denied, message)
    }
    pub fn not_logged_in() -> Self {
        Self::new(
            Kind::NotLoggedIn,
            "not logged in. Ask the person to run `stenogram login` in their own terminal",
        )
    }
    pub fn telegram(code: i64, message: &str) -> Self {
        Self { kind: Kind::Failed, message: format!("Telegram: {message}"), code: Some(code) }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::failed(e.to_string())
    }
}
