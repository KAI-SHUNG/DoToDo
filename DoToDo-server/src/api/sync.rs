use crate::api::extract::AuthSession;
use crate::error::AppError;
use crate::state::AppState;
use axum::{
    Json,
    extract::{Query, State},
};
use dotodo_protocol::SyncResponse;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct SyncQuery {
    #[serde(default)]
    pub since: u64,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

fn default_limit() -> u32 {
    500
}

#[utoipa::path(
    get,
    path = "/api/v1/sync",
    responses(
        (status = 200, description = "Incremental changes", body = SyncResponse),
        (status = 410, description = "Resync required")
    )
)]
pub async fn sync_changes(
    State(state): State<AppState>,
    _auth: AuthSession,
    Query(q): Query<SyncQuery>,
) -> Result<Json<SyncResponse>, AppError> {
    let (changes, next_rev, has_more) = state.store.sync_changes(q.since, q.limit).await?;
    Ok(Json(SyncResponse {
        changes,
        next_rev,
        has_more,
        server_time: state.clock.now(),
    }))
}
