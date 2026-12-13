# DoToDo Web & Server 独立架构审查报告（解耦与模块化评估）

- **审查对象**：`DoToDo-server`、`DoToDo-web`（`app` + `host`）及其与 `DoToDo-shared` 的集成边界
- **审查基准**：`docs/01-architecture.md`（D1–D8 解耦原则）、单一职责原则（SRP）、依赖倒置与清晰分层标准
- **审查视角**：独立第三方审计（非实现者视角），严格依据当前仓库实际代码而非文档宣称进行评估

---

## 1. 总体结论

当前实现呈现出明显的**“宏观达标、微观失控”**状态：

1. **应用间物理隔离（良好）**：`DoToDo-server` 与 `DoToDo-web` 是独立 Cargo workspace 与独立锁文件，二者无 `path` 依赖，仅通过 HTTP 协议与 `DoToDo-shared` 协作，满足 D1/D3/D4/D6。
2. **`DoToDo-web/host`（优秀）**：职责边界清晰、代码精炼，未混入业务代码。
3. **`DoToDo-server`（中等偏下，存在明显越界）**：顶层目录划分直观，但**缺失 Application/Service 层**，导致业务规则、校验、加解密、视图脱敏和跨领域副作用大面积沉入 `store` 层；同时 `api` 层混入内存查询过滤、非原子批处理和重复的副作用触发逻辑；文档 D8 宣称的 `Store` trait 隔离并未实现。
4. **`DoToDo-web/app`（较差，严重混杂）**：**当前最突出的架构退化点**。前端在 UI 迭代中大面积绕开 `dotodo-ui` 与 `Backend` trait，在页面文件中直接堆砌底层交互组件、DOM 手势/滚轮操作、时区/日历计算、表单校验、网络请求与本地缓存修改，与 `DoToDo-shared` 形成实质性的“两张皮”。

| 评估维度 | 评级 | 核心判定 |
| --- | --- | --- |
| Web ↔ Server 跨应用物理与协议解耦 | 良好 | 物理隔离到位，但存在深链路由与 `/api/v1` 拼接契约裂缝 |
| Shared ↔ Web 复用与抽象边界 | 较差 | `dotodo-ui` 大半组件被架空，`Backend` trait 被 `.client()` 穿透 |
| `DoToDo-server` 内部模块化与职责清晰度 | 中等 | 缺 Service 层，`SqliteStore` 成为上帝结构，业务/存储/安全混写 |
| `DoToDo-web/host` 内部模块化与职责清晰度 | 优秀 | 静态托管、运行时配置、CSP 与可选反代职责清晰独立 |
| `DoToDo-web/app` 内部模块化与职责清晰度 | 较差 | `new_item.rs`（879 行）和 `list.rs`（541 行）严重上帝化，关注点高度混杂 |

---

## 2. 跨模块解耦与契约问题（Web / Server / Shared）

### [P0] 问题 1：`dotodo-ui` 共享层在 Web 中大面积架空，形成“两张皮”

- **事实依据**：
  - `DoToDo-shared/crates/dotodo-ui/src/components/mod.rs`（L1–L27）提供了 13 个共享组件，但 `DoToDo-web/app` 仅实际使用了 `Card`、`Button`、`IconButton`、`ConnDot`、`LoginCard` 以及少量图标/格式化工具。
  - `ItemList`、`ItemRow`、`TodoCheck`、`ItemEditor`、`DatePicker`、`ReminderEditor`、`QuickAdd`、`Badge`、`Toast` 全部未被 Web 使用。Web 在 `DoToDo-web/app/src/pages/list.rs`（L37–L252）自建了 `CleanItemRow`、自定义圆圈复选框和分组列表；在 `DoToDo-web/app/src/pages/new_item.rs`（L38–L147、L618–L802）自建了滚轮时间选择器、内联月历、开关和分段控件。
  - `DoToDo-web/app/index.html`（L16–L17）同时引入了共享的 `DoToDo-shared/assets/styles/components.css`（232 行）和 Web 私有 `DoToDo-web/app/styles/app.css`（1076 行），两套控件样式并存，存在大量死 CSS（如未使用的 `.dtd-row`、`.dtd-check`、`.dtd-badge` 和重复定义样式的 toast）。
  - `DoToDo-web/app/Cargo.toml`（L10）声明依赖 `dotodo-quickadd`，但整个 `DoToDo-web/app/src/` 下**零处引用**。
