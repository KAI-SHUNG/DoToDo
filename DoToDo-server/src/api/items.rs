use crate::api::extract::{AuthSession, parse_idempotency_key, parse_if_match};
use crate::error::AppError;
use crate::service::{CreateItemOutcome, ItemListQuery, QuickCreateOutcome};
use crate::state::AppState;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use dotodo_protocol::{
    BatchRequest, BatchResponse, CivilDate, Item, ItemId, ItemKind, ListItemsResponse, MoveTarget,
    NewItem, PatchItem, QuickCreateRequest, QuickCreateResponse, View,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ListQueryParams {
    pub view: Option<View>,
    pub kind: Option<ItemKind>,
    pub from: Option<CivilDate>,
    pub to: Option<CivilDate>,
    pub days: Option<u32>,
    pub q: Option<String>,
    pub tag: Option<String>,
    pub limit: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/api/v1/items",
    responses((status = 200, description = "List items", body = ListItemsResponse))
)]
pub async fn list_items(
    State(state): State<AppState>,
    _auth: AuthSession,
    Query(params): Query<ListQueryParams>,
) -> Result<Json<ListItemsResponse>, AppError> {
    let resp = state
        .items
        .list_items(ItemListQuery {
            view: params.view,
            kind: params.kind,
            from: params.from,
            to: params.to,
            days: params.days,
            q: params.q,
            tag: params.tag,
            limit: params.limit,
        })
        .await?;
    Ok(Json(resp))
}

#[utoipa::path(
    post,
    path = "/api/v1/items",
    request_body = NewItem,
    responses((status = 201, description = "Created item", body = Item))
)]
pub async fn create_item(
    State(state): State<AppState>,
    auth: AuthSession,
    headers: HeaderMap,
    Json(input): Json<NewItem>,
) -> Result<Response, AppError> {
    let idem_key = parse_idempotency_key(&headers);
    match state
        .items
        .create_item(auth.0.id, input, idem_key.as_deref())
        .await?
    {
        CreateItemOutcome::Replayed { status, body } => {
            let code = StatusCode::from_u16(status).unwrap_or(StatusCode::CREATED);
            Ok((
                code,
                [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
                body,
            )
                .into_response())
        }
        CreateItemOutcome::Created(item) => {
            let mut resp = (StatusCode::CREATED, Json(&item)).into_response();
            if let Ok(loc) = HeaderValue::from_str(&format!("/api/v1/items/{}", item.id)) {
                resp.headers_mut().insert(header::LOCATION, loc);
            }
            if let Ok(etag) = HeaderValue::from_str(&format!("\"{}\"", item.version)) {
                resp.headers_mut().insert(header::ETAG, etag);
            }
            Ok(resp)
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct QuickQuery {
    #[serde(default)]
    pub dry_run: bool,
}

#[utoipa::path(
    post,
    path = "/api/v1/items/quick",
    request_body = QuickCreateRequest,
    responses((status = 201, description = "Quick-created item", body = QuickCreateResponse))
)]
pub async fn quick_create(
    State(state): State<AppState>,
    auth: AuthSession,
    Query(q): Query<QuickQuery>,
    Json(req): Json<QuickCreateRequest>,
) -> Result<(StatusCode, Json<QuickCreateResponse>), AppError> {
    match state.items.quick_create(auth.0.id, &req.text, q.dry_run).await? {
        QuickCreateOutcome::DryRun(resp) => Ok((StatusCode::OK, Json(resp))),
        QuickCreateOutcome::Created(resp) => Ok((StatusCode::CREATED, Json(resp))),
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/items/{id}",
    responses((status = 200, description = "Single item", body = Item))
)]
pub async fn get_item(
    State(state): State<AppState>,
    _auth: AuthSession,
    Path(id): Path<ItemId>,
) -> Result<Json<Item>, AppError> {
    Ok(Json(state.items.get_item(id).await?))
}

#[utoipa::path(
    patch,
    path = "/api/v1/items/{id}",
    request_body = PatchItem,
    responses(
        (status = 200, description = "Updated item", body = Item),
        (status = 412, description = "Version mismatch")
    )
)]
pub async fn patch_item(
    State(state): State<AppState>,
    auth: AuthSession,
    headers: HeaderMap,
    Path(id): Path<ItemId>,
    Json(patch): Json<PatchItem>,
) -> Result<Response, AppError> {
    let if_match = parse_if_match(&headers)?;
    let item = state
        .items
        .patch_item(auth.0.id, id, patch, if_match)
        .await?;

    let mut resp = Json(&item).into_response();
    if let Ok(etag) = HeaderValue::from_str(&format!("\"{}\"", item.version)) {
        resp.headers_mut().insert(header::ETAG, etag);
    }
    Ok(resp)
}

#[utoipa::path(
    delete,
    path = "/api/v1/items/{id}",
    responses((status = 204, description = "Soft-deleted item"))
)]
pub async fn delete_item(
    State(state): State<AppState>,
    auth: AuthSession,
    headers: HeaderMap,
    Path(id): Path<ItemId>,
) -> Result<StatusCode, AppError> {
    let if_match = parse_if_match(&headers)?;
    state.items.delete_item(auth.0.id, id, if_match).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/items/{id}/complete",
    responses((status = 200, description = "Completed item", body = Item))
)]
pub async fn complete_item(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<ItemId>,
) -> Result<Json<Item>, AppError> {
    Ok(Json(state.items.complete_item(auth.0.id, id).await?))
}

#[utoipa::path(
    post,
    path = "/api/v1/items/{id}/reopen",
    responses((status = 200, description = "Reopened item", body = Item))
)]
pub async fn reopen_item(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<ItemId>,
) -> Result<Json<Item>, AppError> {
    Ok(Json(state.items.reopen_item(auth.0.id, id).await?))
}

#[utoipa::path(
    post,
    path = "/api/v1/items/{id}/restore",
    responses((status = 200, description = "Restored item", body = Item))
)]
pub async fn restore_item(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<ItemId>,
) -> Result<Json<Item>, AppError> {
    Ok(Json(state.items.restore_item(auth.0.id, id).await?))
}

#[utoipa::path(
    post,
    path = "/api/v1/items/{id}/move",
    request_body = MoveTarget,
    responses((status = 200, description = "Moved item", body = Item))
)]
pub async fn move_item(
    State(state): State<AppState>,
    auth: AuthSession,
    Path(id): Path<ItemId>,
    Json(target): Json<MoveTarget>,
) -> Result<Json<Item>, AppError> {
    Ok(Json(state.items.move_item(auth.0.id, id, target).await?))
}

#[utoipa::path(
    post,
    path = "/api/v1/items/batch",
    request_body = BatchRequest,
    responses((status = 200, description = "Batch result", body = BatchResponse))
)]
pub async fn batch_items(
    State(state): State<AppState>,
    auth: AuthSession,
    Json(req): Json<BatchRequest>,
) -> Result<Json<BatchResponse>, AppError> {
    Ok(Json(state.items.batch_items(auth.0.id, req).await?))
}
