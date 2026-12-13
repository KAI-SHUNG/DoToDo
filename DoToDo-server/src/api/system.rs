use crate::api::extract::AuthSession;
use crate::api::openapi::ApiDoc;
use crate::error::AppError;
use crate::state::AppState;
use axum::{Json, extract::State};
use dotodo_protocol::{ApiVersion, CURRENT_API_VERSION, MetaResponse, MinClientVersion};
use utoipa::OpenApi;

#[utoipa::path(
    get,
    path = "/api/v1/healthz",
    responses((status = 200, description = "Service is alive", body = String))
)]
pub async fn healthz() -> &'static str {
    "ok"
}

#[utoipa::path(
    get,
    path = "/api/v1/readyz",
    responses((status = 200, description = "Service and DB ready", body = String))
)]
pub async fn readyz(State(state): State<AppState>) -> Result<&'static str, AppError> {
    state
        .store
        .ping()
        .await
        .map_err(|_| AppError::Unavailable("数据库不可用".into()))?;
    Ok("ok")
}

#[utoipa::path(
    get,
    path = "/api/v1/meta",
    responses((status = 200, description = "Server metadata", body = MetaResponse))
)]
pub async fn meta(State(state): State<AppState>) -> Json<MetaResponse> {
    Json(MetaResponse {
        name: "DoToDo".to_string(),
        server_version: env!("CARGO_PKG_VERSION").to_string(),
        api_version: ApiVersion(CURRENT_API_VERSION),
        min_client_version: MinClientVersion {
            web: "1.0.0".to_string(),
            win: "1.0.0".to_string(),
        },
        features: vec![
            "bark".to_string(),
            "desktop".to_string(),
            "quickadd".to_string(),
            "sse".to_string(),
        ],
        server_time: state.clock.now(),
    })
}

pub async fn openapi_json(_auth: AuthSession) -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}
