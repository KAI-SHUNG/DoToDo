use crate::Timestamp;
use serde::{Deserialize, Serialize};

pub const CURRENT_API_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ApiVersion(pub u32);

impl Default for ApiVersion {
    fn default() -> Self {
        Self(CURRENT_API_VERSION)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct MinClientVersion {
    pub web: String,
    pub win: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct MetaResponse {
    pub name: String,
    pub server_version: String,
    pub api_version: ApiVersion,
    pub min_client_version: MinClientVersion,
    pub features: Vec<String>,
    pub server_time: Timestamp,
}
