use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use dotodo_protocol::*;
use dotodo_server::{
    AppState, build_app,
    clock::MockClock,
    config::Config,
    security::{SecretBox, hash_password},
    store::SqliteStore,
};
use std::sync::Arc;
use tower::ServiceExt;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers};

struct TestEnv {
    app: axum::Router,
    state: AppState,
    clock: Arc<MockClock>,
    password: String,
}

async fn setup_test_env() -> TestEnv {
    let password = "test-secret-password".to_string();
    let mut cfg = Config::default();
    cfg.auth.password_hash = hash_password(&password).unwrap();

    let store = SqliteStore::connect_memory().await.unwrap();
    store.migrate().await.unwrap();

    let start_ts: Timestamp = "2026-12-12T10:00:00+08:00".parse().unwrap();
    let clock = Arc::new(MockClock::new(start_ts));
    let state = AppState::new(cfg, store, clock.clone(), SecretBox::generate());
    let app = build_app(state.clone());

    TestEnv {
        app,
        state,
        clock,
        password,
    }
}

async fn json_req(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    for (k, v) in extra_headers {
        builder = builder.header(*k, *v);
    }
    let req = if let Some(b) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&b).unwrap()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };

    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let val = if bytes.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            serde_json::Value::String(String::from_utf8_lossy(&bytes).to_string())
        })
    };
    (status, val)
}