- **危害**：共享组件库的维护成本仍在，却没有真正服务于 Web；后续开发 `DoToDo-win` 时必然面临“复用过时的 `dotodo-ui`”还是“再抄一份 Web 代码”的分裂。
- **修改建议**：
  1. 立即明确 `dotodo-ui` 的唯一权威地位，二选一并彻底收敛：
     - **方案 A（推荐，契合全 Rust 共享 UI 初衷）**：将 Web 已定型的通用交互控件（圆圈复选框、分段控件、开关、内联月历、时间滚轮、条目行展示壳）抽象为纯展示/回调组件迁入 `dotodo-ui`，删除或替换旧版无人使用的 `ItemRow`/`ItemEditor`/`DatePicker`/`ReminderEditor` 及其冗余 CSS。
     - **方案 B（若 Web 与 Win 交互形态长期分化）**：将 `dotodo-ui` 收缩为真正的原子基础件（`tokens.css`、图标、按钮、卡片、输入、状态指示、登录卡），移除未被使用的业务大组件，Web 独有组件显式归档到 `DoToDo-web/app/src/components/`。
  2. 移除 `DoToDo-web/app/Cargo.toml` 中未使用的 `dotodo-quickadd` 依赖（直到实际接入快速输入功能时再加回）。

---

### [P0] 问题 2：`Backend` trait 抽象被 `.client()` 穿透，形同虚设

- **事实依据**：
  - `DoToDo-shared/crates/dotodo-ui/src/backend.rs`（L21–L32）定义了 `Backend` trait 用于隔离数据源，但 `DoToDo-web/app/src/backend.rs`（L18–L20）直接暴露了 `pub fn client(&self) -> &DoToDoClient<WasmTransport>`。
  - 实际调用情况：
    - `DoToDo-web/app/src/app.rs`（L41–L80）、`pages/login.rs`（L36）、`pages/settings.rs`（L49–L115）、`sync.rs`（L15–L43）全部直接调用 `backend.client().xxx()` 并直接依赖 `dotodo_client::ClientError`。
    - `pages/list.rs`（L256）和 `pages/new_item.rs`（L197）虽然调用了 `Backend` trait 方法，但组件参数类型写死为具体结构 `backend: HttpBackend` 而非 trait 抽象。
- **危害**：页面层与传输实现（`WasmTransport` + `dotodo-client` 错误类型）直接耦合，无法用 mock 实现对页面进行独立测试，也违背 D8 原则。
- **修改建议**：
  1. 将 `HttpBackend::client()` 降级为 `pub(crate)` 或完全移除，仅保留在基础设施层（`backend` / `sync` / `services`）内部使用。
  2. 将前端对后端的能力按领域拆分为清晰接口（或在 `Backend` trait 之外在 Web 应用层定义 `AuthService`、`ChannelService`、`SyncService`、`ItemService`），所有方法统一返回应用级错误类型，页面组件**禁止** `use dotodo_client::*`。
  3. 页面组件或视图模型通过 Leptos Context 或泛型/trait object 获取领域服务，而非层层透传 `HttpBackend`。

---

### [P1] 问题 3：前后端隐式契约脱节与 URL 拼接职责分散

- **事实依据**：
  - **深链失效**：`DoToDo-server/src/notify/bark.rs`（L63–L66）硬编码了通知点击跳转 URL：`{web_base_url}/item/{item_id}`。但 `DoToDo-web/app/src/app.rs`（L18–L22）并未使用 `leptos_router`（与 `docs/01-architecture.md` §4.2 不一致），仅靠内存信号 `ActivePage` 切页，访问 `/item/{id}` 无法打开目标条目。
  - **API 前缀反复拆拼**：
    - `DoToDo-web/host/src/config.rs`（L33–L39）下发带 `/api/v1` 后缀的 `api_base`；
    - `DoToDo-web/app/src/config.rs`（L36–L42）的 `client_origin()` 又手动 `strip_suffix("/api/v1")`；
    - `DoToDo-shared/crates/dotodo-client/src/lib.rs`（L56–L58）再把 `/api/v1` 拼回来；
    - `DoToDo-web/app/src/sync.rs`（L44–L48）又直接拿原始 `api_base` 手动拼接 `{api_base}/events?ticket=...`。
