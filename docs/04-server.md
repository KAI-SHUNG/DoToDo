# 04 · DoToDo-server 设计

`dotodo-server` 是一个单二进制 Rust 程序：监听 API 端口、持有 SQLite、运行提醒调度器与通知投递器。它**不提供网页**，也不依赖网页或 Windows 端的任何代码。

## 1. 分层架构

```mermaid
flowchart TB
  subgraph HTTP["api/ 接口层（axum）"]
    R["路由 + 提取器<br/>鉴权 / JSON 校验 / 错误映射"]
  end
  subgraph APP["service/ 用例层"]
    IS["ItemService"]
    AS["AuthService"]
    CS["ChannelService"]
    SS["SyncService"]
    STS["SettingsService"]
  end
  subgraph DOMAIN["domain/ 领域层（纯函数，无 IO）"]
    SCH["schedule：日期/逾期/分组"]
    REM["reminder：fire_at 计算"]
    VAL["校验（复用 dotodo-protocol）"]
  end
  subgraph INFRA["基础设施"]
    ST["store/ 存储<br/>trait Store + SqliteStore"]
    EV["events/ EventHub<br/>tokio broadcast"]
    SC["scheduler/ 提醒调度"]
    NT["notify/ 投递器<br/>trait Notifier: Bark / Desktop / Webhook"]
    SEC["security/ 密码 / 令牌 / 限流 / 加密"]
    CLK["clock/ trait Clock（测试可控）"]
  end

  R --> APP
  APP --> DOMAIN
  APP --> ST
  APP --> EV
  APP --> SEC
  SC --> ST
  SC --> DOMAIN
  SC --> NT
  NT --> EV
  SC --> CLK
  APP --> CLK
```

依赖方向：`api → service → (domain, store trait, events, security)`；`domain` 不依赖任何其他模块。`store` 只暴露 trait，SQLite 实现可替换（例如未来换 PostgreSQL）。

## 2. 文件树

