# 06 · DoToDo-win 设计（Windows 透明浮窗）

`DoToDo-win` 是一个常驻托盘的 Windows 客户端：一个**透明、无边框、置顶**的浮动面板，可通过**全局快捷键**或**鼠标移到屏幕边缘悬停**唤起；同时作为一个**桌面通知通道**接收服务端推送的提醒并弹出 Windows Toast。

它与网页端完全独立，只通过 `/api/v1` 与服务端通信；与网页端共享的只有 `DoToDo-shared` 中的协议、客户端与 UI 组件。

## 1. 进程内架构

```mermaid
flowchart LR
  subgraph Core["Rust 核心（src-tauri）"]
    API["core::api<br/>dotodo-client + 令牌"]
    CRED["core::credential<br/>Windows 凭据管理器"]
    SYNC["core::sync + sse<br/>增量同步 / 事件流"]
    STORE["core::store<br/>内存条目 + rev"]
    CACHE["core::cache<br/>本地快照 SQLite"]
    OVL["overlay::controller<br/>显示状态机"]
    WATCH["overlay::watcher<br/>光标轮询线程"]
    HK["overlay::hotkeys<br/>全局快捷键"]
    TOAST["notify::toast<br/>WinRT Toast"]
    TRAY["tray"]
  end
  subgraph UI["WebView2（ui，Leptos + dotodo-ui）"]
    V1["浮窗视图"]
    V2["快速添加视图"]
    V3["设置 / 登录视图"]
  end
  SERVER[("dotodo-server")]

  UI -- "invoke 命令" --> Core
  Core -- "emit 事件" --> UI
  API <--> SERVER
  SYNC <--> SERVER
  SYNC --> STORE --> CACHE
  SYNC --> TOAST
  WATCH --> OVL
  HK --> OVL
  TRAY --> OVL
```

**职责划分**：

- **Rust 核心**拥有一切“有副作用”的能力：网络、令牌、SSE、缓存、窗口控制、光标检测、快捷键、Toast、托盘。
- **WebView 前端**只负责渲染与交互，通过 Tauri `invoke` 调用核心暴露的命令；它**不直接持有令牌、不直接访问网络**（`tauri.conf.json` 的 CSP 禁止外部 `connect-src`）。
- 前端复用 `dotodo-ui` 组件，通过实现 `dotodo_ui::Backend` trait 的 `TauriBackend`（底层是 `invoke`）获取数据——与网页端的 `HttpBackend` 对称。

## 2. 窗口清单

| 标签 | 用途 | 关键属性 |
| --- | --- | --- |
| `overlay` | 主浮窗面板 | `transparent: true`、`decorations: false`、`alwaysOnTop: true`、`skipTaskbar: true`、`shadow: false`、`resizable: false`、`focus: false`、初始 `visible: false`；默认 360 × 自适应高度（≤ 工作区 80%） |
| `quick` | 快速添加条（类似 Spotlight） | 透明、无边框、置顶、居中于光标所在屏幕上方 1/3；560×72；失焦自动隐藏 |
| `settings` | 设置 / 首次登录 | 普通带标题栏窗口，640×560，按需创建、关闭即销毁 |

## 3. 显示模式与状态机

### 3.1 三种模式（托盘菜单或设置中切换）

| 模式 | 行为 | 适合 |
| --- | --- | --- |
| **自动隐藏（默认）** | 平时完全不可见；鼠标在停靠边缘悬停或按快捷键时滑出；鼠标离开后自动收起 | 不想占屏幕 |
| **固定** | 常驻在屏幕固定位置、始终置顶，可拖动标题区调整位置；可选“空闲半透明”与“鼠标穿透” | 大屏、想随时看到今日清单 |
| **仅快捷键** | 关闭悬停热区，只能用快捷键/托盘唤起 | 边缘常被误触的用户 |

### 3.2 状态机

```mermaid
stateDiagram-v2
  [*] --> Hidden
  Hidden --> Peek: 边缘悬停 ≥ dwell（不抢焦点）
  Hidden --> Active: 快捷键 / 托盘单击（获取焦点）
  Peek --> Active: 在面板内点击
  Peek --> Hidden: 光标离开 ≥ collapse_delay
  Active --> Hidden: Esc / 快捷键 / 失焦且光标离开
  Active --> Pinned: 点击图钉
  Peek --> Pinned: 点击图钉
  Pinned --> Active: 取消图钉（光标在内）
  Pinned --> Hidden: 取消图钉（光标在外）
  Pinned --> Ghost: 空闲 + 开启鼠标穿透
  Ghost --> Pinned: Ctrl + 悬停面板 / 快捷键
```

