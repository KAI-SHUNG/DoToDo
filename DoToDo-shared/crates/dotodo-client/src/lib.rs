pub mod auth;
pub mod channels;
pub mod error;
pub mod items;
pub mod notifications;
pub mod settings;
pub mod sync;
pub mod transport;

#[cfg(feature = "native")]
pub mod transport_native;
#[cfg(feature = "wasm")]
pub mod transport_wasm;

pub use error::ClientError;
pub use transport::{HttpMethod, HttpRequest, HttpResponse, Transport};

use dotodo_protocol::{ErrorEnvelope, Item};
use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Debug, Clone)]
pub struct DoToDoClient<T: Transport> {
    base_url: String,
    token: Option<String>,
    transport: T,
}

impl<T: Transport> DoToDoClient<T> {
    /// Create a client from either an origin (`https://api.example.com`) or a versioned API base
    /// (`https://api.example.com/api/v1` or `/api/v1`).
    pub fn new(base_url: impl Into<String>, transport: T) -> Self {
        let raw = base_url.into();
        let trimmed = raw.trim().trim_end_matches('/');
        let origin = trimmed.strip_suffix("/api/v1").unwrap_or(trimmed);
        Self {
            base_url: origin.to_string(),
            token: None,
            transport,
        }
    }

    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token;
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    /// Build the full SSE stream URL for a one-time ticket (browser `EventSource`).
    pub fn events_url(&self, ticket: &str) -> String {
        let encoded = urlencoding::encode(ticket);
        self.api_url(&format!("/events?ticket={encoded}"))
    }

    /// Build the ticketless SSE stream URL for native clients authenticating via `Authorization: Bearer`.
    pub fn events_stream_url(&self) -> String {
        self.api_url("/events")
    }

    pub(crate) fn api_url(&self, path: &str) -> String {
        format!("{}/api/v1{}", self.base_url, path)
    }

    pub(crate) fn build_request(&self, method: HttpMethod, path: &str) -> HttpRequest {
        let mut req = HttpRequest::new(method, self.api_url(path));
        if let Some(token) = &self.token {
            req.headers
                .push(("Authorization".to_string(), format!("Bearer {token}")));
        }
        req
    }

    pub(crate) async fn send_json<B: Serialize, R: DeserializeOwned>(
        &self,
        mut req: HttpRequest,
        body: Option<&B>,
    ) -> Result<R, ClientError> {
        if let Some(b) = body {
            req.headers.push((
                "Content-Type".to_string(),
                "application/json; charset=utf-8".to_string(),
            ));
            req.body = Some(
                serde_json::to_vec(b).map_err(|e| ClientError::Decode(e.to_string()))?,
            );
        }
        let resp = self.transport.send(req).await?;
        parse_response(resp)
    }

    pub(crate) async fn send_no_content<B: Serialize>(
        &self,
        mut req: HttpRequest,
        body: Option<&B>,
    ) -> Result<(), ClientError> {
        if let Some(b) = body {
            req.headers.push((
                "Content-Type".to_string(),
                "application/json; charset=utf-8".to_string(),
            ));
            req.body = Some(
                serde_json::to_vec(b).map_err(|e| ClientError::Decode(e.to_string()))?,
            );
        }
        let resp = self.transport.send(req).await?;
        check_status(&resp)?;
        Ok(())
    }
}

fn check_status(resp: &HttpResponse) -> Result<(), ClientError> {
    if (200..300).contains(&resp.status) {
        return Ok(());
    }
    match resp.status {
        401 => Err(ClientError::Unauthorized),
        429 => {
            let retry_after = resp
                .header("retry-after")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(60);
            Err(ClientError::RateLimited(retry_after))
        }
        412 => {
            #[derive(serde::Deserialize)]
            struct VersionMismatchBody {
                current: Item,
            }
            if let Ok(parsed) = serde_json::from_slice::<VersionMismatchBody>(&resp.body) {
                return Err(ClientError::VersionMismatch(Box::new(parsed.current)));
            }
            if let Ok(env) = serde_json::from_slice::<ErrorEnvelope>(&resp.body) {
                return Err(ClientError::Api(env));
            }
            Err(ClientError::Network(format!(
                "HTTP 412: {}",
                String::from_utf8_lossy(&resp.body)
            )))
        }
        _ => {
            if let Ok(env) = serde_json::from_slice::<ErrorEnvelope>(&resp.body) {
                Err(ClientError::Api(env))
            } else {
                Err(ClientError::Network(format!(
                    "HTTP {}: {}",
                    resp.status,
                    String::from_utf8_lossy(&resp.body)
                )))
            }
        }
    }
}