- **修改建议**：
  1. 在 `dotodo-client` 中统一提供 `events_url(ticket: &str) -> String`（或由 `DoToDoClient` 统一接受规范化的 `api_base`），消除 `config.rs` 的 `strip_suffix("/api/v1")` 和 `sync.rs` 的手工路径拼接。
  2. 为 `DoToDo-web/app` 接入最小 URL 路由（或启动时解析 `location.pathname` 的 `/item/:id`），使 Bark 推送链接真正可用；若暂不支持深链，应在服务端配置或文档中明确标注并避免生成死链。

---

## 3. `DoToDo-server` 内部问题与修改意见

### [P0] 问题 4：缺失 Application / Service 层，业务规则大量沉入 `store`，`api` 层职责越界

- **事实依据**：
  - **`store` 层严重越界（持久化 + 领域校验 + 用例编排 + 加密 + 展示脱敏混写）**：
    - `DoToDo-server/src/store/items.rs`（692 行）：在 SQL 事务内直接执行输入校验（`validate_new_item` L316、`validate_patch_item` L397）、乐观锁冲突判定（L391–L395、L500–L504）、默认提醒展开（L354–L364）、Schedule 变更后的提醒重算（L461–L485）以及分数索引计算（L324、L616、L631）。
    - `DoToDo-server/src/store/notifications.rs`（L58–L191）：`claim_due_reminders` 长达 134 行，在持久层里承担了整个调度业务用例——检查条目状态并自动取消、宽限期/延迟判定、调用 `domain::build_notification_text` 与 `domain::next_allowed_delivery_time`、去重并扇出渠道。
    - `DoToDo-server/src/store/channels.rs`（L26–L101、L128–L171）：持久层直接持有 `SecretBox` 进行字段级加解密，同时混入面向 HTTP API 返回的 `redact: bool` 脱敏开关（`redact_channel_config`）。
    - `DoToDo-server/src/store/sessions.rs`（L53–L220、L275–L297）：Token 生成与哈希、密码纪元验证、滑动续期策略、撤销会话时联动禁用桌面通知渠道（跨领域副作用）全部塞在 store 里。
    - `DoToDo-server/src/store/settings.rs`（L43–L127）：承担参数合法性校验，以及时区/全天提醒时间修改后加载全表 items 逐条重算提醒（`recalculate_all_day_reminders`）。
  - **`api` 层越界承担业务编排与数据过滤**：
    - `DoToDo-server/src/api/items.rs`（L35–L99）：`list_items` 先调用 `list_all_items()` 将全库数据读入内存，再在 HTTP handler 里完成日期范围筛选、标签过滤、小写子串搜索、排序和截断。与此同时，`DoToDo-server/migrations/0002_fts.sql` 已建好 `items_fts`（FTS5 trigram + 三个同步触发器），但代码中**完全未使用**。
    - `DoToDo-server/src/api/items.rs`（L404–L463）：`batch_items` 在 HTTP handler 里循环逐个调用 `store` 方法，每步独立提交事务——中途失败会产生部分写入（非原子），且批处理编排不应位于 API 层。
    - 广播事件（`state.hub.publish_all(...)`）与唤醒调度器（`state.scheduler_wake.notify_one()`）在 `api/items.rs`、`api/settings.rs`、`api/notifications.rs` 中十余处手工重复，极易遗漏（例如 `api/items.rs` L361–L374 `restore_item` 未唤醒 scheduler，且 `store/items.rs` L576–L592 也未按需处理提醒状态）。