async fn login_token(env: &TestEnv) -> String {
    let (status, val) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        &[],
        Some(serde_json::json!({
            "password": env.password,
            "device": { "name": "test-cli", "kind": "cli" }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let resp: LoginResponse = serde_json::from_value(val).unwrap();
    assert!(resp.token.starts_with("dtd_s_"));
    resp.token
}

#[tokio::test]
async fn system_and_auth_flow() {
    let env = setup_test_env().await;

    let (status, val) = json_req(&env.app, Method::GET, "/api/v1/meta", None, &[], None).await;
    assert_eq!(status, StatusCode::OK);
    let meta: MetaResponse = serde_json::from_value(val).unwrap();
    assert_eq!(meta.name, "DoToDo");
    assert_eq!(meta.api_version.0, 1);

    // Wrong password -> 401
    let (status, _) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        &[],
        Some(serde_json::json!({
            "password": "wrong",
            "device": { "name": "bad", "kind": "cli" }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Valid login + session + logout
    let token = login_token(&env).await;
    let (status, _) = json_req(
        &env.app,
        Method::GET,
        "/api/v1/auth/session",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/auth/logout",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Revoked token -> 401
    let (status, _) = json_req(
        &env.app,
        Method::GET,
        "/api/v1/auth/session",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn items_crud_idempotency_optimistic_lock_and_sync() {
    let env = setup_test_env().await;
    let token = login_token(&env).await;

    // Create inbox todo with idempotency key
    let body = serde_json::json!({ "title": "买牛奶" });
    let (s1, v1) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/items",
        Some(&token),
        &[("idempotency-key", "key-001")],
        Some(body.clone()),
    )
    .await;
    assert_eq!(s1, StatusCode::CREATED);
    let item1: Item = serde_json::from_value(v1).unwrap();
    assert_eq!(item1.title, "买牛奶");
    assert!(item1.schedule.is_none());

    // Replay same idempotency key returns identical item
    let (s2, v2) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/items",
        Some(&token),
        &[("idempotency-key", "key-001")],
        Some(body),
    )
    .await;
    assert_eq!(s2, StatusCode::CREATED);
    let item1_replay: Item = serde_json::from_value(v2).unwrap();
    assert_eq!(item1_replay.id, item1.id);

    // Quick create event with time range
    let (sq, vq) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/items/quick",
        Some(&token),
        &[],
        Some(serde_json::json!({ "text": "明天 14:00-15:00 牙医 #生活 @提前15分钟" })),
    )
    .await;
    assert_eq!(sq, StatusCode::CREATED);
    let quick: QuickCreateResponse = serde_json::from_value(vq).unwrap();
    assert_eq!(quick.item.kind, ItemKind::Event);
    assert_eq!(quick.item.title, "牙医");
    assert_eq!(quick.item.tags, vec!["生活"]);
    assert_eq!(quick.item.reminders.len(), 1);

    // Optimistic lock mismatch -> 412 with current item
    let (s412, v412) = json_req(
        &env.app,
        Method::PATCH,
        &format!("/api/v1/items/{}", item1.id),
        Some(&token),
        &[("if-match", "\"99\"")],
        Some(serde_json::json!({ "title": "冲突更新" })),
    )
    .await;
    assert_eq!(s412, StatusCode::PRECONDITION_FAILED);
    assert_eq!(v412["current"]["id"], item1.id.to_string());

    // Complete item & verify incremental sync
    let (sc, vc) = json_req(
        &env.app,
        Method::POST,
        &format!("/api/v1/items/{}/complete", item1.id),
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(sc, StatusCode::OK);
    let done_item: Item = serde_json::from_value(vc).unwrap();
    assert_eq!(done_item.status, ItemStatus::Done);

    let (ss, vs) = json_req(
        &env.app,
        Method::GET,
        "/api/v1/sync?since=0",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(ss, StatusCode::OK);
    let sync: SyncResponse = serde_json::from_value(vs).unwrap();
    assert_eq!(sync.changes.len(), 2);
    assert!(sync.next_rev >= 3);
}

#[tokio::test]
async fn scheduler_fires_reminder_and_delivers_to_bark() {
    let env = setup_test_env().await;
    let token = login_token(&env).await;

    // Mock Bark server
    let bark_mock = MockServer::start().await;
    Mock::given(matchers::method("POST"))
        .and(matchers::path("/push"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 200,
            "message": "success"
        })))
        .expect(1)
        .mount(&bark_mock)
        .await;

    // Register Bark channel
    let (sc, vc) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/channels",
        Some(&token),
        &[],
        Some(serde_json::json!({
            "type": "bark",
            "name": "Test iPhone",
            "enabled": true,
            "config": {
                "server": bark_mock.uri(),
                "device_key": "secret-bark-device-key-9999",
                "level": "time_sensitive"
            }
        })),
    )
    .await;
    assert_eq!(sc, StatusCode::CREATED);
    // Secret must be redacted in response
    let ch: Channel = serde_json::from_value(vc).unwrap();
    match ch.config {
        ChannelConfig::Bark(b) => assert!(b.device_key.contains('…')),
        _ => panic!("expected bark config"),
    }

    // Create item with reminder firing in 10 minutes (10:10)
    let (si, _) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/items",
        Some(&token),
        &[],
        Some(serde_json::json!({
            "kind": "event",
            "title": "喝水",
            "schedule": {
                "type": "datetime",
                "at": "2026-12-12T10:10:00+08:00",
                "tz": "Asia/Shanghai"
            },
            "reminders": [{ "trigger": { "type": "before", "minutes": 0 } }]
        })),
    )
    .await;
    assert_eq!(si, StatusCode::CREATED);

    // Advance clock by 11 minutes and tick scheduler once
    env.clock.advance_secs(11 * 60);
    let claimed = env.state.scheduler.tick_once().await;
    assert_eq!(claimed, 1);

    // Verify notification recorded and delivered
    let (sn, vn) = json_req(
        &env.app,
        Method::GET,
        "/api/v1/notifications",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(sn, StatusCode::OK);
    let notifs: Vec<Notification> = serde_json::from_value(vn).unwrap();
    assert_eq!(notifs.len(), 1);
    assert_eq!(notifs[0].title, "喝水");
    assert_eq!(notifs[0].deliveries[0].state, DeliveryState::Sent);
}

#[tokio::test]
async fn fts_search_atomic_batch_and_restore_reminders() {
    let env = setup_test_env().await;
    let token = login_token(&env).await;

    // Create two items: one with long Chinese/English title (FTS5 trigram) and one with reminder
    let (s1, v1) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/items",
        Some(&token),
        &[],
        Some(serde_json::json!({
            "kind": "todo",
            "title": "季度复盘会议纪要",
            "notes": "Quarterly review notes",
            "tags": ["工作"],
            "schedule": { "type": "date", "date": "2026-12-12" }
        })),
    )
    .await;
    assert_eq!(s1, StatusCode::CREATED);
    let item1: Item = serde_json::from_value(v1).unwrap();

    let (s2, v2) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/items",
        Some(&token),
        &[],
        Some(serde_json::json!({
            "kind": "event",
            "title": "喝水",
            "schedule": {
                "type": "datetime",
                "at": "2026-12-12T12:00:00+08:00",
                "tz": "Asia/Shanghai"
            },
            "reminders": [{ "trigger": { "type": "before", "minutes": 0 } }]
        })),
    )
    .await;
    assert_eq!(s2, StatusCode::CREATED);
    let item2: Item = serde_json::from_value(v2).unwrap();
    assert_eq!(item2.reminders[0].state, ReminderState::Pending);

    // 1. FTS5 search (>= 3 chars)
    let (sf1, vf1) = json_req(
        &env.app,
        Method::GET,
        "/api/v1/items?view=all&q=Quarterly",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(sf1, StatusCode::OK);
    let list1: ListItemsResponse = serde_json::from_value(vf1).unwrap();
    assert_eq!(list1.items.len(), 1);
    assert_eq!(list1.items[0].id, item1.id);

    // 2. Short-query fallback (< 3 chars)
    let (sf2, vf2) = json_req(
        &env.app,
        Method::GET,
        "/api/v1/items?view=all&q=%E5%96%9D%E6%B0%B4",
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(sf2, StatusCode::OK);
    let list2: ListItemsResponse = serde_json::from_value(vf2).unwrap();
    assert_eq!(list2.items.len(), 1);
    assert_eq!(list2.items[0].id, item2.id);

    // 3. Atomic batch: if second op fails (unknown id), first op MUST roll back
    let missing_id = ItemId::new();
    let (sb, _) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/items/batch",
        Some(&token),
        &[],
        Some(serde_json::json!({
            "ops": [
                { "op": "complete", "id": item1.id },
                { "op": "complete", "id": missing_id }
            ]
        })),
    )
    .await;
    assert_eq!(sb, StatusCode::NOT_FOUND);
    let (_, check_v1) = json_req(
        &env.app,
        Method::GET,
        &format!("/api/v1/items/{}", item1.id),
        Some(&token),
        &[],
        None,
    )
    .await;
    let item1_after: Item = serde_json::from_value(check_v1).unwrap();
    assert_eq!(item1_after.status, ItemStatus::Open);

    // 4. Delete cancels reminder, restore reactivates future reminder
    let (sd, _) = json_req(
        &env.app,
        Method::DELETE,
        &format!("/api/v1/items/{}", item2.id),
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(sd, StatusCode::NO_CONTENT);

    let (sr, vr) = json_req(
        &env.app,
        Method::POST,
        &format!("/api/v1/items/{}/restore", item2.id),
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(sr, StatusCode::OK);
    let restored: Item = serde_json::from_value(vr).unwrap();
    assert!(restored.deleted_at.is_none());
    assert_eq!(restored.reminders[0].state, ReminderState::Pending);
}

#[tokio::test]
async fn session_rename_and_channel_list_redaction() {
    let env = setup_test_env().await;
    let token = login_token(&env).await;

    let (ss, vs) = json_req(&env.app, Method::GET, "/api/v1/sessions", Some(&token), &[], None).await;
    assert_eq!(ss, StatusCode::OK);
    let sessions: Vec<SessionInfo> = serde_json::from_value(vs).unwrap();
    assert_eq!(sessions.len(), 1);

    let (sr, vr) = json_req(
        &env.app,
        Method::PATCH,
        &format!("/api/v1/sessions/{}", sessions[0].id),
        Some(&token),
        &[],
        Some(serde_json::json!({ "name": "My Workstation" })),
    )
    .await;
    assert_eq!(sr, StatusCode::OK);
    let renamed: SessionInfo = serde_json::from_value(vr).unwrap();
    assert_eq!(renamed.name, "My Workstation");
    assert!(renamed.current);

    let (sc, _) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/channels",
        Some(&token),
        &[],
        Some(serde_json::json!({
            "type": "bark",
            "name": "iPhone",
            "enabled": true,
            "config": {
                "server": "https://api.day.app",
                "device_key": "super-secret-bark-key-123456",
                "level": "time_sensitive"
            }
        })),
    )
    .await;
    assert_eq!(sc, StatusCode::CREATED);

    let (sl, vl) = json_req(&env.app, Method::GET, "/api/v1/channels", Some(&token), &[], None).await;
    assert_eq!(sl, StatusCode::OK);
    let channels: Vec<Channel> = serde_json::from_value(vl).unwrap();
    assert_eq!(channels.len(), 1);
    match &channels[0].config {
        ChannelConfig::Bark(b) => {
            assert!(b.device_key.contains('…'));
            assert!(!b.device_key.contains("super-secret"));
        }
        _ => panic!("expected bark"),
    }
}

#[tokio::test]
async fn api_token_is_read_only_for_channels() {
    let env = setup_test_env().await;
    let token = login_token(&env).await;

    // Create a channel with normal session
    let (sc, vc) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/channels",
        Some(&token),
        &[],
        Some(serde_json::json!({
            "type": "bark",
            "name": "iPhone",
            "enabled": true,
            "config": {
                "server": "https://api.day.app",
                "device_key": "secret-device-key-1234",
                "level": "active"
            }
        })),
    )
    .await;
    assert_eq!(sc, StatusCode::CREATED);
    let ch: Channel = serde_json::from_value(vc).unwrap();

    // Create an API token
    let (st, vt) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/tokens",
        Some(&token),
        &[],
        Some(serde_json::json!({ "name": "Script Token" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let api_token = vt["token"].as_str().unwrap().to_string();

    // GET /channels is allowed
    let (sg, _) = json_req(&env.app, Method::GET, "/api/v1/channels", Some(&api_token), &[], None).await;
    assert_eq!(sg, StatusCode::OK);

    // POST / PATCH / DELETE / test are forbidden for API tokens
    let (sp, _) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/channels",
        Some(&api_token),
        &[],
        Some(serde_json::json!({
            "type": "desktop",
            "name": "PC",
            "enabled": true,
            "config": {}
        })),
    )
    .await;
    assert_eq!(sp, StatusCode::FORBIDDEN);

    let (su, _) = json_req(
        &env.app,
        Method::PATCH,
        &format!("/api/v1/channels/{}", ch.id),
        Some(&api_token),
        &[],
        Some(serde_json::json!({ "name": "Hacked" })),
    )
    .await;
    assert_eq!(su, StatusCode::FORBIDDEN);

    let (sd, _) = json_req(
        &env.app,
        Method::DELETE,
        &format!("/api/v1/channels/{}", ch.id),
        Some(&api_token),
        &[],
        None,
    )
    .await;
    assert_eq!(sd, StatusCode::FORBIDDEN);

    let (stest, _) = json_req(
        &env.app,
        Method::POST,
        &format!("/api/v1/channels/{}/test", ch.id),
        Some(&api_token),
        &[],
        None,
    )
    .await;
    assert_eq!(stest, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn desktop_notification_wakes_on_reconnect_and_retries_until_acked() {
    let env = setup_test_env().await;
    let token = login_token(&env).await;

    // Fetch current session id
    let (_, vs) = json_req(&env.app, Method::GET, "/api/v1/sessions", Some(&token), &[], None).await;
    let sessions: Vec<SessionInfo> = serde_json::from_value(vs).unwrap();
    let sid = sessions[0].id;

    // Register Desktop channel bound to current session
    let (sc, vc) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/channels",
        Some(&token),
        &[],
        Some(serde_json::json!({
            "type": "desktop",
            "name": "WORK-PC",
            "enabled": true,
            "config": { "platform": "windows" }
        })),
    )
    .await;
    assert_eq!(sc, StatusCode::CREATED);
    let ch: Channel = serde_json::from_value(vc).unwrap();

    // Create item with reminder at 10:10
    let (si, _) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/items",
        Some(&token),
        &[],
        Some(serde_json::json!({
            "kind": "todo",
            "title": "桌面提醒测试",
            "schedule": {
                "type": "datetime",
                "at": "2026-12-12T10:10:00+08:00",
                "tz": "Asia/Shanghai"
            },
            "reminders": [{ "trigger": { "type": "before", "minutes": 0 } }]
        })),
    )
    .await;
    assert_eq!(si, StatusCode::CREATED);

    // Fire while desktop is OFFLINE -> delivery stays Queued with attempts=0
    env.clock.advance_secs(11 * 60);
    assert_eq!(env.state.scheduler.tick_once().await, 1);

    let (_, vn0) = json_req(&env.app, Method::GET, "/api/v1/notifications", Some(&token), &[], None).await;
    let notifs0: Vec<Notification> = serde_json::from_value(vn0).unwrap();
    assert_eq!(notifs0.len(), 1);
    assert_eq!(notifs0[0].deliveries[0].state, DeliveryState::Queued);
    assert_eq!(notifs0[0].deliveries[0].attempts, 0);

    // Desktop reconnects -> wakes queued deliveries immediately without waiting 60s
    let mut rx = env.state.hub.subscribe();
    env.state.hub.mark_connected(sid);
    env.state.reminders.on_session_connected(sid).await;
    env.state.scheduler.tick_once().await;

    // SSE notification event must have been published to this session
    let ev = rx.try_recv().expect("expected SSE notification on reconnect");
    assert_eq!(ev.target_session, Some(sid));
    let notif_id = match ev.event {
        SseEvent::Notification { id, .. } => id,
        other => panic!("expected Notification SSE event, got {other:?}"),
    };

    // Un-acked push stays Queued (attempts=1) pending ack timeout
    let (_, vn1) = json_req(&env.app, Method::GET, "/api/v1/notifications", Some(&token), &[], None).await;
    let notifs1: Vec<Notification> = serde_json::from_value(vn1).unwrap();
    assert_eq!(notifs1[0].deliveries[0].state, DeliveryState::Queued);
    assert_eq!(notifs1[0].deliveries[0].attempts, 1);

    // Client acknowledges notification -> transitions to Acked
    let (sa, _) = json_req(
        &env.app,
        Method::POST,
        &format!("/api/v1/notifications/{notif_id}/ack"),
        Some(&token),
        &[],
        Some(serde_json::json!({ "channel_id": ch.id, "action": "shown" })),
    )
    .await;
    assert_eq!(sa, StatusCode::NO_CONTENT);

    let (_, vn2) = json_req(&env.app, Method::GET, "/api/v1/notifications", Some(&token), &[], None).await;
    let notifs2: Vec<Notification> = serde_json::from_value(vn2).unwrap();
    assert_eq!(notifs2[0].deliveries[0].state, DeliveryState::Acked);
}

#[tokio::test]
async fn unfinished_todo_repeats_hourly_and_stops_when_completed() {
    let env = setup_test_env().await;
    let token = login_token(&env).await;

    // Create a Todo with default reminders (on-time at 10:10)
    let (si, vi) = json_req(
        &env.app,
        Method::POST,
        "/api/v1/items",
        Some(&token),
        &[],
        Some(serde_json::json!({
            "kind": "todo",
            "title": "未完成每小时提醒",
            "schedule": {
                "type": "datetime",
                "at": "2026-12-12T10:10:00+08:00",
                "tz": "Asia/Shanghai"
            }
        })),
    )
    .await;
    assert_eq!(si, StatusCode::CREATED);
    let todo: Item = serde_json::from_value(vi).unwrap();
    assert_eq!(todo.reminders.len(), 1);
    assert_eq!(todo.reminders[0].trigger, Trigger::Before { minutes: 0 });

    // Fire initial on-time reminder at 10:11 -> schedules a 1-hour follow-up
    env.clock.advance_secs(11 * 60);
    assert_eq!(env.state.scheduler.tick_once().await, 1);

    // 30 minutes later: not due yet
    env.clock.advance_secs(30 * 60);
    assert_eq!(env.state.scheduler.tick_once().await, 0);

    // Another 31 minutes later (61 min after first fire): follow-up fires!
    env.clock.advance_secs(31 * 60);
    assert_eq!(env.state.scheduler.tick_once().await, 1);

    // Complete the todo -> cancels the newly scheduled hourly follow-up
    let (sc, _) = json_req(
        &env.app,
        Method::POST,
        &format!("/api/v1/items/{}/complete", todo.id),
        Some(&token),
        &[],
        None,
    )
    .await;
    assert_eq!(sc, StatusCode::OK);

    // Advance 2 hours: no more reminders fire
    env.clock.advance_secs(120 * 60);
    assert_eq!(env.state.scheduler.tick_once().await, 0);
}
