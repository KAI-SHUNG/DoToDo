# 01 · 总体架构

## 1. 系统拓扑

```mermaid
flowchart LR
  subgraph Clients["客户端（各自独立应用）"]
    WEB["DoToDo-web 前端<br/>浏览器 / iOS Safari / PWA"]
    WIN["DoToDo-win<br/>Windows 透明浮窗"]
    SCRIPT["脚本 / iOS 快捷指令<br/>curl"]
  end

  subgraph Server["Linux 服务器"]
    CADDY["Caddy<br/>TLS 终止 :443"]
    HOST["dotodo-web-host<br/>静态网页 :8080"]
    API["dotodo-server<br/>API :8081"]
    DB[("SQLite<br/>dotodo.db")]
    SCHED["提醒调度器<br/>(server 内部任务)"]
  end

  BARK["Bark 服务<br/>api.day.app 或自建"]
  IPHONE["iPhone<br/>Bark App"]

  WEB -- "HTTPS 获取页面" --> CADDY
  CADDY --> HOST
  WEB -- "REST + SSE /api/v1" --> CADDY
  WIN -- "REST + SSE /api/v1" --> CADDY
  SCRIPT -- "REST /api/v1" --> CADDY
  CADDY --> API
  API <--> DB
  SCHED <--> DB
  SCHED -- "HTTP POST /push" --> BARK --> IPHONE
  SCHED -- "SSE notification 事件" --> WIN
```

要点：

- **网页端口与 API 端口分离**：`dotodo-web-host` 只发静态文件和一个运行时 `config.json`；`dotodo-server` 只提供 `/api/v1/*`。两个进程可单独重启、单独升级、甚至部署在不同机器。
- **服务端是唯一事实来源（Single Source of Truth）**：数据、提醒调度、通知投递全部在服务端完成；客户端是“无状态视图 + 缓存”。
- **提醒由服务端触发**，客户端不各自计时——避免多端重复提醒、关机漏提醒。Windows 端仅作为一个“通知接收通道”。

## 2. 解耦原则（硬性约束）

| # | 原则 | 落实方式 |
| --- | --- | --- |
| D1 | **应用间零代码依赖** | `DoToDo-web`、`DoToDo-server`、`DoToDo-win` 互相之间不得出现 `path = "../DoToDo-xxx"` 依赖；CI 中用脚本检查 `Cargo.toml` |
| D2 | **只通过 HTTP 协议耦合** | 唯一契约是 `/api/v1` + `DoToDo-shared/api/openapi.json`；任何客户端能做的事，`curl` 都能做 |
| D3 | **公共组件只向下依赖** | `dotodo-protocol` ← `dotodo-client` / `dotodo-ui` / `dotodo-quickadd`；shared crate 不得依赖任何应用 |
| D4 | **独立工作区与锁文件** | 每个应用一个 Cargo workspace + 自己的 `Cargo.lock`，独立 CI、独立版本号、独立发布产物 |
| D5 | **运行时配置注入** | 网页的 API 地址由 `config.json` 运行时下发，不在编译期写死；Windows 端在设置中填写服务器地址 |
| D6 | **端口与进程隔离** | 网页、API 不同进程不同端口；网页挂了不影响 API，反之网页仍可显示“无法连接服务器” |
| D7 | **协议版本化** | URL 前缀 `/api/v1`；`GET /api/v1/meta` 返回 `api_version` 与 `min_client_version`，客户端启动时校验 |
| D8 | **可替换实现** | 服务端内部以 trait 隔离存储（`Store`）、通知通道（`Notifier`）、时钟（`Clock`）；UI 组件以 `Backend` trait 隔离数据来源 |

```mermaid
flowchart TB
  subgraph Shared["DoToDo-shared（公共组件）"]
    P["dotodo-protocol<br/>DTO / 枚举 / 校验 / 错误码"]
    C["dotodo-client<br/>类型化 API 客户端"]
    U["dotodo-ui<br/>Leptos 组件 + 设计令牌"]
    Q["dotodo-quickadd<br/>快速输入解析"]
    C --> P
    U --> P
    Q --> P
  end

  S["DoToDo-server"] --> P
  S --> Q
  W["DoToDo-web"] --> C
  W --> U
  W --> Q
  N["DoToDo-win"] --> C
  N --> U
  N --> Q

  S -. "仅 HTTP" .- W
  S -. "仅 HTTP" .- N
```

