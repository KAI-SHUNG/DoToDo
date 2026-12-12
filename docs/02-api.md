# 02 · 统一 API 规范（v1）

所有客户端——网页、Windows 浮窗、脚本、iOS 快捷指令——都使用这一套接口，**不存在客户端专用的私有接口**。OpenAPI 文档由服务端代码生成，提交到 `DoToDo-shared/api/openapi.json`；服务端运行时也在 `GET /api/v1/openapi.json` 提供（需鉴权）。

## 1. 通用约定

| 项 | 约定 |
| --- | --- |
| 基础路径 | `https://<api-host>/api/v1`，例如 `https://api.todo.example.com/api/v1` |
| 编码 | 请求与响应均为 `application/json; charset=utf-8`；字段 `snake_case` |
| 鉴权 | `Authorization: Bearer <token>`；除标注“公开”的端点外均需鉴权 |
| 时间戳 | RFC 3339 带偏移，如 `2026-12-18T09:00:00+08:00`；服务端返回统一使用用户设置时区的偏移 |
| 日期 | `YYYY-MM-DD`（本地日历日期，无时区） |
| 时区 | IANA 名称，如 `Asia/Shanghai` |
| ID | UUIDv7 字符串（时间有序） |
| 空值语义 | `PATCH` 中：字段缺省 = 不修改；字段为 `null` = 清空 |
| 并发控制 | 每个条目有整数 `version`；`PATCH`/`DELETE` 可带 `If-Match: "<version>"`，不匹配返回 `412` |
| 幂等 | 创建类 `POST` 支持 `Idempotency-Key: <uuid>`，服务端缓存结果 24 小时；网络重试不会重复创建 |
| 分页 | `?limit=`（默认 50，最大 200）+ `?cursor=`（不透明字符串）；响应带 `next_cursor`（无更多为 `null`） |
| 变更序号 | 全局单调递增 `rev`，每次写操作 +1，用于增量同步 |
| 压缩 | 支持 `gzip` / `br` 响应压缩 |
| 跨域 | CORS 白名单来自配置；允许头 `Authorization, Content-Type, If-Match, Idempotency-Key`；暴露头 `ETag, Retry-After` |

### 1.1 错误格式

```json
{
  "error": {
    "code": "validation_failed",
    "message": "日程必须指定日期",
    "details": { "field": "schedule", "reason": "required_for_event" },
    "request_id": "01JF8Y6X0B4C9V2N7Q3R5T8W1Z"
  }
}
```

| HTTP | `code` | 含义 |
| --- | --- | --- |
| 400 | `bad_request` | JSON 格式错误、参数类型错误 |
| 401 | `unauthorized` | 缺少/无效/过期/已吊销的令牌 |
| 401 | `invalid_password` | 登录密码错误 |
| 403 | `forbidden` | 令牌权限不足（如 API 令牌访问会话管理） |
| 404 | `not_found` | 资源不存在或已被永久清除 |
| 409 | `idempotency_conflict` | 同一 `Idempotency-Key` 但请求体不同 |
| 410 | `resync_required` | 增量同步的 `since` 早于墓碑保留期，需要全量刷新 |
| 412 | `version_mismatch` | `If-Match` 版本不一致，响应体附带最新条目 |
| 422 | `validation_failed` | 业务校验失败（见 `details`） |
| 429 | `rate_limited` | 触发限流，带 `Retry-After` 头（秒） |
| 500 | `internal` | 服务端错误 |
| 502 | `upstream_failed` | 通知通道测试时上游（Bark）失败 |
| 503 | `unavailable` | 正在维护或数据库不可用 |

`dotodo-protocol` 中以 `enum ErrorCode` 定义，客户端据此显示本地化文案。

## 2. 端点总览