- **修改建议**：
  1. 在 `DoToDo-server/src/` 中引入明确的 `service/`（应用服务层）：
     - `service/items.rs`（`ItemService`）：负责条目创建/更新/删除/恢复/移动/批量操作（单事务）、输入校验、提醒策略展开、统一发布 `SseEvent::Changed` 和唤醒 `Scheduler`。
     - `service/auth.rs`（`AuthService`）：负责登录限流、密码校验、Token 签发/验证/滑动续期、撤销会话及联动停用桌面通道。
     - `service/channels.rs`（`ChannelService`）：负责渠道校验、借助 `SecretBox` 加解密配置、测试发送；脱敏（`redact_channel_config`）移至 `api/channels.rs` 的响应 DTO 映射阶段，禁止让 `store` 知道“是否脱敏”。
     - `service/reminders.rs`（或由 `Scheduler` 直接编排 `domain` + `store`）：将 `claim_due_reminders` 的业务判定（取消/过期/延迟/文案生成/静默时段推算）从 `store/notifications.rs` 抽离，store 只提供原子领取与持久化原语。
     - `service/settings.rs`（`SettingsService`）：负责配置校验、更新、触发提醒重算及广播 `SettingsChanged`。
  2. 将 `list_items` 的过滤与搜索下沉到存储查询层，真正利用 `items_fts` 处理 `q` 参数检索，避免全表扫描入内存。
  3. 让 `api/*` 严格退回“薄适配器”角色：仅做路径/查询/Header/JSON 提取、鉴权、`service` 调用、HTTP 状态码与响应头（`ETag` / `Location`）封装。

---

### [P1] 问题 5：`Store` 抽象未落实，全栈硬耦合上帝结构体 `SqliteStore`

- **事实依据**：
  - `docs/01-architecture.md`（L53）明确规定：`服务端内部以 trait 隔离存储（Store）、通知通道（Notifier）、时钟（Clock）`。
  - 实际代码中仅有 `Clock` trait 和 `Notifier` trait，没有任何存储 trait。`AppState`（`src/state.rs` L14）、`Dispatcher`（`src/notify/dispatcher.rs` L16）、`Scheduler`（`src/scheduler/mod.rs` L10）全部直接持有具体类型 `SqliteStore`，且 `SqliteStore` 通过跨 6 个文件分散 `impl SqliteStore` 聚合了 30+ 个方法。
- **修改建议**：
  1. 按聚合/领域拆分窄职责 Repository trait（而非一个庞大的单体 `Store` trait），例如：`ItemRepo`、`SessionRepo`、`ChannelRepo`、`NotificationRepo`、`SettingsRepo`、`IdempotencyRepo`；`SqliteStore` 分别实现这些 trait。
  2. `Service`、`Scheduler`、`Dispatcher` 仅依赖其所需的最小 Repository trait（如 `Arc<dyn NotificationRepo>`），实现真正的可替换与单测隔离。

---

### [P1] 问题 6：服务端局部越界、重复代码、N+1 查询与残留死代码

- **事实依据**：
  1. **分层倒置**：`DoToDo-server/src/domain/schedule.rs`（L3–L78）定义的 `ScheduleColumns`（`sched_type/start_date/end_date/start_at/end_at/tz`）完全是 SQLite `items` 表的列结构映射，却放在 `domain` 模块。
  2. **鉴权逻辑重复且漏限流**：`DoToDo-server/src/api/events.rs`（L57–L69）手写了 `Authorization: Bearer` 解析与 `find_valid_session_by_token` 查询，与 `api/extract.rs`（L29–L48）重复，且遗漏了 `session_limiter` 限流检查。
  3. **SSE 序列化重复手拼**：`DoToDo-server/src/api/events.rs`（L100–L140）把 `SseEvent` 枚举字段全部解构后重新用 `serde_json::json!` 拼装，与 `dotodo-protocol` 的 serde 定义重复。
  4. **单条查询扫全表 + N+1**：
     - `store/channels.rs`（L173–L183）`get_channel` 调用 `list_channels` 查出全表再内存 `.find()`，且 `list_channels`（L156）对每个 channel 循环执行 `last_delivery_for_channel`（N+1 查询）。
     - `store/sessions.rs`（L269–L272）`rename_session` 更新后调用 `list_sessions` 查全表再 `.find()`。
  5. **Reminder 行反序列化重复**：`store/items.rs` 中 `load_reminders_for_item`（L135–L163）与 `list_all_items`（L271–L298）复制了几乎完全相同的 SQL 行解析代码。
  6. **死代码与配置串台**：
     - `api/mod.rs`（L74–L75）残留无意义路由 `.route("/ping", delete(system::healthz))`（注释为 `unused import guard`，实际 `delete` 已在多处使用）。
     - `notify/dispatcher.rs`（L21、L53–L59）定义了 `wake: Arc<Notify>` 及 `notify_wake`/`wake_handle`，但 `Dispatcher` 没有事件循环，该字段完全未被使用。
     - `notify/dispatcher.rs`（L40）构造 `WebhookNotifier` 时误用了 `config.bark.timeout_secs`。