```text
DoToDo-server/
├── Cargo.toml                     # 独立工作区（[workspace] 仅含本 crate）
├── Cargo.lock
├── README.md                      # 构建、运行、配置速查
├── build.rs                       # 注入 git commit / 构建时间到版本信息
├── config/
│   └── dotodo-server.example.toml # 配置示例（含全部字段与注释）
├── migrations/
│   ├── 0001_init.sql              # 见 03-data-model §5
│   └── 0002_fts.sql               # FTS5 虚表与触发器
├── src/
│   ├── main.rs                    # 入口：解析 CLI → 分发子命令
│   ├── cli.rs                     # clap 定义：serve / hash-password / migrate / backup / openapi / check-config
│   ├── lib.rs                     # 对外暴露 build_app() 供集成测试
│   ├── config.rs                  # Config 结构、figment 分层加载（文件 → 环境变量 DOTODO_*）
│   ├── state.rs                   # AppState：Store、EventHub、Clock、Settings 缓存、Dispatcher 句柄
│   ├── app.rs                     # 组装 Router 与中间件栈
│   ├── error.rs                   # AppError ↔ protocol::ErrorCode ↔ HTTP 状态码
│   ├── shutdown.rs                # 优雅停机（SIGTERM/Ctrl-C → 停止接收 → 等待任务 → 关闭 DB）
│   │
│   ├── api/                       # —— 接口层：只做协议转换，不写业务 ——
│   │   ├── mod.rs                 # 路由表 /api/v1/*
│   │   ├── extract.rs             # AuthSession 提取器、ValidatedJson<T>、IfMatch、IdempotencyKey
│   │   ├── system.rs              # /healthz /readyz /meta /openapi.json
│   │   ├── auth.rs                # /auth/login /auth/session /auth/logout
│   │   ├── sessions.rs            # /sessions /tokens
│   │   ├── items.rs               # /items CRUD 与动作、/items/quick、/items/batch
│   │   ├── sync.rs                # /sync
│   │   ├── events.rs              # /events/ticket、/events（SSE）
│   │   ├── notifications.rs       # /notifications、ack、snooze
│   │   ├── channels.rs            # /channels、test
│   │   ├── settings.rs            # /settings
│   │   └── openapi.rs             # utoipa 文档聚合
│   │
│   ├── service/                   # —— 用例层：事务边界、业务编排 ——
│   │   ├── mod.rs
│   │   ├── item_service.rs        # 创建/更新/完成/删除/移动/批量；维护提醒与 rev；发 changed 事件
│   │   ├── quick_service.rs       # 调用 dotodo-quickadd 解析后转交 item_service
│   │   ├── auth_service.rs        # 登录、令牌签发、校验、滑动续期、吊销
│   │   ├── sync_service.rs        # 增量同步与墓碑
│   │   ├── channel_service.rs     # 通道 CRUD、脱敏、测试发送、desktop 通道自动绑定
│   │   ├── notification_service.rs# 回执、稍后提醒、历史查询
│   │   └── settings_service.rs    # 设置读写；变更时触发提醒重算
│   │
│   ├── domain/                    # —— 领域层：纯函数，100% 单元测试 ——
│   │   ├── mod.rs
│   │   ├── schedule.rs            # Schedule ↔ 存储列展开；归属日期；逾期判断；视图过滤谓词
│   │   ├── reminder.rs            # fire_at 计算、状态迁移规则
│   │   ├── views.rs               # today/upcoming/inbox/... 的排序与分组规则
│   │   ├── notification_text.rs   # 通知标题/正文生成（“14:00–15:00 · 1 小时后开始”）
│   │   └── quiet_hours.rs         # 静默时段判断与延后时刻计算
│   │
│   ├── store/                     # —— 存储层 ——
│   │   ├── mod.rs                 # trait Store（及子 trait ItemRepo、SessionRepo…）
│   │   ├── models.rs              # 数据库行结构 ↔ protocol 类型转换
│   │   └── sqlite/
│   │       ├── mod.rs             # 连接池、PRAGMA、迁移、事务封装 with_tx()
│   │       ├── items.rs
│   │       ├── reminders.rs
│   │       ├── sessions.rs
│   │       ├── channels.rs
│   │       ├── notifications.rs
│   │       ├── settings.rs
│   │       ├── idempotency.rs
│   │       └── maintenance.rs     # 清理、墓碑、VACUUM、在线备份
│   │
│   ├── events/
│   │   ├── mod.rs
│   │   ├── hub.rs                 # EventHub：broadcast::Sender<ServerEvent>；按会话订阅
│   │   └── tickets.rs             # SSE 一次性票据（内存，60s TTL）
│   │
│   ├── scheduler/
│   │   ├── mod.rs                 # 调度主循环（见 §5）
│   │   └── recovery.rs            # 启动时处理宕机期间错过的提醒
│   │
│   ├── notify/
│   │   ├── mod.rs                 # trait Notifier；NotifierRegistry
│   │   ├── dispatcher.rs          # 扇出、重试队列、退避、静默时段延后
│   │   ├── bark.rs                # Bark 客户端（含可选 AES 加密）
│   │   ├── desktop.rs             # 通过 EventHub 推送给绑定会话；等待 ack
│   │   └── webhook.rs             # 预留：HMAC 签名 POST
│   │
│   ├── security/
│   │   ├── mod.rs
│   │   ├── password.rs            # Argon2id 校验、hash-password 子命令
│   │   ├── token.rs               # 令牌生成（32 字节随机）、前缀、SHA-256 哈希
│   │   ├── rate_limit.rs          # 登录失败限流（IP）、令牌桶（会话）
│   │   ├── secretbox.rs           # 通道敏感配置加密（XChaCha20-Poly1305）
│   │   └── client_ip.rs           # 可信代理下解析 X-Forwarded-For
│   │
│   ├── clock.rs                   # trait Clock { now() }；SystemClock / 测试用 MockClock
│   └── telemetry.rs               # tracing 初始化、请求 ID、可选 Prometheus 指标
│
├── tests/                         # 集成测试（启动内存/临时文件 SQLite + 真实路由）
│   ├── common/mod.rs              # TestApp 构造、登录助手、MockClock、MockNotifier
│   ├── auth.rs
│   ├── items.rs
│   ├── schedule_semantics.rs      # 五种日期形态、时区变更、逾期
│   ├── reminders.rs               # fire_at、补发、静默时段
│   ├── sync.rs
│   ├── sse.rs
│   ├── channels_bark.rs           # 使用 wiremock 模拟 Bark
│   └── contract_openapi.rs        # 生成的 OpenAPI 与 shared/api/openapi.json 一致
│
└── deploy/
    ├── dotodo-server.service      # systemd 单元
    ├── Dockerfile                 # 多阶段构建，distroless/static 运行镜像
    └── logrotate.conf             # 若输出到文件
```

`Cargo.toml` 关键依赖：