> [!IMPORTANT]
> 服务端**不依赖** `dotodo-client` 与 `dotodo-ui`，只依赖 `dotodo-protocol` 与纯函数的 `dotodo-quickadd`（用于 `POST /items/quick`）。即使删掉 `DoToDo-web` 与 `DoToDo-win` 两个文件夹，服务端依然可以独立编译、测试、部署。

## 3. 仓库顶层文件树

```text
DoToDo/
├── README.md                     # 项目简介、快速开始、指向 docs/
├── LICENSE
├── .gitignore
├── .editorconfig
├── rust-toolchain.toml           # 统一 Rust 稳定版与 wasm32 target（各应用也可单独覆盖）
├── docs/                         # 本设计文档
│
├── DoToDo-shared/                # ★ 公共组件（被应用依赖，不依赖应用）
│   ├── README.md
│   ├── api/
│   │   ├── openapi.json          # 由 server 生成并提交，作为协议契约
│   │   └── CHANGELOG.md          # 协议变更记录
│   ├── crates/
│   │   ├── dotodo-protocol/      # DTO、枚举、校验、错误码（无 IO，可编译到 wasm）
│   │   ├── dotodo-client/        # 类型化 API 客户端（native + wasm）
│   │   ├── dotodo-ui/            # Leptos 组件与样式令牌（web 与 win 共用）
│   │   └── dotodo-quickadd/      # “明天 9点 开会” 解析（纯函数）
│   └── assets/
│       ├── icons/                # Lucide 线框 SVG（ISC 许可）与应用图标源文件
│       └── styles/tokens.css     # 设计令牌 CSS 变量
│
├── DoToDo-server/                # ★ 应用一：API 服务 + 提醒调度（独立 Cargo 工作区）
│   └── …                         # 详见 04-server.md
│
├── DoToDo-web/                   # ★ 应用二：网页前端 + 静态托管程序（独立 Cargo 工作区）
│   └── …                         # 详见 05-web.md
│
├── DoToDo-win/                   # ★ 应用三：Windows 浮窗客户端（独立 Cargo 工作区）
│   └── …                         # 详见 06-win.md
│
├── scripts/
│   ├── check-decoupling.ps1      # 校验应用间无 path 依赖（Windows）
│   ├── check-decoupling.sh       # 同上（Linux CI）
│   └── gen-openapi.sh            # 运行 server 导出 openapi.json 到 shared/api
│
└── .github/workflows/
    ├── shared.yml                # shared crates：fmt / clippy / test / wasm 编译检查
    ├── server.yml                # 仅 DoToDo-server/** 或 DoToDo-shared/** 变更时触发
    ├── web.yml                   # 仅 DoToDo-web/** 或 DoToDo-shared/** 变更时触发
    └── win.yml                   # windows-latest runner，构建 MSI/NSIS
```

> [!NOTE]
> 不在仓库根放 `Cargo.toml` 工作区，这是有意为之：服务端（native + tokio）、网页（wasm32）、Windows（Tauri）三者的依赖特性差异很大，放在同一工作区会导致 feature 统一（feature unification）互相污染、锁文件互相牵连。各应用通过相对路径引用 `DoToDo-shared/crates/*`。

## 4. 技术栈与选型理由

### 4.1 服务端 DoToDo-server

| 组件 | 选型 | 理由 |
| --- | --- | --- |
| 语言 | Rust（stable） | 用户首选；单二进制、低内存、无 GC 停顿，适合常驻 |
| 异步运行时 | `tokio` | 生态事实标准 |
| HTTP 框架 | `axum` + `tower-http` | 与 tokio/tower 深度整合；CORS、压缩、超时、追踪中间件现成 |
| 数据库 | SQLite（`sqlx`，WAL 模式） | 个人/小团队规模足够；单文件易备份；`sqlx` 迁移与编译期 SQL 校验 |
| 序列化 | `serde` / `serde_json` | — |
| 时间 | `jiff`（含 IANA 时区数据库） | 正确处理时区、夏令时、日期运算；比 `chrono-tz` API 更清晰 |
| 密码哈希 | `argon2`（Argon2id） | OWASP 推荐 |
| 出站 HTTP | `reqwest`（rustls） | 调用 Bark |
| 配置 | `figment`（TOML + 环境变量） | 分层覆盖 |
| CLI | `clap` | `serve` / `hash-password` / `migrate` / `backup` 子命令 |
| 日志追踪 | `tracing` + `tracing-subscriber` | 结构化日志，JSON 输出可选 |
| API 文档 | `utoipa` | 由代码生成 OpenAPI，导出到 shared 作为契约 |
| ID | UUIDv7（`uuid`） | 时间有序，适合索引与游标分页 |

### 4.2 网页端 DoToDo-web