- **修改建议**：
  1. 将 `domain/schedule.rs` 的 `ScheduleColumns` 移入 `store/items.rs`（或 `store/mapping.rs`），`domain` 只保留纯业务规则。
  2. 在 `api/extract.rs` 抽取共享的 `authenticate_bearer_token(&AppState, &str)` 函数供 `FromRequestParts` 和 `sse_stream` 复用；为 `SseEvent` 增加 `event_name(&self) -> &'static str` 方法并直接序列化，消除 `events.rs` 的手写 JSON 拼接。
  3. 将 `get_channel`、`rename_session` 改为按 `WHERE id = ?` 单行查询；`list_channels` 用一条 SQL（`LEFT JOIN` 或子查询/窗口函数）批量取最近一次投递记录消除 N+1；抽取 `row_to_reminder` 消除 `store/items.rs` 重复代码。
  4. 删除 `api/mod.rs` 的 `/ping` 残留路由和 `Dispatcher` 未使用的 `wake` 字段；在 `NotifyConfig` 中增加独立的 `webhook.timeout_secs`（或通用 `http_timeout_secs`）。

---

## 4. `DoToDo-web` 内部问题与修改意见

> 注：`DoToDo-web/host` 代码质量良好、模块划分清晰，无需大改；以下问题集中于 `DoToDo-web/app`。

### [P0] 问题 7：`pages/new_item.rs`（879 行）严重上帝化，五层职责混写

- **事实依据**：`DoToDo-web/app/src/pages/new_item.rs` 单文件同时塞入了：
  1. **通用底层 UI 与原生 DOM 操作**：`IosTimeWheel`（L38–L147，直接读写 `scroll_top` 与像素常量 `WHEEL_ITEM_H`）、内联月历视图与日历数学函数（`weekday_sunday_zero`、`shift_month` L160–L177、L618–L708）、开关/分段器、手写内联 SVG（L581–L587、L729–L734，未复用 `dotodo_ui::icons::IconCalendar`）；
  2. **时区/领域转换逻辑**：直接依赖 `jiff` 实现 `build_timestamp`（L149–L158，与服务端 `domain/reminder.rs` 的日期+时区组合逻辑重复）、`reminder_option_from_item`（L179–L192）、`Schedule` 构造（L313–L342）、提醒选项映射（L344–L372）、标签拆分（L374–L379）；
  3. **庞杂的局部表单状态**：17 个分散的 `signal`（L282–L298）和 60 行长的初始化元组解构（L210–L271）；
  4. **异步网络调用与本地缓存直写**：`handle_submit`（L398–L441）和 `handle_delete`（L445–L462）直接 `spawn_local` 调后端并手动改 `store.items` + `store.save_snapshot()`。
- **修改建议**：
  1. **拆出纯展示/交互组件**：
     - `components/time_wheel.rs`（`IosTimeWheel`）
     - `components/inline_calendar.rs`（`InlineCalendar` + 纯日期网格计算函数，并补充单元测试）
     - `components/switch.rs` / `components/segmented.rs`（或回收到 `dotodo-ui`）
     - 图标统一使用 `dotodo_ui::icons`（补齐时钟图标），禁止页面内联 `<svg>`。
  2. **抽离纯函数表单模型**（如 `forms/item_form.rs`）：定义 `ItemFormDraft` 结构体，承载 `from_item`、`to_new_item`、`to_patch_item`、`build_timestamp`（理想情况下将 `build_timestamp` 下沉到 `dotodo-protocol` 或 `dotodo-ui::format` 供前后端共用），使核心转换逻辑脱离 Leptos 信号并可独立单测。
  3. **抽离写操作副作用**：页面提交/删除只调用 `ItemActions`（或 `store` 封装的异步方法），不直接触碰 `HttpBackend` 和 `save_snapshot()`。

---

### [P0] 问题 8：`pages/list.rs`（541 行）混杂触摸手势、导航壳、分组逻辑与错误的状态更新

