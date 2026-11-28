use thiserror::Error;

/// Structured error type for the Trove memory and library engine.
#[derive(Debug, Error)]
pub enum MemoryError {
    #[error("{0}")]
    NotFound(String),

    #[error("{message}")]
    VersionConflict {
        expected: i64,
        actual: i64,
        message: String,
    },

    #[error("{message}")]
    Conflict { code: &'static str, message: String },

    #[error("{0}")]
    Validation(String),

    #[error("{0}")]
    Forbidden(String),

    #[error("{0}")]
    InvalidTransition(String),

    #[error("storage error: {0}")]
    Storage(String),
}

pub type MemoryResult<T> = Result<T, MemoryError>;

impl MemoryError {
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    pub fn version_conflict(expected: i64, actual: i64) -> Self {
        Self::VersionConflict {
            expected,
            actual,
            message: format!("expected version {expected} but record is at version {actual}"),
        }
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict {
            code,
            message: message.into(),
        }
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::Forbidden(message.into())
    }

    pub fn invalid_transition(message: impl Into<String>) -> Self {
        Self::InvalidTransition(message.into())
    }

    pub fn storage(message: impl Into<String>) -> Self {
        Self::Storage(message.into())
    }

    /// Corresponding HTTP status code for API adapters.
    pub fn http_status(&self) -> u16 {
        match self {
            Self::Validation(_) => 400,
            Self::Forbidden(_) => 403,
            Self::NotFound(_) => 404,
            Self::VersionConflict { .. } | Self::Conflict { .. } | Self::InvalidTransition(_) => {
                409
            }
            Self::Storage(_) => 500,
        }
    }

    /// Stable machine-readable error code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "not_found",
            Self::VersionConflict { .. } => "version_conflict",
            Self::Conflict { code, .. } => code,
            Self::Validation(_) => "invalid_request",
            Self::Forbidden(_) => "forbidden",
            Self::InvalidTransition(_) => "invalid_transition",
            Self::Storage(_) => "storage_error",
        }
    }

    /// Clean human-readable error message.
    pub fn message(&self) -> String {
        self.to_string()
    }
}

impl From<rusqlite::Error> for MemoryError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Storage(err.to_string())
    }
}

impl From<serde_json::Error> for MemoryError {
    fn from(err: serde_json::Error) -> Self {
        Self::Storage(format!("serialization error: {err}"))
    }
}

impl From<std::io::Error> for MemoryError {
    fn from(err: std::io::Error) -> Self {
        Self::Storage(format!("io error: {err}"))
    }
}
