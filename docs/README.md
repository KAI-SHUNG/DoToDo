# DoToDo 设计与技术方案

> 一个自托管、跨端的日程 / 待办工具：服务器统一存储与调度，网页端（含 iOS Safari / PWA）与 Windows 透明浮窗端通过**同一套 API** 交互，提醒经 iOS Bark 与电脑本地应用多端送达。

文档版本：v1.0（2026-12） · 状态：设计定稿，待实施

## 一句话目标

**一个服务、三个独立应用、一套协议**：`DoToDo-server` 提供 API 与提醒调度，`DoToDo-web` 提供网页，`DoToDo-win` 提供 Windows 浮窗；三者只通过 HTTP API 通信，共享的仅是 `DoToDo-shared` 中的协议类型、客户端 SDK 与 UI 组件。

## 文档目录

| # | 文档 | 内容 |
| --- | --- | --- |
| 00 | [需求与范围](00-requirements.md) | 需求拆解、用户场景、功能清单、非功能约束、不做什么 |
| 01 | [总体架构](01-architecture.md) | 系统拓扑、解耦原则、仓库文件树、依赖规则、技术栈选型 |
| 02 | [统一 API 规范](02-api.md) | REST 约定、鉴权、全部端点、请求/响应示例、错误码、SSE 事件 |
| 03 | [数据模型](03-data-model.md) | 领域模型、日期语义（无日期/日期/时间/区间）、提醒、SQLite 表结构 |
| 04 | [DoToDo-server](04-server.md) | 服务端分层、模块、调度器、配置、文件树 |
| 05 | [DoToDo-web](05-web.md) | 网页端页面、状态管理、凭据缓存、iOS/PWA 适配、文件树 |
| 06 | [DoToDo-win](06-win.md) | 透明置顶浮窗、快捷键、鼠标悬停唤起、托盘、本地通知、文件树 |
| 07 | [通知系统](07-notifications.md) | 提醒触发、通道抽象、Bark、桌面推送、多端投递、重试与去重 |
| 08 | [UI 设计规范](08-ui-design.md) | 继承 music-player 风格的设计令牌、组件、线框图、交互细节 |
| 09 | [鉴权与安全](09-security.md) | 纯密码鉴权流程、令牌、凭据缓存、限流、CORS/CSP、威胁模型 |
| 10 | [公共组件 DoToDo-shared](10-shared.md) | protocol / client / ui / quickadd 四个公共 crate 的职责与边界 |
| 11 | [部署与运维](11-deployment.md) | 端口规划、systemd、Caddy、Docker、备份、升级、监控 |
| 12 | [测试、里程碑与决策记录](12-testing-roadmap.md) | 测试策略、开发里程碑、ADR 决策记录、风险清单 |

## 阅读路径

- **想快速了解全貌**：00 → 01 → 08
- **实现服务端**：01 → 02 → 03 → 04 → 07 → 09 → 11
- **实现网页端**：01 → 02 → 05 → 08 → 10
- **实现 Windows 端**：01 → 02 → 06 → 07 → 08 → 10

## 核心决策速览

| 主题 | 决策 |
| --- | --- |
| 语言 | 全栈 Rust（服务端、网页前端 WASM、Windows 客户端） |
| 服务端 | `axum` + `tokio` + `sqlx`(SQLite) + `reqwest` |
| 网页端 | `Leptos`（CSR，编译为 WASM）+ `Trunk` 构建；附带一个极小的 Rust 静态托管程序 |
| Windows 端 | `Tauri 2`（WebView2）+ Leptos 前端；原生 Rust 负责窗口、快捷键、悬停检测、通知 |
| 存储 | 单文件 SQLite（WAL），零运维 |
| 鉴权 | 单一访问密码（Argon2id 哈希）→ 不透明 Bearer 令牌；浏览器 `localStorage` 缓存，Windows 凭据管理器保存 |
| 实时 | SSE（Server-Sent Events）推送“数据已变更”与“桌面通知” |
| 通知 | 服务端调度；通道抽象：`bark`（iOS）、`desktop`（Windows 客户端）、预留 `webhook` |
| 端口 | 网页 `8080`、API `8081`（对外由 Caddy 终止 TLS） |
| 解耦 | 三个应用各自独立 Cargo 工作区与 `Cargo.lock`，互不引用；只依赖 `DoToDo-shared` |
