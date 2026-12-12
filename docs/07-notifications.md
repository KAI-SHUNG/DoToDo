# 07 · 通知系统设计

通知系统的核心原则是**“服务端单一调度 + 多通道并行扇出 + 幂等去重”**：提醒只由 `dotodo-server` 计时并生成一次通知事件，再通过抽象通道（`Notifier` trait）并行投递到所有已启用的终端（多台 iPhone Bark、多台 Windows 浮窗、以及未来扩展的 Webhook）。

## 1. 端到端链路

```mermaid
flowchart LR
  subgraph Scheduler["dotodo-server · 调度"]
    REM["reminders 表<br/>state=pending"] --> CLAIM["claim_due_reminders()<br/>原子认领 pending→fired"]
    CLAIM --> NOTIF["notifications 表<br/>UNIQUE(reminder_id)"]
  end

  subgraph Dispatcher["dotodo-server · 投递器"]
    NOTIF --> QH{"静默时段检查"}
    QH -- "放行 / critical" --> FAN["扇出到启用通道<br/>写 deliveries(queued)"]
    QH -- "非紧急且在静默时段" --> DELAY["写 deliveries(queued)<br/>next_attempt_at = 静默结束"]
    FAN --> WORKER["投递工作池<br/>并发上限 8"]
    DELAY --> WORKER
    WORKER -- "失败且 attempts < 5" --> RETRY["指数退避重新入队"]
    RETRY --> WORKER
  end

  subgraph Channels["多端通道"]
    WORKER --> BARK["BarkNotifier<br/>HTTP POST /push"]
    WORKER --> DESK["DesktopNotifier<br/>EventHub → SSE"]
    WORKER --> HOOK["WebhookNotifier<br/>HMAC POST（预留）"]
  end

  BARK --> IOS["iPhone 1 / iPhone 2<br/>Bark App"]
  DESK --> WIN1["Windows 公司电脑<br/>WinRT Toast"]
  DESK --> WIN2["Windows 家用电脑<br/>WinRT Toast"]
```

## 2. 提醒触发与正文生成

### 2.1 触发与认领

- 调度器只依赖 `reminders.fire_at`（计算规则见 [03-data-model §3.4](03-data-model.md)）。
- 到点后单事务执行：
  1. `UPDATE reminders SET state = 'fired' WHERE state = 'pending' AND fire_at <= :now RETURNING …`
  2. 为每条认领成功的提醒在 `notifications` 表插入一行（`reminder_id` 唯一约束防止任何并发或重启导致的重复生成）。
  3. 仅当关联条目满足 `status = 'open' AND deleted_at IS NULL` 时才生成通知；若条目已完成或删除，提醒直接改写为 `cancelled`。

### 2.2 通知分级（`level`）

| `level` | 来源规则 | Bark 映射 | Windows Toast 行为 |
| --- | --- | --- | --- |
| `passive` | 低优先级（`priority = 1`）或全天待办默认提醒 | `level = "passive"`（静默入列表，不亮屏） | 静默 Toast |
| `active` | 普通待办（`priority = 0 / 2`） | `level = "active"`（亮屏+声音） | 标准 Toast |
| `time_sensitive` | 日程（`kind = event`）或高优先级（`priority = 3`） | `level = "timeSensitive"`（穿透专注模式） | 标准 Toast + 优先提示 |
| `critical` | 预留（高危/强提醒，未来显式勾选） | `level = "critical"` | 强提醒 Toast，不受静默时段拦截 |

通道自身可配置 `level_override`（例如某台备用机固定为 `passive`）。

### 2.3 文案生成（`domain::notification_text`）

纯函数生成，保证 Bark 与 Windows 看到的文案统一且简洁：

| 条目形态 | `title` | `body` 示例 |
| --- | --- | --- |
| 日程（时间区间，提前 60 分钟） | `牙医` | `14:00–15:00 · 1 小时后开始` |
| 日程（准时触发） | `周会` | `10:00–11:00 · 现在开始` |
| 待办（具体时刻，提前 15 分钟） | `交周报` | `18:00 截止 · 还有 15 分钟` |
| 待办（仅日期） | `还信用卡` | `今天截止` |
| 无日期待办（绝对时间提醒） | `给家里打电话` | `定时提醒` |
| 稍后提醒（`is_snooze = 1`） | 原标题 | `稍后提醒 · 原正文` |
| 宕机宽限内补发 | 原标题 | `原正文（延迟送达）` |