| 状态 | 可见 | 置顶 | 鼠标穿透 | 拥有焦点 |
| --- | :---: | :---: | :---: | :---: |
| Hidden | ✗ | — | — | ✗ |
| Peek（悬停预览） | ✓ | ✓ | ✗ | ✗（`SW_SHOWNOACTIVATE`，不打断当前输入） |
| Active（激活） | ✓ | ✓ | ✗ | ✓（自动聚焦快速添加输入框） |
| Pinned（固定） | ✓ | ✓ | ✗ | 视交互 |
| Ghost（固定·穿透） | ✓（空闲透明度） | ✓ | ✓ | ✗ |

状态机实现为**纯逻辑**（`overlay/state_machine.rs`：输入事件 → 新状态 + 副作用列表），与 Win32 调用分离，便于单元测试。

## 4. 鼠标悬停唤起：实现细节

### 4.1 为什么用 Rust 侧光标轮询

隐藏或鼠标穿透的窗口**收不到任何鼠标事件**，WebView 的 `mouseenter` 无法用于“唤起”。因此由 Rust 后台线程轮询全局光标位置判断热区：

```rust
// overlay/watcher.rs（伪代码）
loop {
    let interval = if controller.needs_watch() { 50ms } else { 500ms }; // Hidden/Peek/Ghost 才需要高频
    sleep(interval);
    let p = win32::cursor_pos();                    // GetCursorPos（物理像素）
    let buttons_down = win32::any_mouse_button();   // GetAsyncKeyState(VK_LBUTTON|VK_RBUTTON)
    let ctrl = win32::key_down(VK_CONTROL);
    let fullscreen = settings.hide_on_fullscreen && win32::foreground_is_fullscreen();
    controller.on_tick(Tick { p, buttons_down, ctrl, fullscreen, now });
}
```

`GetCursorPos` 调用开销极小，50ms 轮询空闲 CPU 占用 ≈ 0%；Active/Pinned 状态降频到 500ms 只用于“离开检测”。

### 4.2 热区与判定规则

```text
              屏幕（所选显示器）
 ┌──────────────────────────────────────────┐
 │                                     ┌────┤ ← offset_y
 │                                     │面板│
 │                                     │区域│ ▌← 热区：贴边 2px 宽，
 │                                     │    │ ▌  纵向与面板同高（可选整条边）
 │                                     └────┤
 │                                          │
 └──────────────────────────────────────────┘
```

| 规则 | 默认值 | 说明 |
| --- | --- | --- |
| 停靠边 | 右 | 左 / 右 / 上 |
| 热区厚度 | 2px（物理像素按 DPI 缩放） | 光标顶到屏幕边缘即可触发 |
| 热区长度 | 面板投影范围 | 可选“整条边”；避开屏幕角落 24px，防止与系统热角冲突 |
| 停留时间 `hover_dwell_ms` | 250ms | 光标需在热区内持续停留，避免甩鼠标误触 |
| 按键屏蔽 | 鼠标键按下时不触发 | 拖拽文件/窗口经过边缘时不弹出 |
| 全屏屏蔽 | 开启 | 前台为全屏应用（游戏/视频/演示）时禁用热区：`SHQueryUserNotificationState` 返回 `QUNS_BUSY`/`QUNS_RUNNING_D3D_FULL_SCREEN`/`QUNS_PRESENTATION_MODE`，或前台窗口矩形覆盖整个显示器 |
| 收起延迟 `collapse_delay_ms` | 600ms | 光标离开“面板矩形 + 12px 容差”持续该时长才收起 |
| 忙碌保持 | — | 前端上报 `busy`（输入框有未保存文字、菜单/日期选择器展开、正在拖拽）时不自动收起 |

### 4.3 显示与动画

- **不移动窗口做动画**（窗口移动动画在 WebView2 上易掉帧）。窗口始终位于最终位置，滑入/滑出由前端 CSS 完成：`transform: translateX(16px) → 0` + `opacity 0 → 1`，180ms `cubic-bezier(.2,.8,.2,1)`；`prefers-reduced-motion` 时直接显隐。
- 展开顺序：核心 `ShowWindow(SW_SHOWNOACTIVATE)`（Peek）或 `show() + set_focus()`（Active）→ `set_ignore_cursor_events(false)` → emit `overlay://enter` → 前端播放滑入。
- 收起顺序：emit `overlay://leave` → 前端播放滑出 → 动画结束 `invoke("overlay_collapsed")` → 核心 `hide()`。

