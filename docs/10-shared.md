# 10 · 公共组件 `DoToDo-shared`

`DoToDo-shared` 是唯一允许被三个应用共同引用的目录。它的存在是为了**“消除重复定义，同时守住解耦边界”**：只放协议契约、纯计算逻辑、无状态客户端与纯展示/受控 UI 组件，**绝不包含**服务端数据库代码、Web 浏览器存储逻辑或 Windows 系统调用。

## 1. 依赖规则与约束

| 规则 | 说明 |
| --- | --- |
| **单向依赖** | 应用 → `DoToDo-shared`；`DoToDo-shared` 永远不得引用 `DoToDo-server` / `DoToDo-web` / `DoToDo-win` |
| **最小暴露** | `DoToDo-server` 只引入 `dotodo-protocol` + `dotodo-quickadd`（不引入 UI / 客户端）；`DoToDo-web` 与 `DoToDo-win` 按需引入全部四个 crate |
| **目标无关** | `dotodo-protocol` 与 `dotodo-quickadd` 为纯计算 crate，零 IO，可在 native 与 `wasm32-unknown-unknown` 上无缝编译 |
| **轻依赖** | 为控制前端 WASM 体积，`protocol` 与 `quickadd` 禁止引入 `regex`、`tokio`、`sqlx` 等重依赖 |
| **独立版本** | `DoToDo-shared` 自身作为一个测试用工作区（可独立跑 `cargo test`），各应用通过 `path = "../DoToDo-shared/crates/..."` 引用 |

## 2. 完整文件树

```text
DoToDo-shared/
├── Cargo.toml                     # 仅用于 shared 自身 CI 跑单测与 wasm 检查
├── README.md                      # 公共组件规范与变更流程
├── THIRD_PARTY_NOTICES.md         # Lucide 图标（ISC 许可）声明
├── api/
│   ├── openapi.json               # 由 dotodo-server openapi 导出，供契约测试比对
│   └── CHANGELOG.md               # 协议演进记录
├── assets/
│   ├── icons/                     # Lucide 线框 SVG 源文件 + 应用图标矢量源
│   │   ├── app-icon.svg
│   │   ├── lock.svg
│   │   ├── calendar.svg
│   │   ├── bell.svg
│   │   ├── pin.svg
│   │   ├── plus.svg
│   │   ├── check.svg
│   │   ├── search.svg
│   │   ├── settings.svg
│   │   └── logout.svg
│   └── styles/
│       ├── tokens.css             # 见 08-ui-design §2
│       └── components.css         # dotodo-ui 组件基础样式
└── crates/
    ├── dotodo-protocol/
    │   ├── Cargo.toml             # feature: "openapi"（仅服务端开启 utoipa::ToSchema）
    │   └── src/
    │       ├── lib.rs
    │       ├── ids.rs             # ItemId / ReminderId / SessionId / ChannelId / NotificationId（UUIDv7 newtype）
    │       ├── time.rs            # CivilDate / Timestamp / TzName 序列化包装
    │       ├── item.rs            # Item / NewItem / PatchItem / ItemKind / ItemStatus / Schedule / Priority
    │       ├── reminder.rs        # Reminder / NewReminder / Trigger / ReminderState
    │       ├── auth.rs            # LoginRequest / LoginResponse / SessionInfo / TokenInfo / DeviceInfo
    │       ├── sync.rs            # SyncResponse / SseEvent（hello / changed / notification / …）
    │       ├── notify.rs          # Channel / ChannelType / ChannelConfig / Notification / Delivery / Ack / Snooze
    │       ├── settings.rs        # Settings / DefaultReminders / QuietHours
    │       ├── meta.rs            # MetaResponse / ApiVersion
    │       ├── error.rs           # ErrorCode / ErrorEnvelope / ValidationError
    │       ├── validate.rs        # validate_new_item / validate_patch_item / validate_channel
    │       ├── views.rs           # filter_view() / sort_items()（前后端同一份视图逻辑）
    │       └── sort_key.rs        # 分数索引 key_between(a, b)
    │
    ├── dotodo-quickadd/
    │   ├── Cargo.toml             # 零正则，手写中文+英文词法分析
    │   └── src/
    │       ├── lib.rs             # parse(input, now_date, tz) -> QuickParseResult
    │       ├── lexer.rs           # 切分文本与 span（用于前端蓝色高亮）
    │       ├── date_zh.rs         # 今天/明天/后天/大后天/本周五/下周一/12月20日/12-20/3天后
    │       ├── time_zh.rs         # 上午9点/下午3点半/14:00-15:00/今晚8点
    │       ├── tags.rs            # #标签 / !高 / !中 / !低
    │       ├── reminder.rs        # @提前15分钟 / @提前1小时 / @准时
    │       └── tests.rs           # 100+ 中英文边界用例
    │
    ├── dotodo-client/
    │   ├── Cargo.toml             # features: ["native"（reqwest）, "wasm"（gloo-net/fetch）]
    │   └── src/
    │       ├── lib.rs             # DoToDoClient { base_url, token, transport }
    │       ├── transport.rs       # trait Transport（便于单元测试 Mock）
    │       ├── transport_native.rs
    │       ├── transport_wasm.rs
    │       ├── error.rs           # ClientError { Network, Unauthorized, RateLimited(u64), VersionMismatch(Item), Api(ErrorEnvelope) }
    │       ├── auth.rs            # login / session / logout / list_sessions / create_token
    │       ├── items.rs           # list / create / quick / get / patch / delete / complete / reopen / restore / move / batch
    │       ├── sync.rs            # sync(since) / events_ticket()
    │       ├── channels.rs        # list / create / patch / delete / test
    │       ├── notifications.rs   # list / ack / snooze
    │       └── settings.rs        # get / patch / meta
    │
    └── dotodo-ui/
        ├── Cargo.toml             # leptos + dotodo-protocol + dotodo-quickadd（无平台 API）
        └── src/
            ├── lib.rs
            ├── backend.rs         # ★ trait Backend（解耦 UI 与网络/IPC 的关键边界）
            ├── icons.rs           # 内联 Lucide SVG 组件
            ├── format.rs          # 日期/相对时间/提醒文案格式化（“今天”、“昨天”、“14:00–15:00”）
            └── components/
                ├── mod.rs
                ├── card.rs        # <Card/>
                ├── button.rs      # <Button/> / <IconButton/>
                ├── checkbox.rs    # <TodoCheck/>（圆形勾选框）
                ├── login_card.rs  # <LoginCard/>（Web 与 Win 登录复用，支持可选服务器地址插槽）
                ├── quick_add.rs   # <QuickAddBar/>（实时解析高亮 + 胶囊预览 + 日期按钮）
                ├── item_row.rs    # <ItemRow/>（自动适配 Web 常规密度 / Win 紧凑密度）
                ├── item_list.rs   # <ItemList/>（分组标题、折叠已完成、空状态）
                ├── item_editor.rs # <ItemEditor/>（详情编辑：类型、日期/时间/区间、提醒、标签、备注）
                ├── date_picker.rs # <DatePicker/>（无日期/今天/明天/自定义/时间/区间）
                ├── reminder_editor.rs
                ├── badge.rs       # 日期标签（逾期红/普通灰/日程蓝）、标签胶囊
                ├── conn_dot.rs    # 同步状态圆点
                └── toast.rs       # 底部轻提示（支持撤销回调）
```

