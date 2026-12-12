# 12 · 测试策略、开发里程碑与决策记录

## 1. 测试策略

按解耦边界分层测试，所有自动测试不依赖公网：

| 层级 | 范围 | 工具与方法 |
| --- | --- | --- |
| **共享纯逻辑单测** | `dotodo-protocol`（校验、视图筛选排序、分数索引）、`dotodo-quickadd`（100+ 中英文自然语言用例） | `cargo test`（在 `DoToDo-shared` 独立运行），加 `wasm32-unknown-unknown` 编译检查 |
| **服务端领域单测** | `domain::schedule`（五种日期、跨日、夏令时、改时区）、`reminder`（`fire_at` 重算）、`quiet_hours`、`notification_text` | `cargo test --lib` |
| **服务端集成测试** | 全部 `/api/v1/*` 端点、限流、幂等、`If-Match` 412、增量同步与 410、SSE 广播、调度器（`MockClock` 快进）、Bark 通道（`wiremock` 模拟 200/400/500/超时） | `cargo test --test '*'`（临时目录 SQLite + 真实 axum Router） |
| **契约测试** | `dotodo-server openapi` 输出与 `DoToDo-shared/api/openapi.json` 一致；`dotodo-client` 反序列化服务端真实响应 | CI 强制门禁 |
| **解耦检查** | `scripts/check-decoupling.sh` 扫描全部 `Cargo.toml` 依赖图 | CI 强制门禁 |
| **前端组件 & E2E** | `dotodo-ui` 借助 `MockBackend` 做逻辑测试；`DoToDo-web` 启本地测试 server + host，验证登录、缓存恢复、创建五种日期、iOS 视口 | `wasm-bindgen-test` + Playwright/WebDriver |
| **Windows 端单测** | `overlay/state_machine.rs`（所有状态转移、dwell/collapse/busy/fullscreen）、`overlay/geometry.rs`（多屏、DPI 100%/125%/150%/200%、任务栏在左/右/下） | `cargo test`（纯 Rust，无需 GUI） |
| **Windows 真机清单** | 透明亚克力渲染、快捷键冲突提示、全屏游戏/视频屏蔽、睡眠唤醒 SSE 重连、WinRT Toast 按钮回调、安装与卸载 | `DoToDo-win/tests/README.md` 发布前逐项勾选 |

## 2. 开发里程碑

以“尽早跑通端到端闭环”为原则分四个阶段推进：

### M1 · 协议与核心服务端（第 1–2 周）

- 初始化仓库骨架、`DoToDo-shared/crates/dotodo-protocol`、`dotodo-client`、`scripts/check-decoupling`。
- 实现 `DoToDo-server`：SQLite 迁移、纯密码鉴权与会话、条目 CRUD（含五种日期）、视图查询、增量同步、SSE `changed`、OpenAPI 导出。
- **验收**：用 `curl` 与集成测试跑通登录、创建待办/日程（有日期与无日期）、完成、同步。

### M2 · 通知系统与网页端 v1（第 3–4 周）

- 服务端补齐：提醒调度器、宕机补发、静默时段、投递器重试、`BarkNotifier`、`DesktopNotifier`、通道管理 API。
- 实现 `DoToDo-shared/crates/dotodo-ui` + `dotodo-quickadd` + `tokens.css`。
- 实现 `DoToDo-web`（Leptos app + `dotodo-web-host`）：登录与凭据缓存、五视图、快速添加、详情编辑、Bark 通道配置与测试、iOS PWA 适配。
- **验收**：部署到测试服务器，iPhone Safari 添加到主屏幕，创建一条 2 分钟后提醒的日程并收到 Bark 推送，点击推送直达条目详情。

### M3 · Windows 透明浮窗客户端（第 5–6 周）

- 实现 `DoToDo-win`（Tauri 2 核心 + Leptos UI，复用 `dotodo-ui`）：
  - 登录与 Windows 凭据管理器、桌面通道自动注册、SSE + 本地快照缓存；
  - 透明无边框置顶浮窗、亚克力背景、状态机、边缘悬停热区（含全屏屏蔽与多屏 DPI）；
  - 全局快捷键（切换浮窗 / 快速添加条 / 固定）、托盘、开机自启；
  - WinRT 交互式 Toast（完成 / 稍后 10 分钟 / 点击定位条目）。
- **验收**：电脑按 `Ctrl+Alt+Space` 或鼠标靠右边缘唤起浮窗，新增待办，iPhone 网页 1 秒内同步；到点时 iPhone Bark 与 Windows Toast 同时送达，任一端点击完成另一端即时更新。

### M4 · 打磨与发布 v1.0（第 7 周）

- 安全自检（CSP、CORS、限流、日志脱敏、SSRF 检查）。
- 性能与体积优化（WASM gzip < 350KB、服务端内存 < 30MB、Win 空闲 CPU ≈ 0%）。
- 补齐 systemd / Caddy / Docker Compose 文档、GitHub Actions 自动构建发布（Linux 二进制 + Windows NSIS 安装包）。