| 分组 | 方法 | 路径 | 说明 | 鉴权 |
| --- | --- | --- | --- | --- |
| 系统 | GET | `/healthz` | 存活探针，返回 `ok` | 公开 |
| 系统 | GET | `/readyz` | 就绪探针（检查数据库） | 公开 |
| 系统 | GET | `/meta` | 服务名、版本、API 版本、最低客户端版本、功能开关 | 公开 |
| 鉴权 | POST | `/auth/login` | 密码登录，返回令牌 | 公开（限流） |
| 鉴权 | GET | `/auth/session` | 校验当前令牌并续期，返回会话信息 | ✔ |
| 鉴权 | POST | `/auth/logout` | 吊销当前令牌 | ✔ |
| 会话 | GET | `/sessions` | 列出所有设备会话与 API 令牌 | ✔（非 API 令牌） |
| 会话 | PATCH | `/sessions/{id}` | 重命名设备 | ✔（非 API 令牌） |
| 会话 | DELETE | `/sessions/{id}` | 吊销某设备/令牌 | ✔（非 API 令牌） |
| 会话 | POST | `/tokens` | 创建长期 API 令牌（仅返回一次明文） | ✔（非 API 令牌） |
| 条目 | GET | `/items` | 按视图/条件查询 | ✔ |
| 条目 | POST | `/items` | 创建待办或日程 | ✔ |
| 条目 | POST | `/items/quick` | 自然语言快速创建（“明天 9点 开会”） | ✔ |
| 条目 | GET | `/items/{id}` | 获取单个条目 | ✔ |
| 条目 | PATCH | `/items/{id}` | 部分更新 | ✔ |
| 条目 | DELETE | `/items/{id}` | 软删除（30 天内可恢复） | ✔ |
| 条目 | POST | `/items/{id}/complete` | 标记完成 | ✔ |
| 条目 | POST | `/items/{id}/reopen` | 取消完成 | ✔ |
| 条目 | POST | `/items/{id}/restore` | 恢复已删除条目 | ✔ |
| 条目 | POST | `/items/{id}/move` | 调整排序 | ✔ |
| 条目 | POST | `/items/batch` | 批量操作（原子事务） | ✔ |
| 同步 | GET | `/sync` | 基于 `rev` 的增量变更 | ✔ |
| 实时 | POST | `/events/ticket` | 换取 60 秒一次性 SSE 票据（浏览器用） | ✔ |
| 实时 | GET | `/events` | SSE 事件流 | ✔ 或 `?ticket=` |
| 通知 | GET | `/notifications` | 最近通知记录 | ✔ |
| 通知 | POST | `/notifications/{id}/ack` | 客户端回执（已展示/已点击/已完成） | ✔ |
| 通知 | POST | `/notifications/{id}/snooze` | 稍后提醒 | ✔ |
| 通道 | GET | `/channels` | 列出通知通道 | ✔ |
| 通道 | POST | `/channels` | 新建通道（bark / desktop / webhook） | ✔ |
| 通道 | PATCH | `/channels/{id}` | 修改通道配置或启停 | ✔ |
| 通道 | DELETE | `/channels/{id}` | 删除通道 | ✔ |
| 通道 | POST | `/channels/{id}/test` | 发送测试通知 | ✔ |
| 设置 | GET | `/settings` | 获取全局设置 | ✔ |
| 设置 | PATCH | `/settings` | 修改全局设置 | ✔（非 API 令牌） |
| 文档 | GET | `/openapi.json` | OpenAPI 3.1 文档 | ✔ |

## 3. 系统

### `GET /meta`（公开）

```json
{
  "name": "DoToDo",
  "server_version": "1.0.0",
  "api_version": 1,
  "min_client_version": { "web": "1.0.0", "win": "1.0.0" },
  "features": ["bark", "desktop", "quickadd", "sse"],
  "server_time": "2026-12-12T23:31:07+08:00"
}
```

客户端用 `server_time` 估算本地时钟偏差（偏差 > 2 分钟时在设置页提示）。

## 4. 鉴权与会话

### `POST /auth/login`

```http
POST /api/v1/auth/login
Content-Type: application/json

{
  "password": "correct horse battery staple",
  "device": { "name": "iPhone Safari", "kind": "web", "platform": "iOS 19" }
}
```

`device.kind` ∈ `web | win | cli`。成功：

```json
{
  "token": "dtd_s_9dQm1sV2…（43 字符 base64url）",
  "token_type": "Bearer",
  "session": {
    "id": "0193f5c2-7a1e-7c4b-9d0e-1f2a3b4c5d6e",
    "name": "iPhone Safari",
    "kind": "web",
    "created_at": "2026-12-12T23:31:07+08:00",
    "last_seen_at": "2026-12-12T23:31:07+08:00",
    "expires_at": "2027-03-12T23:31:07+08:00",
    "current": true
  }
}
```

失败：`401 invalid_password`；同一 IP 5 分钟内失败 10 次后 `429 rate_limited`（详见 [09-security](09-security.md)）。

### `GET /auth/session`

校验令牌有效并**滑动续期**（距上次续期超过 1 天才写库）。网页启动时首先调用它：`200` 进入应用，`401` 回到登录页。

### `POST /tokens`

```json
// 请求
{ "name": "iOS 快捷指令", "expires_in_days": null }
// 响应 201（token 只返回这一次）
{ "token": "dtd_a_Xk2…", "session": { "id": "…", "kind": "api", "name": "iOS 快捷指令", "expires_at": null } }
```