```toml
[package]
name = "dotodo-server"
version = "1.0.0"
edition = "2024"

[workspace]   # 独立工作区

[dependencies]
dotodo-protocol = { path = "../DoToDo-shared/crates/dotodo-protocol" }
dotodo-quickadd = { path = "../DoToDo-shared/crates/dotodo-quickadd" }
tokio        = { version = "1", features = ["full"] }
axum         = { version = "0.8", features = ["macros"] }
tower-http   = { version = "0.6", features = ["cors", "compression-full", "trace", "timeout", "limit", "request-id"] }
sqlx         = { version = "0.8", features = ["runtime-tokio", "sqlite", "migrate", "macros"] }
reqwest      = { version = "0.12", default-features = false, features = ["json", "rustls-tls"] }
serde        = { version = "1", features = ["derive"] }
serde_json   = "1"
jiff         = { version = "0.2", features = ["tz-system", "tzdb-bundle-always"] }
uuid         = { version = "1", features = ["v7", "serde"] }
argon2       = "0.5"
sha2         = "0.10"
rand         = "0.9"
chacha20poly1305 = "0.10"
figment      = { version = "0.10", features = ["toml", "env"] }
clap         = { version = "4", features = ["derive", "env"] }
tracing      = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }
utoipa       = { version = "5", features = ["axum_extras", "uuid"] }
thiserror    = "2"
futures      = "0.3"

[dev-dependencies]
wiremock = "0.6"
axum-test = "17"
```

> [!NOTE]
> 版本号为撰写时的参考主版本，实施时以当时稳定版为准，并固定在 `Cargo.lock` 中。

## 3. 配置

### 3.1 加载优先级

`内置默认值` < `配置文件（--config 或 /etc/dotodo/server.toml）` < `环境变量 DOTODO_*` < `命令行参数`。

### 3.2 `dotodo-server.example.toml`

```toml
[server]
bind = "127.0.0.1"          # 前置 Caddy 时只监听本机；直接暴露时用 0.0.0.0
port = 8081                 # API 端口
# 受信任的反向代理地址，只有来自这些地址的 X-Forwarded-For 才被采信（限流按真实 IP）
trusted_proxies = ["127.0.0.1/32", "::1/128"]
request_timeout_secs = 30
max_body_bytes = 262144

[cors]
# 允许调用 API 的网页来源（DoToDo-web 的对外地址）。Tauri 客户端不受 CORS 限制，无需列入
allowed_origins = ["https://todo.example.com"]

[auth]
# 用 `dotodo-server hash-password` 生成；也可用环境变量 DOTODO_AUTH__PASSWORD_HASH
password_hash = "$argon2id$v=19$m=19456,t=2,p=1$…$…"
session_ttl_days = 90       # 网页/客户端会话有效期（滑动续期）
login_max_failures = 10     # 每 IP 窗口内最大失败次数
login_window_secs = 300

[storage]
data_dir = "/var/lib/dotodo"   # dotodo.db、secret.key、backups/ 所在目录
backup_keep = 14               # 每日自动备份保留份数

[scheduler]
missed_grace_minutes = 60   # 服务宕机恢复后，补发多久以内错过的提醒
tick_max_secs = 60          # 调度循环最长休眠（防时钟跳变）

[notify]
retry_max_attempts = 5
retry_base_secs = 10        # 退避：10s, 30s, 90s, 270s, 810s（×3）
desktop_ack_timeout_secs = 30
desktop_offline_ttl_hours = 12  # 桌面端离线期间的通知保留多久，重连后补发

[notify.bark]
default_server = "https://api.day.app"
timeout_secs = 10

[log]
level = "info"              # 可用 RUST_LOG 覆盖
format = "text"             # text | json
```

### 3.3 CLI

```text
dotodo-server serve        [--config PATH] [--port N] [--bind ADDR] [--no-migrate]
dotodo-server hash-password             # 交互式输入两次密码，输出 Argon2id 哈希
dotodo-server migrate      [--config PATH]
dotodo-server backup       [--config PATH] [--out FILE]   # SQLite 在线备份 API，服务运行中可用
dotodo-server openapi      [--out FILE]                   # 导出 OpenAPI，供 shared/api 使用
dotodo-server check-config [--config PATH]                # 校验配置并打印生效值（敏感字段打码）
dotodo-server rotate-password           # 写入新哈希提示 + password_epoch+1，使所有旧会话失效
```

## 4. HTTP 中间件栈

由外到内：

| 顺序 | 中间件 | 作用 |
| --- | --- | --- |
| 1 | `SetRequestId` / `PropagateRequestId` | 为每个请求生成 ULID，写入日志与错误体 `request_id` |
| 2 | `TraceLayer` | 结构化访问日志（方法、路径模板、状态、耗时；**不记录** Authorization 与 query 中的 ticket） |
| 3 | `CorsLayer` | 白名单来源；预检缓存 `max-age=600` |
| 4 | `CompressionLayer` | gzip/br（SSE 路由排除） |
| 5 | `TimeoutLayer` | 30s（SSE 路由排除） |
| 6 | `RequestBodyLimitLayer` | 256KB |
| 7 | 安全头 | `X-Content-Type-Options: nosniff`、`Cache-Control: no-store`（API 响应） |
| 8 | `AuthSession` 提取器 | 按路由按需鉴权（不是全局中间件，便于公开端点） |
| 9 | 会话令牌桶 | 600 req/min/session |

## 5. 提醒调度器

