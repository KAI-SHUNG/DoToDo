pub mod config;
pub mod headers;
pub mod proxy;

use crate::config::HostConfig;
use crate::headers::{build_csp, compute_inline_script_hashes};
use crate::proxy::{ProxyState, proxy_api};
use axum::{
    Json, Router,
    extract::{Request, State},
    http::{HeaderName, HeaderValue, header},
    middleware::{self, Next},
    response::Response,
    routing::{any, get},
};
use std::sync::Arc;
use tower_http::{
    compression::CompressionLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

#[derive(Clone)]
struct RuntimeConfigPayload {
    api_base: String,
    app_name: String,
}

async fn get_runtime_config(State(cfg): State<Arc<RuntimeConfigPayload>>) -> Response {
    let mut resp = Json(serde_json::json!({
        "api_base": cfg.api_base,
        "app_name": cfg.app_name,
    }))
    .into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    resp
}

use axum::response::IntoResponse;

#[derive(Clone)]
struct HeaderPolicy {
    csp: HeaderValue,
}

async fn apply_headers(
    State(policy): State<Arc<HeaderPolicy>>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    let mut resp = next.run(req).await;
    let h = resp.headers_mut();

    h.insert(header::CONTENT_SECURITY_POLICY, policy.csp.clone());
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("geolocation=(), microphone=(), camera=()"),
    );

    if !h.contains_key(header::CACHE_CONTROL) {
        let cache = if path.starts_with("/api/") {
            "no-store"
        } else if path == "/"
            || path == "/index.html"
            || path == "/config.json"
            || path == "/manifest.webmanifest"
            || path == "/sw.js"
            || !path.contains('.')
        {
            "no-cache"
        } else if path.starts_with("/icons/") {
            "public, max-age=86400"
        } else {
            "public, max-age=31536000, immutable"
        };
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    }

    resp
}

pub fn build_host_app(cfg: &HostConfig) -> Router {
    let index_path = cfg.dist.join("index.html");
    let html = std::fs::read_to_string(&index_path).unwrap_or_default();
    let hashes = compute_inline_script_hashes(&html);
    let api_base = cfg.effective_api_base();
    let csp_str = build_csp(&hashes, &api_base, cfg.csp_connect_extra.as_deref());
    let policy = Arc::new(HeaderPolicy {
        csp: HeaderValue::from_str(&csp_str)
            .unwrap_or_else(|_| HeaderValue::from_static("default-src 'self'")),
    });

    let runtime_cfg = Arc::new(RuntimeConfigPayload {
        api_base,
        app_name: cfg.app_name.clone(),
    });

    let serve_dir = ServeDir::new(&cfg.dist).fallback(ServeFile::new(index_path));

    let static_router = Router::new()
        .route(
            "/config.json",
            get(get_runtime_config).with_state(runtime_cfg),
        )
        .fallback_service(serve_dir)
        .layer(CompressionLayer::new());

    let router = if let Some(upstream) = &cfg.api_proxy {
        let proxy_state = ProxyState {
            upstream: upstream.clone(),
            client: reqwest::Client::new(),
        };
        // Mount /api proxy outside CompressionLayer so SSE streams are never buffered.
        Router::new()
            .route("/api/{*path}", any(proxy_api).with_state(proxy_state))
            .merge(static_router)
    } else {
        static_router
    };

    router
        .layer(middleware::from_fn_with_state(policy, apply_headers))
        .layer(TraceLayer::new_for_http())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Method, StatusCode};
    use tower::ServiceExt;

    #[tokio::test]
    async fn serves_runtime_config_spa_fallback_and_csp() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("index.html"),
            r#"<!doctype html><html><head><script>window.__t=1;</script></head><body>ok</body></html>"#,
        )
        .unwrap();

        let cfg = HostConfig {
            bind: "127.0.0.1".into(),
            port: 8080,
            dist: tmp.path().to_path_buf(),
            api_base: "https://api.example.com/api/v1".into(),
            api_proxy: None,
            csp_connect_extra: None,
            app_name: "DoToDo".into(),
        };
        let app = build_host_app(&cfg);

        // 1. /config.json
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/config.json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.headers().get(header::CACHE_CONTROL).unwrap(), "no-cache");
        let csp = resp
            .headers()
            .get(header::CONTENT_SECURITY_POLICY)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(csp.contains("'sha256-"));
        assert!(csp.contains("https://api.example.com"));
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 64)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["api_base"], "https://api.example.com/api/v1");

        // 2. SPA fallback route (/upcoming -> index.html)
        let resp2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/upcoming")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp2.status(), StatusCode::OK);
        assert_eq!(resp2.headers().get(header::X_FRAME_OPTIONS).unwrap(), "DENY");

        // 3. /manifest.webmanifest -> no-cache and JSON manifest content
        std::fs::write(
            tmp.path().join("manifest.webmanifest"),
            r#"{"name":"DoToDo","display":"standalone"}"#,
        )
        .unwrap();
        let resp3 = app
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/manifest.webmanifest")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp3.status(), StatusCode::OK);
        assert_eq!(
            resp3.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-cache"
        );
        let manifest_bytes = axum::body::to_bytes(resp3.into_body(), 1024 * 64)
            .await
            .unwrap();
        let manifest_json: serde_json::Value = serde_json::from_slice(&manifest_bytes).unwrap();
        assert_eq!(manifest_json["display"], "standalone");
    }
}
