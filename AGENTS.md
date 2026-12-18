# AGENTS.md — DoToDo 开发与架构守则

本文档面向所有参与本仓库开发、重构与缺陷修复的 AI Agent（以及人类贡献者）。**无论改动大小（包括新增小功能、加一个字段、修一个小 Bug），都必须严格遵守以下契约与分层解耦红线，不得以“改动很小”为由抄近路击穿抽象。**

---

## 1. 动手前必读 `docs/` 与契约

在修改任何代码之前，必须先查阅 `docs/` 下对应模块的设计文档，确保实现与既定架构和协议一致：

- **必读总览**：`docs/01-architecture.md`（解耦原则 D1–D8、依赖方向）、`docs/02-api.md`（统一 API 契约）、`docs/03-data-model.md`（数据与时间语义）
- **服务端改动**：`docs/04-server.md`、`docs/07-notifications.md`、`docs/09-security.md`
- **网页端改动**：`docs/05-web.md`、`docs/08-ui-design.md`、`docs/10-shared.md`
- **Windows 端改动**：`docs/06-win.md`、`docs/07-notifications.md`、`docs/08-ui-design.md`、`docs/10-shared.md`
- **历史架构审查红线**：`docs/date-time-review.md`（记录了必须持续防范的典型反模式）

### 契约优先原则（Contract-First）

1. **唯一事实来源**：跨端 DTO、枚举、错误码、SSE 事件、校验规则全部定义在 `DoToDo-shared/crates/dotodo-protocol`，HTTP 契约以 `DoToDo-shared/api/openapi.json` 为准。
2. **契约同步**：新增或变更接口、字段、错误码或 SSE 事件时，必须按顺序同步更新：
   `dotodo-protocol` → `DoToDo-server`（及导出 `openapi.json` / 更新 `DoToDo-shared/api/CHANGELOG.md`）→ `dotodo-client` → 客户端调用方。
3. **禁止私自拼装协议**：
   - API 路径前缀 `/api/v1` 与 SSE URL 统一由 `dotodo-client` 负责拼接，客户端不得在其他模块手工拼接或剥离 `/api/v1`。
   - 响应反序列化禁止使用 `deny_unknown_fields`（保证向后兼容）；服务端请求体保留严格校验。
   - 跨端约定的深链路径（如 Bark 推送的 `/item/:id`）必须与客户端路由保持一致。

---

## 2. 跨应用与依赖方向硬性约束

严格落实 `docs/01-architecture.md` 中的 D1–D8 原则：

1. **应用间零代码依赖**：`DoToDo-server`、`DoToDo-web`、`DoToDo-win` 各自为独立 Cargo workspace 与独立 `Cargo.lock`，彼此之间**严禁**出现 `path = "../DoToDo-xxx"` 依赖。
2. **依赖单向向下**：
   - `DoToDo-shared` 只能被应用依赖，**严禁**反向依赖任何应用 crate。
   - `DoToDo-server` **严禁**依赖 `dotodo-client` 或 `dotodo-ui`（仅可依赖 `dotodo-protocol` 与 `dotodo-quickadd`）。
   - `dotodo-protocol` 与 `dotodo-quickadd` 必须保持轻量与纯函数，**严禁**引入 `regex`、`tokio`、`sqlx`。
3. **禁止死依赖与“两张皮”**：不使用的 crate 依赖必须移除；`DoToDo-shared/crates/dotodo-ui` 导出的共享组件必须真实服务于客户端，禁止在客户端另写一套平行控件把共享层架空。

---

## 3. 严禁击穿 Trait 与分层边界

**核心禁令**：添加小功能或修复 Bug 时，**严禁**为了省事而暴露底层具体类型（例如重新暴露 `HttpBackend::client()`、在 `service`/`api` 里直接塞 `SqliteStore`、或在页面组件里直接发起 HTTP 请求 / 写 `localStorage`）。必须沿既定 Trait 与分层扩展接口。

### 3.1 `DoToDo-server` 分层红线

调用方向严格单向：`api` → `service` → `domain` / `store::traits`（由 `store` 实现）。

| 层级 | 允许的职责 | 严禁越界的行为 |
| --- | --- | --- |
| `src/api/` | HTTP 参数/Header 提取、鉴权（复用 `extract.rs`）、调用 `service`、HTTP 状态码与 Header 封装、响应视图脱敏（如 `redact_channel`） | 严禁直接写 SQL、严禁调用全表扫描并在 handler 内存过滤、严禁在 handler 里写业务编排或重复调用 `hub.publish*` / `scheduler_wake` |
| `src/service/` | 业务校验（`validate_*`）、用例编排、事务协调、统一事件广播（`EventHub`）、调度器唤醒、`SecretBox` 加解密 | 严禁依赖 `SqliteStore` 具体类型（必须通过 `store::traits` 中的窄 Repository trait 交互），严禁混入 `axum` HTTP 类型 |
| `src/store/` | 纯粹的 SQLite 查询、事务原语与行映射（`mapping.rs`），实现 `store::traits` | 严禁引入 `SecretBox`、脱敏逻辑、`validate_*`、通知文案拼装（`build_notification_text`）、静默时段业务计算（`next_allowed_delivery_time`）；单条查询禁止查全表再 `.find()`，列表关联查询禁止引入 N+1 |
| `src/domain/` | 无 I/O 的纯业务规则（提醒触发时间、静默时段、通知文案） | 严禁引入数据库表列结构（表映射归 `store/mapping.rs`）、网络或存储依赖 |
| `src/scheduler/` & `src/notify/` | 提醒调度循环、通知通道抽象（`Notifier` trait）与投递重试 | 严禁直接耦合 `SqliteStore`，必须通过 `Service` / Repository trait、`Clock` trait 与 `Notifier` trait 协作 |

