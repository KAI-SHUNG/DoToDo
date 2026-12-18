use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use dotodo_protocol::{ErrorCode, ErrorEnvelope, Item, ValidationError};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("bad request: {0}")]
    BadRequest(String),

    #[error("unauthorized: {0}")]
    Unauthorized(String),

    #[error("invalid password")]
    InvalidPassword,

    #[error("forbidden: {0}")]
    Forbidden(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("idempotency conflict")]
    IdempotencyConflict,

    #[error("resync required")]
    ResyncRequired,

    #[error("version mismatch")]
    VersionMismatch(Box<Item>),

    #[error("validation failed: {0}")]
    Validation(#[from] ValidationError),

    #[error("rate limited (retry after {retry_after_secs}s)")]
    RateLimited { retry_after_secs: u64 },

    #[error("upstream failed: {0}")]
    UpstreamFailed(String),

    #[error("service unavailable: {0}")]
    Unavailable(String),

    #[error("internal error: {0}")]
    Internal(String),
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        match err {
            sqlx::Error::RowNotFound => AppError::NotFound("资源不存在".into()),
            other => {
                tracing::error!(error = %other, "database error");
                AppError::Internal("数据库操作失败".into())
            }
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::VersionMismatch(current) => {
                let body = serde_json::json!({
                    "error": {
                        "code": ErrorCode::VersionMismatch,
                        "message": "版本冲突，内容已在其他设备修改",
                    },
                    "current": current,
                });
                (StatusCode::PRECONDITION_FAILED, Json(body)).into_response()
            }
            AppError::RateLimited { retry_after_secs } => {
                let env = ErrorEnvelope::new(
                    ErrorCode::RateLimited,
                    format!("请求过于频繁，请在 {retry_after_secs} 秒后重试"),
                );
                let mut resp = (StatusCode::TOO_MANY_REQUESTS, Json(env)).into_response();
                if let Ok(val) = HeaderValue::from_str(&retry_after_secs.to_string()) {
                    resp.headers_mut().insert(header::RETRY_AFTER, val);
                }
                resp
            }
            AppError::Validation(v) => {
                (StatusCode::UNPROCESSABLE_ENTITY, Json(v.to_envelope())).into_response()
            }
            other => {
                let (status, code, msg) = match other {
                    AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, ErrorCode::BadRequest, m),
                    AppError::Unauthorized(m) => {
                        (StatusCode::UNAUTHORIZED, ErrorCode::Unauthorized, m)
                    }
                    AppError::InvalidPassword => (
                        StatusCode::UNAUTHORIZED,
                        ErrorCode::InvalidPassword,
                        "密码错误".into(),
                    ),
                    AppError::Forbidden(m) => (StatusCode::FORBIDDEN, ErrorCode::Forbidden, m),
                    AppError::NotFound(m) => (StatusCode::NOT_FOUND, ErrorCode::NotFound, m),
                    AppError::IdempotencyConflict => (
                        StatusCode::CONFLICT,
                        ErrorCode::IdempotencyConflict,
                        "同一 Idempotency-Key 对应的请求内容不一致".into(),
                    ),
                    AppError::ResyncRequired => (
                        StatusCode::GONE,
                        ErrorCode::ResyncRequired,
                        "同步游标已过期，请全量刷新".into(),
                    ),
                    AppError::UpstreamFailed(m) => {
                        (StatusCode::BAD_GATEWAY, ErrorCode::UpstreamFailed, m)
                    }
                    AppError::Unavailable(m) => {
                        (StatusCode::SERVICE_UNAVAILABLE, ErrorCode::Unavailable, m)
                    }
                    AppError::Internal(m) => {
                        tracing::error!(error = %m, "internal server error");
                        (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            ErrorCode::Internal,
                            "服务器内部错误".into(),
                        )
                    }
                    AppError::VersionMismatch(_)
                    | AppError::RateLimited { .. }
                    | AppError::Validation(_) => unreachable!(),
                };
                (status, Json(ErrorEnvelope::new(code, msg))).into_response()
            }
        }
    }
}