API 令牌不滑动续期、可设永久；不能访问 `/sessions`、`/tokens`、`PATCH /settings`。

## 5. 条目（Item）

条目字段与日期语义的完整定义见 [03-data-model](03-data-model.md)。这里给出接口形态。

### 5.1 条目对象

```json
{
  "id": "0193f5c2-7a1e-7c4b-9d0e-1f2a3b4c5d6e",
  "kind": "todo",
  "title": "交周报",
  "notes": "附上本周数据截图",
  "status": "open",
  "schedule": { "type": "date", "date": "2026-12-18" },
  "reminders": [
    {
      "id": "0193f5c2-8b2f-7d5c-8e1f-2a3b4c5d6e7f",
      "trigger": { "type": "before", "minutes": 0 },
      "fire_at": "2026-12-18T09:00:00+08:00",
      "state": "pending"
    }
  ],
  "priority": 0,
  "tags": ["工作"],
  "sort_key": "a0V",
  "completed_at": null,
  "deleted_at": null,
  "created_at": "2026-12-12T23:31:07+08:00",
  "updated_at": "2026-12-12T23:31:07+08:00",
  "version": 1,
  "rev": 128
}
```

### 5.2 日期（schedule）的五种形态

| `type` | 示例 | 适用 | 含义 |
| --- | --- | --- | --- |
| （`null`） | `"schedule": null` | todo | **不指定日期**，进入收件箱 |
| `date` | `{ "type": "date", "date": "2026-12-18" }` | todo / event | 待办：当天截止；日程：全天日程 |
| `date_range` | `{ "type": "date_range", "start": "2026-12-24", "end": "2026-12-26" }` | event | 多天全天日程（`end` 含当天） |
| `datetime` | `{ "type": "datetime", "at": "2026-12-18T15:00:00+08:00", "tz": "Asia/Shanghai" }` | todo / event | 待办：具体截止时刻；日程：时间点 |
| `time_range` | `{ "type": "time_range", "start": "2026-12-20T14:00:00+08:00", "end": "2026-12-20T15:00:00+08:00", "tz": "Asia/Shanghai" }` | event | 有起止时间的日程 |

校验规则：`event` 不允许 `null`；`date_range`/`time_range` 仅允许 `event`；`end` 必须晚于（或等于，仅 date_range）`start`；`tz` 缺省时使用用户设置时区。

### 5.3 提醒（reminder.trigger）

| `type` | 示例 | 含义 |
| --- | --- | --- |
| `before` | `{ "type": "before", "minutes": 15 }` | 相对开始/截止时刻提前 N 分钟（0 = 准时）。对仅日期的条目，基准时刻为“当天 + 设置中的全天提醒时间（默认 09:00）” |
| `at` | `{ "type": "at", "at": "2026-12-17T20:00:00+08:00" }` | 绝对时间；无日期的待办只能用这种 |

`fire_at` 与 `state`（`pending | fired | missed | cancelled`）由服务端计算，只读。

### 5.4 `GET /items`

| 参数 | 取值 | 说明 |
| --- | --- | --- |
| `view` | `today` / `upcoming` / `inbox` / `all` / `done` / `trash` | 预置视图，默认 `today` |
| `kind` | `todo` / `event` | 过滤类型 |
| `from` / `to` | `YYYY-MM-DD` | 日历区间（与 `view` 互斥），返回与区间相交的条目 |
| `days` | 1–60 | `upcoming` 的天数，默认 7 |
| `q` | 字符串 | 标题/备注模糊搜索 |
| `tag` | 字符串，可重复 | 标签过滤（AND） |
| `limit` / `cursor` | — | 分页 |

视图定义：

| 视图 | 规则 | 排序 |
| --- | --- | --- |
| `today` | 未完成且（日期 ≤ 今天，含逾期）的待办 + 与今天相交的日程 + 今天完成的条目（灰显） | 逾期 → 有时间的按时间 → 全天 → 手动排序 |
| `upcoming` | 明天起 `days` 天内有日期的未完成条目 | 按日期分组，组内按时间 |
| `inbox` | 无日期的未完成待办 | `sort_key` |
| `all` | 所有未删除条目 | 有日期在前按日期，无日期在后 |
| `done` | 已完成 | `completed_at` 倒序 |
| `trash` | 已软删除（30 天内） | `deleted_at` 倒序 |

响应：

```json
{
  "items": [ { "...": "条目对象" } ],
  "next_cursor": null,
  "rev": 128,
  "today": "2026-12-12"
}
```

`today` 为服务端按用户时区计算的当前日期，避免客户端时区设置不一致导致分组错误。