fn parse_response<R: DeserializeOwned>(resp: HttpResponse) -> Result<R, ClientError> {
    check_status(&resp)?;
    serde_json::from_slice(&resp.body).map_err(|e| ClientError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use dotodo_protocol::{ItemId, ItemKind, ItemStatus, NewItem, PatchItem, Priority, SortKey, Timestamp};
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct MockTransport {
        last_req: Arc<Mutex<Option<HttpRequest>>>,
        response: HttpResponse,
    }

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Transport for MockTransport {
        async fn send(&self, req: HttpRequest) -> Result<HttpResponse, ClientError> {
            *self.last_req.lock().unwrap() = Some(req);
            Ok(self.response.clone())
        }
    }

    fn sample_item() -> Item {
        let now: Timestamp = "2026-12-12T10:00:00+08:00".parse().unwrap();
        Item {
            id: ItemId::new(),
            kind: ItemKind::Todo,
            title: "买牛奶".into(),
            notes: String::new(),
            status: ItemStatus::Open,
            schedule: None,
            reminders: vec![],
            priority: Priority::NONE,
            tags: vec![],
            sort_key: SortKey::from("V"),
            completed_at: None,
            deleted_at: None,
            created_at: now,
            updated_at: now,
            version: 2,
            rev: 10,
        }
    }

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        use std::task::{Context, Poll, Waker};
        let mut fut = std::pin::pin!(fut);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(val) => val,
            Poll::Pending => panic!("mock future should resolve immediately"),
        }
    }

    #[test]
    fn create_item_sends_auth_and_idempotency_headers() {
        let item = sample_item();
        let last_req = Arc::new(Mutex::new(None));
        let transport = MockTransport {
            last_req: last_req.clone(),
            response: HttpResponse {
                status: 201,
                headers: vec![],
                body: serde_json::to_vec(&item).unwrap(),
            },
        };
        let client = DoToDoClient::new("https://api.example.com/", transport).with_token("tok_123");
        let created = block_on(client.create_item(
            &NewItem {
                title: "买牛奶".into(),
                ..Default::default()
            },
            Some("idem-1"),
        ))
        .unwrap();
        assert_eq!(created.id, item.id);

        let req = last_req.lock().unwrap().clone().unwrap();
        assert_eq!(req.url, "https://api.example.com/api/v1/items");
        assert!(req.headers.iter().any(|(k, v)| k == "Authorization" && v == "Bearer tok_123"));
        assert!(req.headers.iter().any(|(k, v)| k == "Idempotency-Key" && v == "idem-1"));
    }

    #[test]
    fn maps_401_412_and_429_errors() {
        let item = sample_item();
        let t412 = MockTransport {
            last_req: Arc::new(Mutex::new(None)),
            response: HttpResponse {
                status: 412,
                headers: vec![],
                body: serde_json::to_vec(&serde_json::json!({
                    "error": { "code": "version_mismatch", "message": "conflict" },
                    "current": item
                }))
                .unwrap(),
            },
        };
        let client = DoToDoClient::new("https://api.example.com", t412);
        let err = block_on(client.patch_item(item.id, &PatchItem::default(), Some(1))).unwrap_err();
        assert!(matches!(err, ClientError::VersionMismatch(_)));

        let t429 = MockTransport {
            last_req: Arc::new(Mutex::new(None)),
            response: HttpResponse {
                status: 429,
                headers: vec![("Retry-After".into(), "30".into())],
                body: vec![],
            },
        };
        let client = DoToDoClient::new("https://api.example.com", t429);
        let err = block_on(client.session()).unwrap_err();
        assert!(matches!(err, ClientError::RateLimited(30)));
    }

    #[test]
    fn normalizes_base_url_and_builds_events_url() {
        let mk = |base: &str| {
            let t = MockTransport {
                last_req: Arc::new(Mutex::new(None)),
                response: HttpResponse {
                    status: 200,
                    headers: vec![],
                    body: vec![],
                },
            };
            DoToDoClient::new(base, t)
        };

        assert_eq!(
            mk("https://api.example.com/api/v1/").events_url("t1"),
            "https://api.example.com/api/v1/events?ticket=t1"
        );
        assert_eq!(
            mk("https://api.example.com/api/v1/").events_url("a+b&c=d"),
            "https://api.example.com/api/v1/events?ticket=a%2Bb%26c%3Dd"
        );
        assert_eq!(
            mk("https://api.example.com").events_stream_url(),
            "https://api.example.com/api/v1/events"
        );
        assert_eq!(
            mk("https://api.example.com").events_url("t2"),
            "https://api.example.com/api/v1/events?ticket=t2"
        );
        assert_eq!(mk("/api/v1").events_url("t3"), "/api/v1/events?ticket=t3");
        assert_eq!(mk("").events_url("t4"), "/api/v1/events?ticket=t4");
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "native"))]
    #[test]
    fn native_client_futures_are_send() {
        fn assert_send<T: Send>(_: &T) {}
        let client = DoToDoClient::new(
            "https://api.example.com",
            crate::transport_native::ReqwestTransport::default(),
        );
        let fut = client.sync(0, Some(100));
        assert_send(&fut);
    }
}
