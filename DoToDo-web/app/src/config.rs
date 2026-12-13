use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeConfig {
    pub api_base: String,
    #[serde(default = "default_app_name")]
    pub app_name: String,
}

fn default_app_name() -> String {
    "DoToDo".to_string()
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            api_base: "/api/v1".to_string(),
            app_name: default_app_name(),
        }
    }
}

impl RuntimeConfig {
    /// Fetch `/config.json` from the web host at startup; falls back to `/api/v1`.
    pub async fn load() -> Self {
        let Ok(resp) = gloo_net::http::Request::get("/config.json").send().await else {
            return Self::default();
        };
        if !resp.ok() {
            return Self::default();
        }
        resp.json::<RuntimeConfig>().await.unwrap_or_default()
    }

    /// Base URL without the trailing `/api/v1` suffix, suitable for `DoToDoClient::new`.
    pub fn client_origin(&self) -> String {
        let trimmed = self.api_base.trim_end_matches('/');
        trimmed
            .strip_suffix("/api/v1")
            .unwrap_or(trimmed)
            .to_string()
    }
}