### 3.2 `DoToDo-web/app` 分层红线

调用方向严格单向：`pages` → `components` / `dotodo-ui` / `forms` / `view_model` / `services` → `backend`（Trait 实现）→ `dotodo-client`。

| 层级 | 允许的职责 | 严禁越界的行为 |
| --- | --- | --- |
| `src/pages/` | 薄页面组装与用户意图分发，通过 Context 消费 `AppStore` 与 `WebServices`；**单文件严格控制在 250 行以内** | 严禁出现 `dotodo_client`、`.client()`、具体 `HttpBackend` 类型、`web_sys::TouchEvent`、`scroll_top`、`jiff::` 时间计算、手写内联业务 `<svg>`、直接调用 `store.save_snapshot()` 或 `local_storage` |
| `src/services/` | 用例协调、输入规范化、调用 Gateway/`Backend` trait、维护本地 `AppStore` 状态一致性（如软删除语义） | 严禁依赖 `dotodo_client::ClientError` 或具体传输实现（错误统一映射为应用级错误 / `UiError`） |
| `src/backend.rs` | 唯一适配 `DoToDoClient<WasmTransport>` 并实现各领域 Gateway / `Backend` trait 的基础设施层 | **严禁**向外暴露 `pub fn client(...)` 穿透抽象 |
| `src/forms/` & `src/view_model.rs` | 脱离 UI 框架的纯表单状态转换、校验、视图分组与计数计算（必须可独立单元测试） | 严禁引入 Leptos 视图渲染、网络请求或 DOM 操作 |
| `src/components/` & `dotodo-ui` | 通用可复用 UI 控件优先沉淀到 `dotodo-ui`；Web 专属交互壳（如 `SwipeToDeleteRow`、`NavShell`、`ScheduleSection`）放 `src/components/` | 严禁在通用手势/基础控件里耦合业务 API 请求或 `AppStore` |
| 基础设施单一出口 | 浏览器 Storage 统一走 `src/storage.rs`；SSE 生命周期（含重连与登出清理）统一走 `src/sync.rs`（`SyncController`）；路由统一走 `src/router.rs` | 严禁在页面或业务模块中零散读写 `local_storage` / `session_storage` 或裸创建 `EventSource` 且丢弃句柄 |

### 3.3 `DoToDo-web/host` 分层红线

- 仅负责静态资源托管、运行时 `/config.json` 注入、安全响应头/CSP 计算与可选 `/api/*` 反向代理。
- 严禁混入任何待办业务逻辑或依赖 `DoToDo-server`。

---

## 4. 样式与资源规范

- 设计令牌定义在 `DoToDo-shared/assets/styles/tokens.css`，共享组件样式定义在 `DoToDo-shared/assets/styles/components.css`。
- Web 私有样式按职责拆分在 `DoToDo-web/app/styles/`（`layout.css`、`swipe.css`、`pages.css` 等），禁止重新堆成单一大杂烩 CSS 文件，避免与 `components.css` 重复定义冲突样式。
- 图标统一收口到 `DoToDo-shared/crates/dotodo-ui/src/icons.rs`，禁止在页面文件中散落手写 `<svg>`。

---

## 5. 提交前的强制自检清单

每次完成开发或修复后，必须执行以下检查：

1. **依赖解耦检查**：运行 `./scripts/check-decoupling.sh`（或在 Windows 下校验各 `Cargo.toml` 依赖方向），确保无违规跨应用依赖。
2. **分层边界静态自检**：
   - `DoToDo-web/app/src/pages/` 中不存在 `dotodo_client`、`.client(`、`TouchEvent`、`scroll_top`、`jiff::`、`save_snapshot`。
   - `DoToDo-server/src/store/` 中不存在 `SecretBox`、`redact_secret`、`build_notification_text`、`next_allowed_delivery_time`、`validate_`。
   - `DoToDo-server/src/api/`、`src/service/`、`src/scheduler/`、`src/notify/` 中不存在 `SqliteStore`。
   - `DoToDo-server/src/api/` 中不存在 `hub.publish`、`scheduler_wake`、全表内存过滤。
3. **体量与测试**：
   - 新增或修改的页面文件不超过 250 行；新增纯逻辑（`domain`、`forms`、`view_model`、`services` 工具函数）补充单元测试。
   - 分别运行受影响工作区的测试与检查：
     - `cargo test --manifest-path DoToDo-shared/Cargo.toml`
     - `cargo test --manifest-path DoToDo-server/Cargo.toml`
     - `cargo test --manifest-path DoToDo-web/Cargo.toml`
     - 涉及前端代码时确认 WASM 目标编译通过（`cargo check --target wasm32-unknown-unknown --manifest-path DoToDo-web/app/Cargo.toml` 或 `trunk build`）。
4. **文档同步**：若改动涉及协议、数据模型、模块职责或部署配置，同步更新 `docs/` 对应文档与 `DoToDo-shared/api/openapi.json`。