### 5.5 `POST /items`

```http
POST /api/v1/items
Authorization: Bearer dtd_s_…
Idempotency-Key: 6f1d9c1e-3a3b-4d4e-9f5a-0b1c2d3e4f5a

{
  "kind": "event",
  "title": "牙医",
  "notes": "带医保卡",
  "schedule": {
    "type": "time_range",
    "start": "2026-12-20T14:00:00+08:00",
    "end": "2026-12-20T15:00:00+08:00"
  },
  "reminders": [ { "trigger": { "type": "before", "minutes": 60 } } ],
  "tags": ["生活"]
}
```

- 省略 `reminders` 时套用设置中的默认提醒（如日程默认提前 15 分钟）；显式传 `[]` 表示不提醒。
- 只给 `title` 即可创建无日期待办：`{ "kind": "todo", "title": "买牛奶" }`（`kind` 缺省为 `todo`）。
- 响应 `201 Created`，`Location: /api/v1/items/{id}`，`ETag: "1"`，体为完整条目对象。

### 5.6 `POST /items/quick`

```json
// 请求
{ "text": "明天下午3点 和小王开会 #工作 @提前10分钟" }
// 响应 201
{ "item": { "...": "条目对象" }, "parsed": { "title": "和小王开会", "matched": ["明天下午3点", "#工作", "@提前10分钟"] } }
```

解析逻辑位于公共组件 `dotodo-quickadd`，客户端也在本地实时预览同样的解析结果（所见即所得）。支持 `?dry_run=true` 只解析不创建。

### 5.7 `PATCH /items/{id}`

```http
PATCH /api/v1/items/0193f5c2-…
If-Match: "3"

{ "schedule": null, "title": "交周报（延后）" }
```

- 允许字段：`kind, title, notes, schedule, reminders, priority, tags, status`。
- `reminders` 为整体替换：数组中带 `id` 的保留并更新，不带 `id` 的新建，缺失的删除。
- 修改 `schedule` 时，`before` 型提醒自动重算 `fire_at`；若条目变为无日期，`before` 型提醒被删除并在响应 `warnings` 中说明。
- 版本冲突返回 `412`，体为 `{ "error": {...}, "current": { 最新条目 } }`，客户端可提示“内容已在其他设备修改”并合并。

### 5.8 动作端点

| 端点 | 请求体 | 效果 |
| --- | --- | --- |
| `POST /items/{id}/complete` | 无 | `status=done`，`completed_at=now`，取消未触发提醒 |
| `POST /items/{id}/reopen` | 无 | `status=open`，重新计算未来提醒 |
| `POST /items/{id}/restore` | 无 | 清除 `deleted_at` |
| `POST /items/{id}/move` | `{ "after_id": "…" }` 或 `{ "before_id": "…" }` | 用分数索引生成新 `sort_key`，只改一条记录 |
| `POST /items/batch` | `{ "ops": [ { "op": "complete", "id": "…" }, { "op": "delete", "id": "…" }, { "op": "patch", "id": "…", "patch": {…} } ] }` | 单事务执行，任一失败整体回滚；最多 100 条 |

## 6. 增量同步

### `GET /sync?since=120&limit=500`

```json
{
  "changes": [
    { "...": "条目对象（含已删除条目，deleted_at 非空）" }
  ],
  "next_rev": 128,
  "has_more": false,
  "server_time": "2026-12-12T23:31:07+08:00"
}
```

- `since=0` 即全量。客户端保存 `next_rev`，收到 SSE `changed` 后用它拉取差量。
- 墓碑（软删除后又被永久清除的记录）保留 90 天；`since` 早于最早可用 `rev` 时返回 `410 resync_required`，客户端清空缓存全量重拉。

## 7. 实时事件（SSE）

### 7.1 建立连接

- **原生客户端（Windows）**：`GET /api/v1/events`，带 `Authorization` 头。
- **浏览器**：原生 `EventSource` 不能自定义请求头，因此先 `POST /events/ticket` 取得 `{ "ticket": "…", "expires_in": 60 }`，再 `new EventSource(api + "/events?ticket=…")`。票据单次有效、60 秒过期、绑定会话，避免长期令牌出现在 URL 与访问日志中。

### 7.2 事件类型

```text
event: hello
data: {"session_id":"…","rev":128,"server_time":"2026-12-12T23:31:07+08:00"}

event: changed
id: 129
data: {"rev":129,"item_ids":["0193f5c2-…"],"origin_session":"…"}

event: notification
data: {"id":"…","item_id":"…","title":"牙医","body":"14:00–15:00 · 1 小时后开始","fire_at":"…","level":"time_sensitive","actions":["complete","snooze"]}

: ping
```

