use thiserror::Error;

/// Every error the core can return. `kind()` gives a stable code for the API.
#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Conflict(String),
    #[error("You are not allowed to do this")]
    Forbidden,
    #[error("Please sign in again")]
    Unauthorized,
    #[error("Too many wrong PINs. Try again in {0} seconds")]
    RateLimited(u64),
    #[error("Printer problem: {0}")]
    Printer(String),
    #[error("Email problem: {0}")]
    Mail(String),
    #[error("Database problem: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("File problem: {0}")]
    Io(#[from] std::io::Error),
    #[error("Data problem: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn kind(&self) -> &'static str {
        match self {
            Error::NotFound(_) => "not_found",
            Error::Invalid(_) => "invalid",
            Error::Conflict(_) => "conflict",
            Error::Forbidden => "forbidden",
            Error::Unauthorized => "unauthorized",
            Error::RateLimited(_) => "rate_limited",
            Error::Printer(_) => "printer",
            Error::Mail(_) => "mail",
            Error::Db(_) => "database",
            Error::Io(_) => "io",
            Error::Json(_) => "data",
            Error::Other(_) => "other",
        }
    }
    pub fn invalid(msg: impl Into<String>) -> Self {
        Error::Invalid(msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        Error::NotFound(msg.into())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