若条目有备注且长度 > 0，正文第二行截取前 60 字符附注（过滤换行）。

## 3. 通道抽象（`Notifier` trait）

```rust
// DoToDo-server/src/notify/mod.rs
#[async_trait]
pub trait Notifier: Send + Sync {
    fn channel_type(&self) -> ChannelType;
    fn validate_config(&self, raw: &serde_json::Value) -> Result<(), ValidationError>;
    async fn send(&self, ctx: &DeliveryContext) -> Result<SendOutcome, NotifyError>;
}

pub enum SendOutcome {
    /// 已投递给上游（如 Bark 返回 200）
    Sent,
    /// 已通过 SSE 推送给在线客户端，等待 ack
    PushedPendingAck,
    /// 桌面端当前离线，保持 queued 等待重连触发或到期过期
    DeferredOffline,
}

pub enum NotifyError {
    Transient(String),   // 网络超时、5xx、429 → 允许重试
    Permanent(String),   // 400、无效 device_key、通道已注销 → 立即标记 failed
}
```

扩展新通道（如 Webhook、ntfy、Telegram、SMTP）只需新增实现并注册到 `NotifierRegistry`，调度器、重试队列与数据库表无需改动。

## 4. iOS Bark 通道（`BarkNotifier`）

### 4.1 配置结构

```json
{
  "server": "https://api.day.app",
  "device_key": "你的 Bark Key（存库加密，接口返回脱敏）",
  "level": "time_sensitive",
  "sound": "minuet",
  "group": "DoToDo",
  "icon": null,
  "is_archive": true,
  "call": false,
  "encryption": null
}
```

- 支持官方 `https://api.day.app` 与用户自建 Bark 服务器（必须是 `https://`；内网自建允许通过服务端配置开启 HTTP 白名单）。
- 可添加多个 Bark 通道（例如“我的 iPhone”、“iPad”），分别独立启停。

### 4.2 请求格式

统一使用 Bark 的 `POST /push` JSON 接口，避免 `device_key` 与标题出现在 URL 路径和访问日志中：

```http
POST https://api.day.app/push
Content-Type: application/json; charset=utf-8

{
  "device_key": "<device_key>",
  "title": "牙医",
  "body": "14:00–15:00 · 1 小时后开始",
  "level": "timeSensitive",
  "group": "DoToDo",
  "isArchive": "1",
  "sound": "minuet",
  "url": "https://todo.example.com/item/0193f5c2-7a1e-7c4b-9d0e-1f2a3b4c5d6e",
  "icon": "https://todo.example.com/icons/icon-192.png"
}
```

- 点击 iOS 通知即可通过 `url` 跳回网页（或主屏幕 PWA）的 `/item/{id}` 深链，直接查看或勾选完成。
- **可选端到端加密**：当 `encryption` 配置了 `{ "algorithm": "AES-128-CBC", "key": "...", "iv": "..." }` 时，将 `{ title, body, group, url, ... }` 序列化后加密填入 `ciphertext` 字段，同时清掉外层 `title`/`body`，防止第三方 Bark 节点窥探日程内容。

### 4.3 响应判定

| Bark 响应 | 归类 | 处理 |
| --- | --- | --- |
| HTTP 200 且 JSON `code == 200` | `Sent` | 标记 `sent` |
| HTTP 400 / `code == 400`（如 device_key 无效） | `Permanent` | 标记 `failed`，不再重试；在设置页通道旁标红提示 |
| HTTP 429 / 5xx / 连接或读写超时（10s） | `Transient` | 按退避策略重试 |

## 5. Windows 桌面通道（`DesktopNotifier`）

### 5.1 生命周期与绑定

1. `DoToDo-win` 登录后调用 `POST /api/v1/channels`（`type: "desktop"`, `name: "<计算机名>"`）。
2. 服务端将其与当前 `session_id` 唯一绑定（`idx_channels_desktop_session`）；同一会话重复注册幂等返回原通道。
3. 会话被吊销或过期清理时，绑定的 desktop 通道自动置 `enabled = 0`。

### 5.2 在线推送与离线补发