| 组件 | 选型 | 理由 |
| --- | --- | --- |
| UI 框架 | `Leptos`（CSR 模式） | Rust 编写、细粒度响应式、产物小；可与 Windows 端共享组件 |
| 构建 | `Trunk` | 一条命令产出 `dist/`（wasm + js glue + css + 资源哈希） |
| 路由 | `leptos_router` | Hash 或 History 路由（默认 History，host 做 SPA 回退） |
| HTTP | `dotodo-client`（wasm 下基于 `fetch`） | 与 Windows 端同一套客户端 |
| 静态托管 | `dotodo-web-host`（axum + `tower-http::ServeDir`） | 独立进程监听网页端口；下发 `config.json`、安全响应头、可选 API 反代 |
| PWA | Web App Manifest + 最小 Service Worker | iOS“添加到主屏幕”、壳缓存 |

### 4.3 Windows 端 DoToDo-win

| 组件 | 选型 | 理由 |
| --- | --- | --- |
| 外壳 | `Tauri 2` | 透明/无边框/置顶窗口、托盘、全局快捷键、自启、单实例均有官方插件；安装包 < 10MB |
| 前端 | Leptos（复用 `dotodo-ui`） | 与网页一致的视觉与交互 |
| 原生能力 | `windows` crate | 光标位置轮询（悬停热区）、全屏应用检测、亚克力效果 |
| 通知 | `tauri-plugin-notification` + `tauri-winrt-notification` | 普通 Toast + 带按钮的交互式 Toast |
| 凭据 | `keyring`（Windows Credential Manager） | 令牌不落明文文件 |
| 本地缓存 | `rusqlite` 或 JSON 文件 | 离线时仍可查看最近数据 |
| 实时 | `reqwest-eventsource` | SSE 长连接，自动重连 |

### 4.4 为什么不是 Go / Python / C++

- **Go**：服务端同样合适，但网页前端与 Windows 浮窗缺少同等成熟的“同语言共享 UI”方案（Go WASM 体积大、桌面 GUI 生态弱）。全 Rust 能让协议类型、客户端、UI 组件在三端复用，最符合“公有组件”要求。
- **Python**：适合脚本，但桌面浮窗打包体积与性能不理想，类型契约难共享。
- **C++**：开发效率与内存安全成本高，无明显收益。

详见 [12-testing-roadmap.md](12-testing-roadmap.md) 中的 ADR。

## 5. 关键数据流

### 5.1 创建条目并多端同步

```mermaid
sequenceDiagram
  participant W as Win 浮窗
  participant S as dotodo-server
  participant DB as SQLite
  participant B as 网页（另一台设备）
  W->>S: POST /api/v1/items {kind:"todo", title, schedule}
  S->>DB: 事务：插入 item、reminders；rev+1
  S-->>W: 201 Created {item, rev}
  S-)B: SSE event: changed {rev}
  S-)W: SSE event: changed {rev}（自身忽略已知 rev）
  B->>S: GET /api/v1/sync?since=旧rev
  S-->>B: {changes:[item], next_rev}
```

### 5.2 提醒触发与多端投递

```mermaid
sequenceDiagram
  participant SC as 调度器
  participant DB as SQLite
  participant D as 投递器 Dispatcher
  participant BK as Bark
  participant WN as Win 客户端（SSE）
  SC->>DB: 查询 fire_at <= now 且 pending 的提醒
  SC->>DB: 生成 notification 记录，提醒标记 fired
  SC->>D: dispatch(notification)
  par 并行投递到所有启用通道
    D->>BK: POST /push（每个 Bark 设备）
    BK-->>D: 200
  and
    D->>WN: SSE event: notification
    WN->>D: POST /notifications/{id}/ack
  end
  D->>DB: 写 deliveries 结果（失败则按退避重试）
```

## 6. 版本与兼容策略

- **应用版本**：三个应用各自 SemVer，互不绑定（如 server 1.3.0、web 1.1.2、win 1.2.0）。
- **协议版本**：`api_version`（整数，当前 `1`）+ `protocol` crate 版本（SemVer）。向后兼容的新增字段只升 minor；破坏性变更走 `/api/v2` 并保留 v1 至少一个大版本周期。
- **兼容规则**：客户端忽略未知字段（`serde` 默认行为，禁止 `deny_unknown_fields` 用于响应类型）；服务端对请求体使用 `deny_unknown_fields` 以尽早暴露错误拼写。
- **握手**：客户端启动调用 `GET /api/v1/meta`，若 `client_version < min_client_version[kind]` 则提示升级。