## 3. 架构决策记录（ADR）

### ADR-01：全栈采用 Rust（Axum + Leptos + Tauri 2）

- **背景**：偏好 Rust/Go，且需要服务端、网页、Windows 透明浮窗三端，允许公有组件。
- **决策**：全栈 Rust，公共组件下沉为四个 Rust crate。
- **权衡**：编译时间较 Go 慢、WASM 首屏比原生手写 JS 稍大（约 300KB gzip）；换取跨三端 100% 类型安全共享（DTO、日期校验、快速解析、视图排序、UI 组件）、单二进制低内存部署与免 Node.js 工具链。

### ADR-02：服务端与网页端分离为两个独立进程与端口

- **背景**：需求明确要求“解耦，分为三个独立文件夹和应用，开放网页端口和 API 端口”。
- **决策**：`dotodo-server` 只服务 `/api/v1/*`（:8081），`dotodo-web-host` 只托管静态资源与 `/config.json`（:8080）。
- **权衡**：多维护一个极轻量的静态托管服务（~5MB 内存），但彻底切断服务端与网页的构建与发布耦合，网页可单独换主机、上 CDN 或改用 Nginx 托管。

### ADR-03：纯密码 → 不透明 Bearer 令牌（`localStorage` / 凭据管理器）而非 Cookie

- **背景**：网页与 API 分端口/分域，且需支持 Windows 客户端、CLI、iOS 快捷指令。
- **决策**：全端统一 `Authorization: Bearer`；网页存 `localStorage`（配合严格无 `unsafe-inline` CSP），SSE 用 60 秒一次性票据。
- **权衡**：须严格防 XSS（无第三方脚本、禁用 `inner_html`），换取跨端协议 100% 统一、天然免疫 CSRF、避开 iOS Safari 跨站 Cookie 拦截。

### ADR-04：所有提醒统一由服务端调度，多端只做通道

- **背景**：用户同时使用 iPhone（Bark）与多台 Windows 电脑。
- **决策**：服务端运行事件驱动调度器，扇出到 Bark 与在线桌面客户端（离线保留 TTL 重连补发）。
- **权衡**：Windows 离线期间无法本地离线闹铃（v1 接受此约束），换取无多端重复提醒、无时钟漂移、电脑关机时 iPhone 照常收到提醒。

### ADR-05：Windows 鼠标悬停采用 Rust 侧光标轮询 + 窗口内 CSS 动画

- **背景**：Windows 隐藏窗口与鼠标穿透窗口（`WS_EX_TRANSPARENT`）无法收到 WebView `mouseenter` 事件；逐帧移动 Win32 窗口容易掉帧。
- **决策**：后台线程 50ms 调用 `GetCursorPos` 检测边缘热区与停留时长，窗口固定在目标几何位置，滑入滑出交由前端 CSS `transform` 完成。
- **权衡**：不依赖易被安全软件拦截的全局鼠标钩子（`WH_MOUSE_LL`），CPU 开销近乎为零，动画稳定 60fps。

### ADR-06：SQLite 单文件 + WAL + 全局单调 `rev`

- **背景**：单人/小团队自托管场景，强调易部署易备份。
- **决策**：SQLite WAL 模式 + `kv.current_rev` 实现增量同步；存储层抽象为 `Store` trait。
- **权衡**：写入单并发（个人场景数千 QPS 级别绰绰有余），换取零数据库运维与单文件热备份。

## 4. 风险与缓解

| 风险 | 影响 | 缓解方案 |
| --- | --- | --- |
| Leptos WASM 体积超标导致移动端首屏偏慢 | iOS 4G 下加载慢 | 严格限制前端依赖（禁 `regex`/重时间库）、`wasm-opt -Oz` + brotli 压缩 + SW 壳缓存 + 本地快照秒开 |
| Windows WebView2 透明与亚克力在部分显卡驱动上闪烁或黑边 | 浮窗观感下降 | 关闭系统窗口阴影改用 CSS 阴影；设置中提供 `backdrop = none`（纯半透明白底）一键降级 |
| iOS Safari 后台挂起断开 SSE | 切回页面数据滞后 | 监听 `visibilitychange`/`pageshow`/`online` 立即补拉 `/sync` 并重建 SSE |
| Bark 公共服务偶尔延迟或限流 | iPhone 提醒晚到 | 指数退避重试 + 支持用户配置自建 Bark 地址 |
| 桌面端误触屏幕边缘热区 | 影响日常办公/游戏 | 默认 250ms 停留阈值 + 拖拽按下屏蔽 + 全屏自动屏蔽 + 避开屏幕角落 + 支持切换“仅快捷键”模式 |
| 三个独立仓库/工作区导致协议漂移 | 客户端与服务端不兼容 | 共享 `dotodo-protocol` + OpenAPI 契约测试 + `/api/v1/meta` 最低版本握手 |