### 4.4 多显示器与 DPI

- 显示器选择：`primary`（默认）/ `cursor`（唤起时跟随光标所在屏）/ 指定显示器名。
- 全部几何计算在 `overlay/geometry.rs`（纯函数）中以**物理像素**完成：输入为显示器矩形、工作区矩形（`GetMonitorInfo.rcWork`，避开任务栏）、缩放系数、用户设置；输出为面板矩形与热区矩形。
- 监听显示器变更（分辨率、缩放、插拔）后重新计算；若所选显示器消失，回退到主显示器。
- 任务栏位于停靠边时，热区放在工作区边缘而非屏幕边缘。

## 5. 全局快捷键

使用 `tauri-plugin-global-shortcut`：

| 默认快捷键 | 动作 |
| --- | --- |
| `Ctrl+Alt+Space` | 切换浮窗（隐藏 ⇄ 激活并聚焦输入框） |
| `Ctrl+Alt+N` | 打开快速添加条，回车保存后自动消失 |
| `Ctrl+Alt+P` | 切换固定 |

面板内快捷键：`Esc` 收起、`↑/↓` 选择、`Space` 完成、`Enter` 展开编辑、`Ctrl+1/2/3` 切换“今天 / 即将 / 收件箱”。

- 设置页提供“按下组合键”录制控件；注册失败（被其他程序占用）时显示红色提示并保持旧值。
- 所有快捷键可单独禁用。

## 6. 透明与视觉

| 项 | 方案 |
| --- | --- |
| 窗口透明 | `transparent: true`，`html, body { background: transparent }` |
| 面板底色 | 浅色 `rgba(255,255,255,var(--panel-alpha))`、暗色 `rgba(24,31,42,var(--panel-alpha))`（默认 0.86–0.88）；支持跟随系统 / 浅色 / 深色三档，并同步切换系统亚克力/Mica 明暗材质（`window-vibrancy`） |
| 整体透明度 | 设置 60%–100%；固定模式下“空闲透明度”默认 55%，悬停恢复 |
| 形状 | 圆角 14px、1px 边框 `#e5e9ef`、柔和阴影（在 WebView 内绘制，窗口原生阴影关闭，避免透明区域出现灰框） |
| 风格 | 与网页同一套设计令牌（见 [08-ui-design](08-ui-design.md)），行高与间距更紧凑（行高 36px） |

## 7. 网络、令牌与同步

| 能力 | 实现 |
| --- | --- |
| 服务器地址 | 首次运行在登录窗口填写（如 `https://api.todo.example.com`），保存在本地设置 |
| 登录 | `POST /auth/login`，`device.kind = "win"`，设备名默认取计算机名 |
| 令牌保存 | `keyring` → Windows 凭据管理器（服务名 `DoToDo`，账户名为服务器源），不写入任何文件 |
| 注册桌面通道 | 登录成功后 `POST /channels { "type": "desktop", "name": "<计算机名>" }`，服务端按会话幂等返回同一通道 |
| 实时 | `reqwest-eventsource` 连接 `GET /events`（带 Authorization 头）；指数退避重连；系统从睡眠恢复或网络变化时立即重连 |
| 同步 | 收到 `changed` → `GET /sync?since=rev` → 更新内存 Store → 向前端 emit `store://delta` |
| 本地缓存 | `%LOCALAPPDATA%\DoToDo\cache.db`（rusqlite）保存条目快照与 `rev`；启动先显示缓存再同步 |
| 离线 | 只读显示缓存，顶部状态点变灰“离线”；v1 离线时禁用写入并提示，v2 引入本地写队列（outbox） |
| 401 / `session_revoked` | 删除凭据，弹出设置窗口登录页，托盘图标显示警告 |

## 8. 桌面通知

```mermaid
sequenceDiagram
  participant S as dotodo-server
  participant C as Win 核心
  participant T as Windows Toast
  S-)C: SSE notification {id, item_id, title, body, actions}
  C->>T: 显示 Toast（标题、正文、按钮：完成 / 10 分钟后）
  C->>S: POST /notifications/{id}/ack {action:"shown"}
  alt 点击“完成”
    T->>C: 激活回调 action=complete
    C->>S: POST /items/{item_id}/complete
  else 点击“10 分钟后”
    T->>C: action=snooze
    C->>S: POST /notifications/{id}/snooze {minutes:10}
  else 点击 Toast 本体
    T->>C: action=open
    C->>C: 激活浮窗并定位到该条目
  end
```