## 3. 核心抽象：`dotodo_ui::Backend`

为了让 `DoToDo-web` 和 `DoToDo-win` 共用同一套业务组件，而又不把 HTTP 或 Tauri IPC 写死进 UI 组件，定义一个窄接口：

```rust
// DoToDo-shared/crates/dotodo-ui/src/backend.rs
#[async_trait(?Send)]
pub trait Backend: Clone + 'static {
    async fn create_item(&self, input: NewItem) -> Result<Item, UiError>;
    async fn quick_create(&self, text: String) -> Result<Item, UiError>;
    async fn patch_item(&self, id: ItemId, patch: PatchItem, version: u32) -> Result<Item, UiError>;
    async fn complete_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn reopen_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn delete_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn restore_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn move_item(&self, id: ItemId, target: MoveTarget) -> Result<Item, UiError>;
}
```

- **Web 端实现**（`DoToDo-web/app/src/backend/http.rs`）：调用 `dotodo-client` 直接发 HTTPS 请求。
- **Win 端实现**（`DoToDo-win/ui/src/backend.rs`）：调用 Tauri `invoke(...)` 委托给 Rust 核心（核心再去调 `dotodo-client`）。
- **组件测试实现**：内存 `MockBackend`，可在不启服务的情况下完整验证 UI 交互。

## 4. `dotodo-quickadd` 语法规范

支持中文自然语言与轻量符号，且**服务端 `POST /items/quick` 与客户端实时预览调用同一函数**，保证结果 100% 一致：

| 类别 | 支持写法示例 | 解析结果 |
| --- | --- | --- |
| 相对日期 | `今天`、`明天`、`后天`、`大后天`、`3天后` | `Schedule::Date` |
| 星期 | `周五`、`本周五`、`下周一` | `Schedule::Date`（本周已过则顺延下周） |
| 绝对日期 | `12月20日`、`12/20`、`2027-01-05` | `Schedule::Date` |
| 时间点 | `9点`、`上午9点半`、`下午3点`、`14:30` | 升级为 `Schedule::Datetime` |
| 时间区间 | `14:00-15:00`、`下午2点到3点半` | 自动推导 `kind = Event` + `Schedule::TimeRange` |
| 提醒 | `@准时`、`@提前10分钟`、`@提前1小时` | `Trigger::Before` |
| 标签 | `#工作`、`#生活` | `tags` |
| 优先级 | `!高` / `!!!`、`!中` / `!!`、`!低` / `!` | `priority = 3 / 2 / 1` |
| 无日期 | 不含任何日期片段（如 `买牛奶`） | `schedule = None`（收件箱待办） |

返回值包含 `spans: Vec<MatchedSpan>`（字节起止位置 + 类别），前端据此渲染淡蓝下划线并允许用户按 `Esc` 放弃本次解析（把原文作为纯标题保存）。

## 5. 防腐蚀检查（`scripts/check-decoupling.sh`）

每次 PR 自动校验：

1. `DoToDo-server/Cargo.toml` 不得出现 `DoToDo-web`、`DoToDo-win`、`dotodo-client`、`dotodo-ui`。
2. `DoToDo-web/**/Cargo.toml` 不得出现 `DoToDo-server`、`DoToDo-win`。
3. `DoToDo-win/**/Cargo.toml` 不得出现 `DoToDo-server`、`DoToDo-web`。
4. `DoToDo-shared/**/Cargo.toml` 不得出现任何 `DoToDo-server` / `DoToDo-web` / `DoToDo-win`。
5. `dotodo-server openapi` 输出与 `DoToDo-shared/api/openapi.json` diff 为空。
