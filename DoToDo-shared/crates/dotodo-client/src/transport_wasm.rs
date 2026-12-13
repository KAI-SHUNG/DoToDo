use crate::{ClientError, HttpMethod, HttpRequest, HttpResponse, Transport};
use async_trait::async_trait;
use gloo_net::http::RequestBuilder;

#[derive(Debug, Clone, Default)]
pub struct WasmTransport;

#[async_trait(?Send)]
impl Transport for WasmTransport {
    async fn send(&self, req: HttpRequest) -> Result<HttpResponse, ClientError> {
        let mut builder = match req.method {
            HttpMethod::Get => RequestBuilder::new(&req.url).method(gloo_net::http::Method::GET),
            HttpMethod::Post => RequestBuilder::new(&req.url).method(gloo_net::http::Method::POST),
            HttpMethod::Patch => {
                RequestBuilder::new(&req.url).method(gloo_net::http::Method::PATCH)
            }
            HttpMethod::Delete => {
                RequestBuilder::new(&req.url).method(gloo_net::http::Method::DELETE)
            }
        };

        for (k, v) in &req.headers {
            builder = builder.header(k, v);
        }

        let built = if let Some(body) = req.body {
            builder
                .body(body)
                .map_err(|e| ClientError::Network(e.to_string()))?
        } else {
            builder
                .build()
                .map_err(|e| ClientError::Network(e.to_string()))?
        };

        let resp = built
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;
        let status = resp.status();
        let mut headers = Vec::new();
        if let Some(ra) = resp.headers().get("retry-after") {
            headers.push(("retry-after".to_string(), ra));
        }
        if let Some(etag) = resp.headers().get("etag") {
            headers.push(("etag".to_string(), etag));
        }
        let body = resp
            .binary()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;

        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}