- 使用 `tauri-winrt-notification` 构建带按钮的交互式 Toast；应用通过安装包注册 AppUserModelID（`com.dotodo.win`），确保 Toast 显示正确的名称与图标、进入操作中心。
- 遵循 Windows“专注助手/勿扰”设置（由系统处理）。
- 离线期间的通知：服务端保留 `desktop_offline_ttl_hours`（默认 12h），重连后补发；超过 1 小时的旧通知合并为一条“你有 N 条错过的提醒”。
- 同一通知 ID 本地去重（最近 500 条 ID 记录在缓存库），防止重连重放导致重复弹出。

## 9. 托盘、自启与单实例

| 能力 | 实现 |
| --- | --- |
| 托盘图标 | 左键单击切换浮窗；有逾期项时图标右下角加蓝点；提示文字“DoToDo · 今天 3 项待办” |
| 托盘菜单 | 显示浮窗 / 快速添加 / ✓固定浮窗 / ✓鼠标悬停唤起 / 设置… / 打开网页版 / 退出 |
| 开机自启 | `tauri-plugin-autostart`（默认开启，可关闭） |
| 单实例 | `tauri-plugin-single-instance`：重复启动时唤起已有实例浮窗 |
| 自动更新 | `tauri-plugin-updater`（可选），更新源可配置为自建地址或 GitHub Releases |

## 10. IPC 命令与事件

### 10.1 命令（前端 → 核心）

| 命令 | 参数 | 返回 |
| --- | --- | --- |
| `auth_status` | — | `{ logged_in, server_url, device_name }` |
| `auth_login` | `{ server_url, password, device_name }` | `Result<SessionInfo>` |
| `auth_logout` | — | — |
| `store_snapshot` | `{ view }` | `{ items, rev, today, conn }` |
| `item_create` | `NewItem` | `Item` |
| `item_quick` | `{ text }` | `Item` |
| `item_update` | `{ id, patch, version }` | `Item` |
| `item_complete` / `item_reopen` / `item_delete` | `{ id }` | `Item` |
| `item_move` | `{ id, after_id?, before_id? }` | `Item` |
| `local_settings_get` / `local_settings_set` | `LocalSettings` | — |
| `hotkey_record_test` | `{ accelerator }` | `Result<()>`（尝试注册以检测冲突） |
| `overlay_set_mode` | `{ mode }` | — |
| `overlay_set_busy` | `{ busy }` | — |
| `overlay_collapsed` | — | 动画结束回调 |
| `open_web` | `{ path }` | 用默认浏览器打开 `web_base_url + path` |

### 10.2 事件（核心 → 前端）

`store://snapshot`、`store://delta`、`conn://status`、`overlay://enter`、`overlay://leave`、`overlay://focus-input`、`nav://item`、`auth://expired`。

### 10.3 权限（capabilities）

- `overlay.json` / `settings.json` 只授予本应用自定义命令与必要的 `core:window` 权限（拖动、关闭）。
- 不向 WebView 暴露 `fs`、`shell`、`http` 插件；前端 CSP：`default-src 'self'; connect-src ipc: http://ipc.localhost; script-src 'self' 'wasm-unsafe-eval'`。

## 11. 本地设置

`%APPDATA%\DoToDo\settings.toml`（不含任何密钥）：

```toml
server_url = "https://api.todo.example.com"
device_name = "WORK-PC"
theme = "system"              # system | light | dark

[overlay]
mode = "auto_hide"            # auto_hide | pinned | hotkey_only
edge = "right"                # left | right | top
monitor = "primary"           # primary | cursor | 显示器名
width = 360
max_height_ratio = 0.8
offset = 120                  # 距工作区起始边的偏移（逻辑像素）
pinned_position = [1500, 120] # 固定模式拖动后的位置
opacity = 0.92
idle_opacity = 0.55
backdrop = "acrylic"          # none | acrylic | mica
click_through_when_pinned = false
hover_zone = "panel"          # panel | full_edge
hover_dwell_ms = 250
collapse_delay_ms = 600
hide_on_fullscreen = true
default_view = "today"

[hotkeys]
toggle = "Ctrl+Alt+Space"
quick_add = "Ctrl+Alt+N"
pin = "Ctrl+Alt+P"

[notify]
toast = true
sound = true

[startup]
autostart = true
```

## 12. 文件树