- **事实依据**：
  - `DoToDo-web/app/src/pages/list.rs` 内嵌了 215 行的 `CleanItemRow`（L37–L252），将两段式左滑删除触摸状态机（直接操作 `web_sys::TouchEvent` 和 `get_bounding_client_rect()`）+ 3 秒延迟完成定时器 + 局部样式字符串拼接全部绑在业务行组件中。
  - `ListPage`（L255–L541）同时承担：移动端顶部 Tab / 底部操作栏、桌面端侧边栏导航、Today 视图的 4 组拆分（L421–L511）、以及直接 `spawn_local` 调后端并手动修改 `store`（L287–L311）。
  - **数据语义缺陷**：`on_delete`（L304–L308）成功后直接 `store.items.update(|m| { m.remove(&id); })`，与服务端软删除（设置 `deleted_at`）语义不一致，导致本地缓存立即丢失该条目，切换至“回收站”视图看不到刚删除的事项（直到下次全量/增量同步）。
  - **重复计算**：桌面端侧边栏每个导航项的计数闭包 `view_count(v)`（L277–L283、L368–L371）每次都独立遍历并调用 `filter_view`。
- **修改建议**：
  1. 拆出通用手势容器 `SwipeToDeleteRow`（只管触摸位移、阈值和 `on_delete` 回调）与纯展示的 `ItemRow`（含延迟完成交互），解除手势机制与待办业务数据的耦合。
  2. 拆出页面壳子/导航组件（如 `components/nav_shell.rs`：桌面侧边栏 + 移动端顶部 Tab 与底栏），`ListPage` 聚焦列表展示。
  3. 将 Today 视图分组与各视图计数抽为纯函数（或单次聚合 `Memo<ViewCounts>`），移入 `view_model` 或 `store` 派生层。
  4. 修复删除后的状态更新：通过统一的 `store` action 将条目标记为 `deleted_at = Some(now)`（或触发增量同步），与服务端软删除模型保持一致。

---

### [P1] 问题 9：前端生命周期、SSE 连接、本地存储与设置页逻辑零散

- **事实依据**：
  1. **启动与登录后流程重复**：`DoToDo-web/app/src/app.rs` 中，初始化 `Effect`（L43–L48）与 `on_logged_in`（L66–L71）复制了两遍“拉取 settings → `run_sync` → `connect_sse`”。
  2. **SSE 生命周期失控与泄漏**：
     - `DoToDo-web/app/src/sync.rs`（L38–L62）返回 `Option<web_sys::EventSource>`，但 `app.rs`（L48、L71）直接 `let _ = connect_sse(...)` 丢弃了句柄，导致**登出后旧 SSE 连接不会关闭**，重复登录还会叠加多条连接。
     - `sync.rs`（L59）调用 `on_changed.forget()` 泄漏 JS 闭包，且未监听 `error` 做断线重连（包括重领一次性 ticket），也未处理服务端已发送的 `settings_changed` 和 `session_revoked` 事件。
  3. **`pages/settings.rs`（261 行）混杂解析算法与网络调用**：`normalize_bark_input`（L11–L27）与通道列表/新增/测试/删除异步逻辑全写在页面组件里，且未与 `store.settings` 衔接。
  4. **`local_storage` 访问四处散落**：`auth.rs`、`store.rs`、`theme.rs` 以及 `index.html`（L19–L31）各自直接操作浏览器 Storage API，键名与容错逻辑分散。
  5. **样式单文件膨胀**：`DoToDo-web/app/styles/app.css` 达到 1076 行，将页面布局、基础控件（开关、分段器、日历、时间滚轮、左滑行、Toast）和移动端媒体查询全部堆在同一文件。
- **修改建议**：
  1. 抽离 `SyncController`（管理 `EventSource` 句柄、监听器释放、断线退避重连、登出 `close()`），并补全对 `settings_changed`（刷新设置）与 `session_revoked`（触发登出）事件的处理。
  2. 在 `app.rs` 抽取单一的 `bootstrap_session(...)` 流程供冷启动恢复与登录成功共用，并在登出时统一调用 `sync_controller.disconnect()`。
  3. 新增 `storage.rs` 统一封装 `local_storage` / `session_storage` 的 JSON 读写与 key 常量定义；将 `normalize_bark_input` 与通道操作抽入独立模块（如 `services/channels.rs`）并补单测。
  4. 将 `app.css` 按职责拆分（`layout.css`、`controls.css`、`calendar.css`、`wheel.css`、`pages.css` 或随共享组件迁入 `DoToDo-shared/assets/styles/`），并清理与 `components.css` 重叠/失效的选择器。

---

## 5. 分阶段重构路线（建议执行顺序）