| 事件 | 接收方 | 说明 |
| --- | --- | --- |
| `hello` | 所有连接 | 连接建立后首条，客户端据 `rev` 判断是否需要补拉 |
| `changed` | 所有连接 | 数据变更；`origin_session` 为自己时可跳过（已乐观更新） |
| `notification` | 仅绑定了 `desktop` 通道的会话 | 桌面通知内容，客户端展示后回执 `ack` |
| `settings_changed` | 所有连接 | 时区等设置变化，客户端重新加载设置 |
| `session_revoked` | 被吊销的会话 | 客户端立即清除凭据回到登录页 |
| `: ping` | 所有连接 | 每 25 秒注释心跳，防代理断开 |

断线重连：客户端指数退避（1s → 2s → … → 60s 上限，加随机抖动）；浏览器重连时重新申请票据；重连成功后若 `hello.rev` > 本地 `rev` 则补拉 `/sync`。

## 8. 通知与通道

### 8.1 通道对象

```json
{
  "id": "…",
  "type": "bark",
  "name": "我的 iPhone",
  "enabled": true,
  "config": {
    "server": "https://api.day.app",
    "device_key": "abcd…wxyz",
    "level": "time_sensitive",
    "sound": "minuet",
    "group": "DoToDo",
    "icon": null,
    "encryption": null
  },
  "session_id": null,
  "last_delivery": { "at": "…", "ok": true, "error": null },
  "created_at": "…"
}
```

- `device_key` 与加密密钥在响应中脱敏（只显示首尾 4 位）；修改时不传则保持原值。
- `type: "desktop"` 的通道由 Windows 客户端登录后自动创建并绑定 `session_id`；会话吊销时通道自动禁用。
- `type: "webhook"`（预留）：`{ "url": "...", "secret": "..." }`，HMAC 签名 POST。

### 8.2 `POST /channels/{id}/test`

同步发送一条“DoToDo 测试通知”，返回 `{ "ok": true, "latency_ms": 312 }` 或 `502 upstream_failed`（附上游错误信息）。

### 8.3 通知回执与稍后提醒

```json
// POST /notifications/{id}/ack
{ "channel_id": "…", "action": "shown" }      // shown | clicked | dismissed
// POST /notifications/{id}/snooze
{ "minutes": 10 }                             // 在条目上新增一条一次性 at 型提醒
```

“完成”操作直接调用 `POST /items/{item_id}/complete`。

## 9. 设置

### `GET /settings`

```json
{
  "timezone": "Asia/Shanghai",
  "week_start": 1,
  "all_day_reminder_time": "09:00",
  "default_reminders": {
    "todo_datetime": [ { "type": "before", "minutes": 0 } ],
    "todo_date": [],
    "event_timed": [ { "type": "before", "minutes": 15 } ],
    "event_all_day": [ { "type": "before", "minutes": 0 } ]
  },
  "quiet_hours": { "enabled": false, "start": "23:00", "end": "07:30", "allow_critical": true },
  "web_base_url": "https://todo.example.com",
  "updated_at": "…"
}
```

`web_base_url` 用于在 Bark 通知中附带“点击打开条目”的链接：`{web_base_url}/item/{id}`。

## 10. 限流与配额

| 范围 | 限制 |
| --- | --- |
| `POST /auth/login` | 每 IP 5 分钟 10 次失败 → 锁定递增（5 分钟起，最长 1 小时） |
| 已鉴权请求 | 每令牌 600 次/分钟（令牌桶） |
| `POST /channels/{id}/test` | 每通道 10 次/分钟 |
| 请求体 | 最大 256KB；`title` ≤ 500 字符、`notes` ≤ 20,000 字符、`tags` ≤ 20 个 |
| SSE 连接 | 每会话最多 3 条并发连接，超出时关闭最旧的 |

## 11. curl 速查

```bash
API=https://api.todo.example.com/api/v1

# 登录
TOKEN=$(curl -s $API/auth/login -H 'Content-Type: application/json' \
  -d '{"password":"…","device":{"name":"bash","kind":"cli"}}' | jq -r .token)

# 新建无日期待办
curl -s $API/items -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"title":"买牛奶"}'

# 新建指定日期的待办
curl -s $API/items -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"title":"交周报","schedule":{"type":"date","date":"2026-12-18"}}'

# 快速创建
curl -s $API/items/quick -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"text":"后天上午10点 体检"}'

# 今天视图
curl -s "$API/items?view=today" -H "Authorization: Bearer $TOKEN"
```
