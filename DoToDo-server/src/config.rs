use figment::{
    Figment,
    providers::{Env, Format, Serialized, Toml},
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub cors: CorsConfig,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default)]
    pub scheduler: SchedulerConfig,
    #[serde(default)]
    pub notify: NotifyConfig,
    #[serde(default)]
    pub log: LogConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server: ServerConfig::default(),
            cors: CorsConfig::default(),
            auth: AuthConfig::default(),
            storage: StorageConfig::default(),
            scheduler: SchedulerConfig::default(),
            notify: NotifyConfig::default(),
            log: LogConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    pub bind: String,
    pub port: u16,
    pub trusted_proxies: Vec<String>,
    pub request_timeout_secs: u64,
    pub max_body_bytes: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1".to_string(),
            port: 8081,
            trusted_proxies: vec!["127.0.0.1".to_string(), "::1".to_string()],
            request_timeout_secs: 30,
            max_body_bytes: 262_144,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorsConfig {
    pub allowed_origins: Vec<String>,
}

impl Default for CorsConfig {
    fn default() -> Self {
        Self {
            allowed_origins: vec![
                "http://127.0.0.1:8080".to_string(),
                "http://localhost:8080".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthConfig {
    pub password_hash: String,
    pub session_ttl_days: i64,
    pub login_max_failures: u32,
    pub login_window_secs: u64,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            password_hash: String::new(),
            session_ttl_days: 90,
            login_max_failures: 10,
            login_window_secs: 300,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub data_dir: PathBuf,
    pub backup_keep: usize,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            data_dir: PathBuf::from("./data"),
            backup_keep: 14,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulerConfig {
    pub missed_grace_minutes: i64,
    pub tick_max_secs: u64,
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            missed_grace_minutes: 60,
            tick_max_secs: 60,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotifyConfig {
    pub retry_max_attempts: u32,
    pub retry_base_secs: u64,
    pub desktop_ack_timeout_secs: u64,
    pub desktop_offline_ttl_hours: i64,
    #[serde(default)]
    pub bark: BarkNotifyConfig,
    #[serde(default)]
    pub webhook: WebhookNotifyConfig,
}

impl Default for NotifyConfig {
    fn default() -> Self {
        Self {
            retry_max_attempts: 5,
            retry_base_secs: 10,
            desktop_ack_timeout_secs: 30,
            desktop_offline_ttl_hours: 12,
            bark: BarkNotifyConfig::default(),
            webhook: WebhookNotifyConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BarkNotifyConfig {
    pub default_server: String,
    pub timeout_secs: u64,
}

impl Default for BarkNotifyConfig {
    fn default() -> Self {
        Self {
            default_server: "https://api.day.app".to_string(),
            timeout_secs: 10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookNotifyConfig {
    pub timeout_secs: u64,
}

impl Default for WebhookNotifyConfig {
    fn default() -> Self {
        Self { timeout_secs: 10 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogConfig {
    pub level: String,
    pub format: String,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: "info".to_string(),
            format: "text".to_string(),
        }
    }
}

impl Config {
    pub fn load(config_path: Option<&Path>) -> Result<Self, figment::Error> {
        let mut figment = Figment::from(Serialized::defaults(Config::default()));
        if let Some(path) = config_path {
            figment = figment.merge(Toml::file(path));
        }
        figment = figment.merge(Env::prefixed("DOTODO_").split("__"));
        figment.extract()
    }

    pub fn db_path(&self) -> PathBuf {
        self.storage.data_dir.join("dotodo.db")
    }

    pub fn secret_key_path(&self) -> PathBuf {
        self.storage.data_dir.join("secret.key")
    }

    pub fn redacted_summary(&self) -> serde_json::Value {
        serde_json::json!({
            "server": self.server,
            "cors": self.cors,
            "auth": {
                "password_hash": if self.auth.password_hash.is_empty() { "<MISSING>" } else { "<REDACTED>" },
                "session_ttl_days": self.auth.session_ttl_days,
                "login_max_failures": self.auth.login_max_failures,
                "login_window_secs": self.auth.login_window_secs,
            },
            "storage": self.storage,
            "scheduler": self.scheduler,
            "notify": self.notify,
            "log": self.log,
        })
    }
}