```text
DoToDo-win/
├── Cargo.toml                     # 独立工作区：members = ["src-tauri", "ui"]
├── Cargo.lock
├── README.md
├── Makefile.toml                  # dev / build / bundle
│
├── src-tauri/                     # —— Rust 核心（native）——
│   ├── Cargo.toml
│   ├── build.rs                   # tauri_build::build()
│   ├── tauri.conf.json            # 应用标识 com.dotodo.win、窗口定义、CSP、打包（NSIS/MSI）
│   ├── capabilities/
│   │   ├── overlay.json
│   │   └── settings.json
│   ├── icons/                     # icon.ico、tray.ico、tray-alert.ico、各尺寸 png
│   └── src/
│       ├── main.rs                # #![windows_subsystem = "windows"]；调用 lib::run()
│       ├── lib.rs                 # Builder：插件、setup、命令注册
│       ├── state.rs               # AppState：Api、Store、LocalSettings、OverlayController
│       ├── settings.rs            # 本地设置读写与迁移
│       ├── windows.rs             # 创建 overlay / quick / settings 窗口
│       ├── tray.rs                # 托盘图标、菜单、徽标
│       ├── commands/
│       │   ├── mod.rs
│       │   ├── auth.rs
│       │   ├── items.rs
│       │   ├── settings.rs
│       │   └── overlay.rs
│       ├── core/
│       │   ├── mod.rs
│       │   ├── api.rs             # dotodo-client 封装、错误映射为前端可读信息
│       │   ├── credential.rs      # keyring 读写
│       │   ├── store.rs           # 内存条目 + rev，计算差量推给前端
│       │   ├── cache.rs           # rusqlite 快照与已展示通知 ID
│       │   ├── sync.rs            # 全量/增量同步协调
│       │   └── sse.rs             # 事件流、退避重连、睡眠唤醒检测
│       ├── overlay/
│       │   ├── mod.rs             # OverlayController：把状态机副作用落到窗口
│       │   ├── state_machine.rs   # 纯逻辑状态机（单测覆盖）
│       │   ├── geometry.rs        # 面板/热区/工作区几何（纯函数，单测覆盖）
│       │   ├── watcher.rs         # 光标轮询线程
│       │   ├── win32.rs           # GetCursorPos、ShowWindow(SW_SHOWNOACTIVATE)、全屏检测、按键状态、显示器信息
│       │   ├── effects.rs         # 亚克力/Mica、透明度
│       │   └── hotkeys.rs         # 全局快捷键注册、冲突检测
│       └── notify/
│           ├── mod.rs
│           └── toast.rs           # WinRT Toast、按钮回调、去重
│
├── ui/                            # —— WebView 前端（wasm32）——
│   ├── Cargo.toml                 # 依赖 dotodo-ui、dotodo-protocol、dotodo-quickadd
│   ├── Trunk.toml
│   ├── index.html                 # 单入口，按窗口标签渲染不同根视图
│   ├── styles/
│   │   ├── overlay.css            # 透明背景、紧凑尺寸、滑入滑出
│   │   ├── quick.css
│   │   └── settings.css
│   └── src/
│       ├── main.rs
│       ├── app.rs                 # 读取当前窗口 label → Overlay / Quick / Settings
│       ├── bridge.rs              # invoke / listen 的 wasm-bindgen 绑定
│       ├── backend.rs             # TauriBackend：实现 dotodo_ui::Backend
│       ├── motion.rs              # enter/leave 动画、busy 状态上报
│       └── views/
│           ├── overlay.rs         # 标题栏（拖动区、图钉、菜单）、快速添加、视图切换、紧凑列表、状态栏
│           ├── quick.rs           # 快速添加条
│           ├── login.rs           # 服务器地址 + 密码
│           └── settings/
│               ├── mod.rs
│               ├── general.rs     # 模式、停靠边、显示器、透明度、自启
│               ├── hotkeys.rs     # 快捷键录制
│               ├── notify.rs      # Toast 开关、测试通知
│               └── account.rs     # 服务器、设备名、退出登录
│
└── tests/
    └── README.md                  # 手动验收清单（多显示器、DPI、全屏、睡眠唤醒）
```

## 13. 打包与系统要求

- `cargo tauri build` 产出 NSIS 安装包（默认按用户安装，无需管理员）与 MSI。
- 系统要求：Windows 10 1809+ / Windows 11；WebView2 运行时（Win11 自带；Win10 由安装包内置引导程序在线安装）。
- 安装包体积目标 < 10MB；空闲内存 < 120MB；空闲 CPU ≈ 0%。
- 可选代码签名（减少 SmartScreen 警告）。