### 5.1 设计目标

- 精确：到点 5 秒内触发；不轮询数据库（不做每秒扫描）。
- 可靠：重启后能补发；同一提醒绝不重复通知（数据库唯一约束兜底）。
- 可测：时间通过 `Clock` 注入，测试中用 `tokio::time::pause()` 快进。

### 5.2 主循环

```rust
// scheduler/mod.rs（伪代码）
loop {
    let now = clock.now();
    // 1. 取出所有到期提醒（单事务：pending → fired，并插入 notifications，reminder_id 唯一）
    let fired = store.claim_due_reminders(now, LIMIT_100).await?;
    for n in fired { dispatcher.enqueue(n); }

    // 2. 计算下一次唤醒时刻
    let next = store.next_fire_at().await?;                 // MIN(fire_at) WHERE state='pending'
    let sleep_until = next.map_or(now + tick_max, |t| t.min(now + tick_max));

    // 3. 休眠，直到：到点 / 提醒集合变化（Notify）/ 停机信号
    tokio::select! {
        _ = clock.sleep_until(sleep_until) => {},
        _ = reminders_changed.notified() => {},             // ItemService 写入提醒后调用 notify_one()
        _ = shutdown.cancelled() => break,
    }
}
```

- `tick_max`（默认 60s）兜底系统时钟跳变（NTP 校时、休眠唤醒）。
- `claim_due_reminders` 用 `UPDATE … SET state='fired' WHERE state='pending' AND fire_at <= ? RETURNING …` 原子认领；`notifications.reminder_id UNIQUE` 双重保险。

### 5.3 启动恢复（`recovery.rs`）

服务启动时，对 `fire_at < now` 仍为 `pending` 的提醒：

- `now - fire_at <= missed_grace_minutes` → 正常触发，通知正文追加“（延迟送达）”。
- 超出宽限 → 标记 `missed`，不打扰用户；网页“通知记录”中可见。

### 5.4 投递器（Dispatcher）

详见 [07-notifications](07-notifications.md)。要点：

- 每条通知 × 每个启用通道 → 一条 `deliveries` 记录（`UNIQUE(notification_id, channel_id)` 防重）。
- 独立 tokio 任务池并发投递（并发上限 8），失败按指数退避重试，最多 5 次。
- 投递器同样有恢复逻辑：启动时把 `queued` 且 `next_attempt_at <= now` 的投递重新入队。

## 6. EventHub 与 SSE

```rust
pub enum ServerEvent {
    Changed { rev: u64, item_ids: Vec<ItemId>, origin_session: Option<SessionId> },
    Notification { session_id: SessionId, payload: NotificationPayload }, // 定向
    SettingsChanged,
    SessionRevoked { session_id: SessionId },
}
```

- `tokio::sync::broadcast`（容量 1024）。每个 SSE 连接订阅后按 `session_id` 过滤定向事件。
- 订阅者落后导致 `Lagged` 时，向该连接发送一条 `changed{rev: 最新}`，让客户端走增量同步自愈。
- 每个 SSE 连接：首条 `hello`；每 25 秒 `: ping`；连接注册到 `DesktopPresence`（记录哪些 desktop 通道在线，供投递器判断）。

## 7. 后台任务一览

| 任务 | 周期 | 内容 |
| --- | --- | --- |
| scheduler | 事件驱动 | 提醒触发 |
| dispatcher | 事件驱动 + 退避 | 通知投递与重试 |
| maintenance | 每日 04:00（用户时区） | 清理软删除→墓碑、过期墓碑、旧通知、幂等键、过期会话；`PRAGMA optimize` |
| backup | 每日 04:10 | SQLite 在线备份到 `data_dir/backups/`，保留 N 份 |
| ticket_gc | 每 60 秒 | 清理过期 SSE 票据与限流桶 |

所有后台任务共享一个 `CancellationToken`，停机时有序退出（最长等待 10 秒）。

## 8. 错误处理与日志

- `service` 返回 `AppError`（`thiserror`），`api` 层统一 `IntoResponse` 转为 [02-api §1.1](02-api.md) 的错误格式；500 错误只在日志中记录详细原因，响应体不泄露内部信息。
- 日志字段：`request_id`、`session_id`（前 8 位）、`route`、`status`、`latency_ms`。密码、令牌、Bark device_key 永不进入日志（`Secret<T>` 包装类型，`Debug` 输出 `***`）。

## 9. 性能预算

| 场景 | 预期 |
| --- | --- |
| 1 万条目，`GET /items?view=today` | < 10ms（索引命中 `idx_items_dates`） |
| 写操作（含 rev + 提醒维护） | < 5ms |
| 空闲内存 | ~15MB |
| 并发 SSE 连接 | 数百级无压力（个人场景通常 < 10） |