- **在线时**：`DesktopNotifier` 通过 `EventHub` 向该 `session_id` 发送 `event: notification`，将投递状态置为 `sent`（或记录 `pushed_at` 等待 30s 内 `ack`）。
  - 客户端弹出 WinRT Toast 后立即回报 `POST /notifications/{id}/ack { "channel_id", "action": "shown" }` → 服务端把 `deliveries.state` 更新为 `acked`。
  - 若 30 秒内未收到 `ack`（可能发生半开连接），投递器按退避重试一次；客户端基于 `notification_id` 去重，不会重复弹窗。
- **离线时**：`DesktopPresence` 显示该会话无活跃 SSE 连接 → 返回 `DeferredOffline`，投递保持 `queued`。
  - 当该 Windows 客户端重新连上 SSE 时，服务端查询该通道下未过期的 `queued` 投递（默认 `desktop_offline_ttl_hours = 12h`）：
    - 距 `fire_at ≤ 1 小时`：逐条正常下发 `notification` 事件；
    - 距 `fire_at > 1 小时` 且关联条目仍未完成：客户端合并为一条汇总 Toast（“离线期间有 N 条待办提醒”），点击打开浮窗。
  - 超过 TTL 仍未上线 → 标记 `expired`，避免几天后开机弹出一堆过期弹窗。

## 6. 多端投递与联动

- **并行扇出**：一条提醒触发时，服务端查出所有 `enabled = 1` 的通道（例如 1 台 iPhone Bark + 2 台 Windows 电脑），各自生成一条 `deliveries` 记录并并发投递。
- **跨端状态联动**：
  - 用户在 Windows Toast 上点击“完成” → 调用 `POST /items/{id}/complete` → 服务端把条目改为已完成、取消该条目剩余未触发的提醒，并广播 `changed` 让所有打开的网页和另一台 Windows 同步勾选。
  - 用户点击“10 分钟后” → 调用 `POST /notifications/{id}/snooze { "minutes": 10 }` → 服务端为该条目新增一条 `trigger = At(now + 10m), is_snooze = 1` 的提醒，10 分钟后再次按所有启用通道提醒。
  - 用户在网页端已经勾选完成某条目，该条目的待触发提醒在完成瞬间即被取消，所有端都不会再收到打扰。

## 7. 静默时段（Quiet Hours）

当全局设置启用 `quiet_hours`（例如 `23:00`–`07:30`，按 `settings.timezone` 判断）：

| 场景 | 行为 |
| --- | --- |
| 普通提醒（`passive / active / time_sensitive`）落在静默时段 | 投递不丢弃，而是将 `deliveries.next_attempt_at` 设为静默时段结束时刻（`07:30`）；到期时若条目仍未完成则集中送达 |
| `level == critical` 且 `allow_critical == true` | 立即投递，不受静默时段限制 |
| `POST /channels/{id}/test` | 始终立即发送，不受静默时段限制 |

## 8. 重试、退避、熔断与去重

| 机制 | 规则 |
| --- | --- |
| **退避策略** | 最多 5 次：`10s → 30s → 90s → 270s → 810s`（×3 并加 ±15% 随机抖动），累计约 20 分钟 |
| **永久错误** | 如 Bark 400、无效配置，立即 `failed`，不浪费重试 |
| **单通道连续失败告警** | 某通道连续失败 ≥ 10 次后，通道状态在 `GET /channels` 中标记 `last_delivery.ok = false` 并在网页/Win 设置页高亮红点提示；不自动删除配置 |
| **三重去重** | ① `notifications.reminder_id UNIQUE`（一次提醒只建一条通知）<br>② `deliveries (notification_id, channel_id) UNIQUE`（一通知对一通道只投递一条记录）<br>③ `DoToDo-win` 本地 `cache.db` 记录最近 500 个已展示 `notification_id` |
| **并发保护** | 投递工作池限制最大并发 8、出站 HTTP 超时 10s，防止慢上游拖垮服务端 |

## 9. 可观测性

- 网页端“设置 → 通知 → 最近记录”（`GET /notifications?limit=50`）展示每条通知的时间、关联条目、各通道投递状态（已送达 / 已确认 / 队列中 / 失败及原因）。
- 每个通道旁都有“发送测试”按钮（`POST /channels/{id}/test`），即时验证 Bark Key、自建地址或 Windows Toast 是否可用。
