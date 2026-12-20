use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    ErrDbLocked,
    ErrDbConstraint,
    ErrIngestFormat,
    ErrIngestParse,
    ErrAiAuth,
    ErrAiRateLimit,
    ErrAiSchema,
    ErrMcpUnauthorized,
    ErrForestNoActiveTree,
    ErrInvalidInput,
    ErrInternal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>, retryable: bool) -> Self {
        Self {
            code,
            message: message.into(),
            retryable,
            details: None,
        }
    }

    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    pub fn db_locked(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::ErrDbLocked, msg, true)
    }

    pub fn db_constraint(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::ErrDbConstraint, msg, false)
    }

    pub fn ai_schema(msg: impl Into<String>, details: Value) -> Self {
        Self::new(ErrorCode::ErrAiSchema, msg, true).with_details(details)
    }

    pub fn mcp_unauthorized() -> Self {
        Self::new(
            ErrorCode::ErrMcpUnauthorized,
            "Invalid or missing MCP bearer token",
            false,
        )
    }

    pub fn invalid_input(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::ErrInvalidInput, msg, false)
    }

    pub fn internal(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::ErrInternal, msg, false)
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{:?}] {}", self.code, self.message)
    }
}

impl std::error::Error for ApiError {}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        match &err {
            sqlx::Error::Database(db_err) => {
                let code = db_err.code().unwrap_or_default();
                let code_str = code.as_ref();
                if code_str == "5"
                    || code_str == "6"
                    || code_str.starts_with("5(")
                    || code_str.starts_with("6(")
                {
                    ApiError::db_locked(db_err.message().to_string())
                } else {
                    ApiError::db_constraint(db_err.message().to_string())
                }
            }
            sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed | sqlx::Error::Io(_) => {
                ApiError::db_locked(err.to_string())
            }
            _ => ApiError::internal(err.to_string()),
        }
    }
}

impl From<std::io::Error> for ApiError {
    fn from(err: std::io::Error) -> Self {
        ApiError::internal(err.to_string())
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(err: serde_json::Error) -> Self {
        ApiError::internal(format!("JSON serialization failed: {err}"))
    }
}
