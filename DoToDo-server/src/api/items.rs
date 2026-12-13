use crate::api::extract::{AuthSession, parse_idempotency_key, parse_if_match};
use crate::error::AppError;
use crate::state::AppState;
use crate::store::idempotency::{IdempotencyHit, hash_request_body};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use dotodo_protocol::{
    BatchOp, BatchRequest, BatchResponse, CivilDate, Item, ItemId, ItemKind, ListItemsResponse,
    MoveTarget, NewItem, PatchItem, QuickCreateRequest, QuickCreateResponse, QuickParsedSummary,
    SseEvent, View, filter_view, schedule_date_span, sort_items,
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
    let now = state.clock.now();
    let settings = state.store.get_settings(now).await?;
    let today = now.to_civil_date(&settings.timezone);
    let all = state.store.list_all_items().await?;

    let view = params.view.unwrap_or(View::Today);
    let mut items: Vec<Item> = if let (Some(from), Some(to)) = (params.from, params.to) {
        all.into_iter()
            .filter(|it| {
                if it.deleted_at.is_some() {
                    return false;
                }
                let Some(sched) = &it.schedule else {
                    return false;
                };
                let (s, e) = schedule_date_span(sched, &settings.timezone);
                s <= to && e >= from
            })
            .collect()
    } else {
        filter_view(
            &all,
            view,
            today,
            &settings.timezone,
            params.days.unwrap_or(7),
        )
        .into_iter()
        .cloned()
        .collect()
    };

    if let Some(kind) = params.kind {
        items.retain(|i| i.kind == kind);
    }
    if let Some(tag) = &params.tag {
        items.retain(|i| i.tags.iter().any(|t| t == tag));
    }
    if let Some(q) = &params.q
        && !q.trim().is_empty()
    {
        let needle = q.trim().to_lowercase();
        items.retain(|i| {
            i.title.to_lowercase().contains(&needle) || i.notes.to_lowercase().contains(&needle)
        });
    }

    sort_items(&mut items, view, today, now, &settings.timezone);

    let limit = params.limit.unwrap_or(50).clamp(1, 200) as usize;
    items.truncate(limit);

    let rev = state.store.current_rev().await?;
    Ok(Json(ListItemsResponse {
        items,
        next_cursor: None,
        rev,
        today,
    }))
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
    let now = state.clock.now();
    let idem_key = parse_idempotency_key(&headers);
    let req_bytes = serde_json::to_vec(&input).unwrap_or_default();
    let req_hash = hash_request_body(&req_bytes);

    if let Some(key) = &idem_key {
        match state
            .store
            .check_idempotency(auth.0.id, key, &req_hash, now)
            .await?
        {
            IdempotencyHit::Replay { status, body } => {
                let code = StatusCode::from_u16(status).unwrap_or(StatusCode::CREATED);
                return Ok((
                    code,
                    [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
                    body,
                )
                    .into_response());
            }
            IdempotencyHit::Conflict => return Err(AppError::IdempotencyConflict),
            IdempotencyHit::Miss => {}
        }
    }

    let settings = state.store.get_settings(now).await?;
    let item = state.store.create_item(input, &settings, now).await?;

    state.hub.publish_all(SseEvent::Changed {
        rev: item.rev,
        item_ids: vec![item.id],
        origin_session: Some(auth.0.id),
    });
    state.scheduler_wake.notify_one();

    let body_str =
        serde_json::to_string(&item).map_err(|e| AppError::Internal(e.to_string()))?;
    if let Some(key) = &idem_key {
        let _ = state
            .store
            .save_idempotency(auth.0.id, key, &req_hash, 201, &body_str, now)
            .await;
    }

    let mut resp = (StatusCode::CREATED, Json(&item)).into_response();
    if let Ok(loc) = HeaderValue::from_str(&format!("/api/v1/items/{}", item.id)) {
        resp.headers_mut().insert(header::LOCATION, loc);
    }
    if let Ok(etag) = HeaderValue::from_str(&format!("\"{}\"", item.version)) {
        resp.headers_mut().insert(header::ETAG, etag);
    }
    Ok(resp)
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
    let now = state.clock.now();
    let settings = state.store.get_settings(now).await?;
    let today = now.to_civil_date(&settings.timezone);
    let parsed = dotodo_quickadd::parse(&req.text, today, &settings.timezone);
    let summary = QuickParsedSummary {
        title: parsed.title.clone(),
        matched: parsed.spans.iter().map(|s| s.text.clone()).collect(),
    };

    let new_item = parsed.into_new_item();
    if q.dry_run {
        dotodo_protocol::validate_new_item(&new_item)?;
        let preview_item = Item {
            id: ItemId::new(),
            kind: new_item.kind,
            title: new_item.title,
            notes: new_item.notes,
            status: dotodo_protocol::ItemStatus::Open,
            schedule: new_item.schedule,
            reminders: vec![],
            priority: new_item.priority,
            tags: new_item.tags,
            sort_key: dotodo_protocol::SortKey::default(),
            completed_at: None,
            deleted_at: None,
            created_at: now,
            updated_at: now,
            version: 0,
            rev: 0,
        };
        return Ok((
            StatusCode::OK,
            Json(QuickCreateResponse {
                item: preview_item,
                parsed: summary,
            }),
        ));
    }

    let item = state.store.create_item(new_item, &settings, now).await?;
    state.hub.publish_all(SseEvent::Changed {
        rev: item.rev,
        item_ids: vec![item.id],
        origin_session: Some(auth.0.id),
    });
    state.scheduler_wake.notify_one();

    Ok((
        StatusCode::CREATED,
        Json(QuickCreateResponse {
            item,
            parsed: summary,
        }),
    ))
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
    let item = state.store.get_item(id).await?;
    Ok(Json(item))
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
    let now = state.clock.now();
    let settings = state.store.get_settings(now).await?;
    let item = state
        .store
        .patch_item(id, patch, if_match, &settings, now)
        .await?;

    state.hub.publish_all(SseEvent::Changed {
        rev: item.rev,
        item_ids: vec![item.id],
        origin_session: Some(auth.0.id),
    });
    state.scheduler_wake.notify_one();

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
    let now = state.clock.now();
    let rev = state.store.delete_item(id, if_match, now).await?;
    state.hub.publish_all(SseEvent::Changed {
        rev,
        item_ids: vec![id],
        origin_session: Some(auth.0.id),
    });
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
    let now = state.clock.now();
    let item = state.store.complete_item(id, now).await?;
    state.hub.publish_all(SseEvent::Changed {
        rev: item.rev,
        item_ids: vec![item.id],
        origin_session: Some(auth.0.id),
    });
    Ok(Json(item))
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
    let now = state.clock.now();
    let item = state.store.reopen_item(id, now).await?;
    state.hub.publish_all(SseEvent::Changed {
        rev: item.rev,
        item_ids: vec![item.id],
        origin_session: Some(auth.0.id),
    });
    state.scheduler_wake.notify_one();
    Ok(Json(item))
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
    let now = state.clock.now();
    let item = state.store.restore_item(id, now).await?;
    state.hub.publish_all(SseEvent::Changed {
        rev: item.rev,
        item_ids: vec![item.id],
        origin_session: Some(auth.0.id),
    });
    Ok(Json(item))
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
    let now = state.clock.now();
    let item = state.store.move_item(id, target, now).await?;
    state.hub.publish_all(SseEvent::Changed {
        rev: item.rev,
        item_ids: vec![item.id],
        origin_session: Some(auth.0.id),
    });
    Ok(Json(item))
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
    if req.ops.len() > 100 {
        return Err(AppError::BadRequest("批量操作最多 100 条".into()));
    }
    let now = state.clock.now();
    let settings = state.store.get_settings(now).await?;
    let mut items = Vec::with_capacity(req.ops.len());
    let mut changed_ids = Vec::with_capacity(req.ops.len());

    for op in req.ops {
        match op {
            BatchOp::Complete { id } => {
                let it = state.store.complete_item(id, now).await?;
                changed_ids.push(it.id);
                items.push(it);
            }
            BatchOp::Reopen { id } => {
                let it = state.store.reopen_item(id, now).await?;
                changed_ids.push(it.id);
                items.push(it);
            }
            BatchOp::Delete { id } => {
                let _ = state.store.delete_item(id, None, now).await?;
                changed_ids.push(id);
                if let Ok(it) = state.store.get_item(id).await {
                    items.push(it);
                }
            }
            BatchOp::Restore { id } => {
                let it = state.store.restore_item(id, now).await?;
                changed_ids.push(it.id);
                items.push(it);
            }
            BatchOp::Patch { id, patch } => {
                let it = state
                    .store
                    .patch_item(id, patch, None, &settings, now)
                    .await?;
                changed_ids.push(it.id);
                items.push(it);
            }
        }
    }

    let rev = state.store.current_rev().await?;
    if !changed_ids.is_empty() {
        state.hub.publish_all(SseEvent::Changed {
            rev,
            item_ids: changed_ids,
            origin_session: Some(auth.0.id),
        });
        state.scheduler_wake.notify_one();
    }

    Ok(Json(BatchResponse { items, rev }))
}
