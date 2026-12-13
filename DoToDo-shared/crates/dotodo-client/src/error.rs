use dotodo_protocol::{ErrorEnvelope, Item};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("network error: {0}")]
    Network(String),

    #[error("unauthorized")]
    Unauthorized,

    #[error("rate limited, retry after {0}s")]
    RateLimited(u64),

    #[error("version mismatch")]
    VersionMismatch(Box<Item>),

    #[error("api error ({:?}): {}", .0.error.code, .0.error.message)]
    Api(ErrorEnvelope),

    #[error("decode error: {0}")]
    Decode(String),
}