为避免大规模重写导致功能回归，建议按以下 4 个可独立验证的阶段推进：

### 阶段 1：止血与契约清理（低风险，1–2 天）
- 清理 `DoToDo-web/app/Cargo.toml` 中未使用的 `dotodo-quickadd` 依赖。
- 删除 `DoToDo-server/src/api/mod.rs` 的 `/ping` 残留路由与 `Dispatcher` 死字段 `wake`；修正 `WebhookNotifier` 超时配置。
- 修复 `DoToDo-web/app/src/sync.rs` + `app.rs` 的 SSE 句柄丢弃问题（保存句柄、登出关闭、监听 `session_revoked`/`settings_changed`）并消除重复启动代码。
- 修复 `list.rs` 删除操作破坏本地软删除/回收站一致性的问题。
- 统一 `dotodo-client` 的 URL 拼接（新增 `events_url`），移除 `config.rs` 的 `/api/v1` 剥离技巧。

### 阶段 2：拆分 `DoToDo-web/app` 上帝页面与收敛 `dotodo-ui`（高收益）
- 决策 `dotodo-ui` 边界（推荐方案 A：将新控件升级沉淀回 `dotodo-ui`，淘汰旧组件和冗余 CSS）。
- 将 `new_item.rs` 拆为：`components/`（`IosTimeWheel`、`InlineCalendar`、`Switch`、`Segmented`）+ `forms/item_form.rs`（纯表单转换与校验）+ 薄页面组件 `pages/new_item.rs`（目标 < 250 行）。
- 将 `list.rs` 拆为：`components/swipe_row.rs`、`components/item_row.rs`、`components/nav_shell.rs` + 薄页面组件 `pages/list.rs`（目标 < 200 行）。
- 封装 `storage.rs` 与前端应用服务/Action 层，屏蔽 `HttpBackend::client()`，确保 `pages/*` 不再出现 `dotodo_client` 和直接 `store.save_snapshot()` 调用。

### 阶段 3：`DoToDo-server` 引入 `service/` 层并瘦身 `store/`
- 建立 `src/service/{items,auth,channels,settings,reminders}.rs`，把业务校验、跨表副作用、事件广播、调度唤醒、`SecretBox` 加解密全部上移到 `service`。
- 将 `redact_channel_config` 移至 `api/channels.rs`；将 `ScheduleColumns` 移至 `store/`。
- 将 `batch_items` 改为单事务执行；将 `list_items` 搜索接入 `items_fts`；修复 `get_channel`/`rename_session` 全表扫描和 `list_channels` N+1 查询。
- 合并 `api/events.rs` 与 `api/extract.rs` 的 Bearer 鉴权路径。

### 阶段 4：落实 `Store` Repository Trait 抽象与路由深链
- 按领域定义窄 Repository trait（`ItemRepo`、`SessionRepo`、`ChannelRepo`、`NotificationRepo`、`SettingsRepo`、`IdempotencyRepo`），解除 `Service` / `Scheduler` / `Dispatcher` 对 `SqliteStore` 的直接耦合，落实 D8。
- 为 `DoToDo-web/app` 补齐 `/item/:id` URL 路由解析，打通 Bark 推送深链闭环。

---

## 6. 重构验收标准（Definition of Done）

1. **边界静态检查**：
   - `DoToDo-web/app/src/pages/**` 中不再出现 `dotodo_client`、`.client()`、`web_sys::TouchEvent`、`scroll_top`、`jiff::`、`save_snapshot`。
   - `DoToDo-server/src/store/**` 中不再出现 `SecretBox`、`redact_secret`、`build_notification_text`、`next_allowed_delivery_time`、`validate_new_item`。
   - `DoToDo-server/src/api/**` 中不再出现直接 SQL/全表内存过滤与重复的 `hub.publish_all` 样板。
2. **文件体量红线**：单页面组件文件不超过 250 行；单一职责组件与纯逻辑模块均具备独立单元测试。
3. **共享层零死代码**：`dotodo-ui` 导出的每个公开组件均被至少一个客户端实际消费，不再存在 Web 与 Shared 两套并行控件体系。
4. **自动化门禁**：保留并通过 `scripts/check-decoupling.sh`，补充针对 `ItemFormDraft`、日历计算、`Service` 层的核心单元测试及 `DoToDo-server` 集成测试。
