# 03 · 数据模型

## 1. 领域概念

```mermaid
erDiagram
  ITEM ||--o{ REMINDER : has
  ITEM ||--o{ ITEM_TAG : tagged
  REMINDER ||--o| NOTIFICATION : fires
  NOTIFICATION ||--o{ DELIVERY : "fan-out"
  CHANNEL ||--o{ DELIVERY : receives
  SESSION ||--o| CHANNEL : "binds (desktop)"
  SESSION ||--o{ IDEMPOTENCY_KEY : owns

  ITEM {
    uuid id
    enum kind "todo | event"
    string title
    string notes
    enum status "open | done"
    schedule schedule "nullable"
    int priority
    string sort_key
    int version
    int rev
  }
  REMINDER {
    uuid id
    enum trigger "before | at"
    timestamp fire_at
    enum state "pending | fired | missed | cancelled"
  }
  NOTIFICATION {
    uuid id
    string title
    string body
    enum level
  }
  DELIVERY {
    enum state "queued | sent | acked | failed | expired"
    int attempts
  }
  CHANNEL {
    uuid id
    enum type "bark | desktop | webhook"
    json config
    bool enabled
  }
  SESSION {
    uuid id
    bytes token_hash
    enum kind "web | win | cli | api"
    timestamp expires_at
  }
```

| 概念 | 说明 |
| --- | --- |
| **Item 条目** | 统一承载“待办（todo）”与“日程（event）”。两者共用一张表，差异只在 `kind` 与允许的日期形态，便于在同一列表中混排 |
| **Schedule 日期** | 条目的时间属性，可为空（不指定日期） |
| **Reminder 提醒** | 条目上的触发规则；服务端计算出绝对触发时刻 `fire_at` |
| **Notification 通知** | 一次提醒触发产生的一条通知内容 |
| **Delivery 投递** | 一条通知在某个通道上的投递记录（状态、重试） |
| **Channel 通道** | 通知目的地：某台 iPhone（Bark）、某台 Windows 电脑（desktop） |
| **Session 会话** | 一个已登录设备或一个 API 令牌 |

## 2. 协议类型（`dotodo-protocol`）

```rust
// DoToDo-shared/crates/dotodo-protocol/src/item.rs（节选）
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind { Todo, Event }

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus { Open, Done }

/// 条目日期。`Option<Schedule>` 为 None 表示“不指定日期”。
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Schedule {
    /// 待办：当天截止；日程：全天
    Date { date: CivilDate },
    /// 日程：多天全天（end 含当天）
    DateRange { start: CivilDate, end: CivilDate },
    /// 待办：具体截止时刻；日程：时间点
    Datetime { at: Timestamp, #[serde(default)] tz: Option<TzName> },
    /// 日程：起止时间
    TimeRange { start: Timestamp, end: Timestamp, #[serde(default)] tz: Option<TzName> },
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Trigger {
    Before { minutes: u32 },   // 0..=40320（28 天）
    At { at: Timestamp },
}

pub struct Item {
    pub id: ItemId,
    pub kind: ItemKind,
    pub title: String,
    pub notes: String,
    pub status: ItemStatus,
    pub schedule: Option<Schedule>,
    pub reminders: Vec<Reminder>,
    pub priority: Priority,         // 0 无 / 1 低 / 2 中 / 3 高
    pub tags: Vec<String>,
    pub sort_key: SortKey,
    pub completed_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub version: u32,
    pub rev: u64,
}

/// 纯函数校验，客户端提交前与服务端入库前都调用同一份代码。
pub fn validate_new_item(input: &NewItem) -> Result<(), ValidationError>;
```

`CivilDate`、`Timestamp`、`TzName` 是对 `jiff::civil::Date`、`jiff::Timestamp`、IANA 名称字符串的 newtype 封装，序列化格式固定，保证 wasm 与 native 一致。

## 3. 日期语义（核心）

### 3.1 形态与条目类型矩阵

| schedule | todo | event | 列表中显示 | 归属日期 |
| --- | :---: | :---: | --- | --- |
| `null`（不指定） | ✅ | ❌ | “无日期”，进收件箱 | 无 |
| `date` | ✅ 截止日 | ✅ 全天 | `12月18日` / `全天` | `date` |
| `date_range` | ❌ | ✅ | `12月24日–26日` | `start..=end` 每一天 |
| `datetime` | ✅ 截止时刻 | ✅ 时间点 | `15:00` | `at` 在 `tz` 中的日期 |
| `time_range` | ❌ | ✅ | `14:00–15:00` | `start..=end` 覆盖的日期 |

### 3.2 时区规则

- **仅日期型（`date` / `date_range`）是“浮动”的**：表示日历上的那一天，与时区无关。用户把设置时区从上海改为东京，“12 月 18 日”仍是 12 月 18 日。
- **时间型（`datetime` / `time_range`）是“绝对”的**：存储 UTC 时刻 + 创建时的 `tz`。改时区后时刻不变，显示随之换算。
- 服务端始终以**设置中的时区**计算“今天”、“逾期”、分组，并在 `GET /items` 中返回 `today`，客户端不依赖本机时区做业务判断（只做显示格式化）。

### 3.3 逾期与过去

| 条目 | 规则 |
| --- | --- |
| 待办 `date` | 未完成且 `date < today` → 逾期（红色日期），出现在“今天”视图顶部 |
| 待办 `datetime` | 未完成且 `at < now` → 逾期 |
| 待办 `null` | 永不逾期 |
| 日程 | 不存在“逾期”；结束后在当天视图中灰显，次日不再出现在“今天” |

### 3.4 提醒触发时刻 `fire_at` 计算

```text
base(item) =
  date        → date        @ settings.all_day_reminder_time（在 settings.timezone）
  date_range  → start       @ settings.all_day_reminder_time
  datetime    → at
  time_range  → start
  null        → 无（只允许 at 型提醒）

fire_at =
  Before{minutes} → base(item) - minutes
  At{at}          → at
```

- 新建/修改后若 `fire_at <= now`，提醒状态直接置为 `missed`（不发送，界面灰显“已过”）。
- 修改设置中的时区或全天提醒时间时，重算所有 `pending` 且依赖 `all_day_reminder_time` 的提醒。
- 完成条目 → 其 `pending` 提醒置为 `cancelled`；取消完成 → 对 `fire_at > now` 的提醒恢复 `pending`。
- 静默时段（quiet hours）**不改变** `fire_at`，而是在投递阶段决定延后（见 [07-notifications](07-notifications.md)）。

### 3.5 条目生命周期

```mermaid
stateDiagram-v2
  [*] --> Open: 创建
  Open --> Done: complete
  Done --> Open: reopen
  Open --> Deleted: delete
  Done --> Deleted: delete
  Deleted --> Open: restore（原状态为 open）
  Deleted --> Done: restore（原状态为 done）
  Deleted --> Purged: 30 天后自动清除
  Purged --> [*]: 保留墓碑 90 天供同步
```

## 4. 排序键（分数索引）

- `sort_key` 为 base62 字符串，按字典序排序（算法同 “fractional indexing”），实现放在 `dotodo-protocol::sort_key`，前后端共用。
- 插入到 A 与 B 之间：`key_between(A, B)`，只修改被移动的那一条记录，不需要重排整列。
- 新建条目默认放在所属列表末尾：`key_between(last, None)`。
- 键长超过 50 字符时（极端频繁插入），服务端后台对该列表重新均匀分配键（产生一次 `rev` 变更）。

## 5. SQLite 表结构

数据库文件：`<data_dir>/dotodo.db`，PRAGMA：`journal_mode=WAL`、`synchronous=NORMAL`、`foreign_keys=ON`、`busy_timeout=5000`。时间统一存 **Unix 毫秒（UTC）整数**，日期存 `TEXT 'YYYY-MM-DD'`。

```sql
-- migrations/0001_init.sql

-- 全局键值：current_rev、min_available_rev、password_epoch、schema 信息等
CREATE TABLE kv (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
INSERT INTO kv(key, value) VALUES ('current_rev', '0'), ('min_available_rev', '0'), ('password_epoch', '1');

CREATE TABLE items (
  id            TEXT PRIMARY KEY,                       -- UUIDv7
  kind          TEXT NOT NULL CHECK (kind IN ('todo','event')),
  title         TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 500),
  notes         TEXT NOT NULL DEFAULT '',
  status        TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','done')),
  -- 日期（schedule 展开存储）
  sched_type    TEXT CHECK (sched_type IN ('date','date_range','datetime','time_range')),
  start_date    TEXT,       -- 所有有日期的形态都填：date/date_range 原值；时间型为 tz 下的本地日期（派生，便于区间查询）
  end_date      TEXT,       -- date_range / time_range 的结束日期（派生或原值）；其他形态 = start_date
  start_at      INTEGER,    -- datetime.at / time_range.start（UTC ms）
  end_at        INTEGER,    -- time_range.end
  tz            TEXT,       -- 时间型的 IANA 时区
  priority      INTEGER NOT NULL DEFAULT 0 CHECK (priority BETWEEN 0 AND 3),
  sort_key      TEXT NOT NULL,
  completed_at  INTEGER,
  deleted_at    INTEGER,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  version       INTEGER NOT NULL DEFAULT 1,
  rev           INTEGER NOT NULL,
  CHECK ((sched_type IS NULL) = (start_date IS NULL)),
  CHECK (kind = 'todo' OR sched_type IS NOT NULL),
  CHECK (sched_type NOT IN ('date_range','time_range') OR kind = 'event')
);
CREATE INDEX idx_items_rev        ON items(rev);
CREATE INDEX idx_items_dates      ON items(start_date, end_date) WHERE deleted_at IS NULL;
CREATE INDEX idx_items_inbox      ON items(sort_key)
  WHERE deleted_at IS NULL AND sched_type IS NULL AND status = 'open';
CREATE INDEX idx_items_done       ON items(completed_at) WHERE status = 'done' AND deleted_at IS NULL;
CREATE INDEX idx_items_deleted    ON items(deleted_at) WHERE deleted_at IS NOT NULL;

CREATE TABLE item_tags (
  item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  tag     TEXT NOT NULL CHECK (length(tag) BETWEEN 1 AND 32),
  PRIMARY KEY (item_id, tag)
);
CREATE INDEX idx_item_tags_tag ON item_tags(tag);

-- 全文搜索（trigram 分词对中文友好；少于 3 个字符的查询回退到 LIKE）
CREATE VIRTUAL TABLE items_fts USING fts5(title, notes, content='items', content_rowid='rowid', tokenize='trigram');
-- 触发器 items_ai / items_ad / items_au 同步 FTS（略）

-- 永久清除后的墓碑，供增量同步告知客户端删除
CREATE TABLE tombstones (
  item_id    TEXT PRIMARY KEY,
  rev        INTEGER NOT NULL,
  purged_at  INTEGER NOT NULL
);
CREATE INDEX idx_tombstones_rev ON tombstones(rev);

CREATE TABLE reminders (
  id            TEXT PRIMARY KEY,
  item_id       TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  trigger_type  TEXT NOT NULL CHECK (trigger_type IN ('before','at')),
  minutes       INTEGER CHECK (minutes BETWEEN 0 AND 40320),
  at            INTEGER,
  fire_at       INTEGER,
  state         TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending','fired','missed','cancelled')),
  is_snooze     INTEGER NOT NULL DEFAULT 0,
  created_at    INTEGER NOT NULL,
  CHECK ((trigger_type = 'before') = (minutes IS NOT NULL)),
  CHECK ((trigger_type = 'at') = (at IS NOT NULL))
);
CREATE INDEX idx_reminders_due  ON reminders(fire_at) WHERE state = 'pending';
CREATE INDEX idx_reminders_item ON reminders(item_id);

CREATE TABLE sessions (
  id              TEXT PRIMARY KEY,
  token_hash      BLOB NOT NULL UNIQUE,           -- SHA-256(token)，不存明文
  kind            TEXT NOT NULL CHECK (kind IN ('web','win','cli','api')),
  name            TEXT NOT NULL,
  platform        TEXT,
  created_at      INTEGER NOT NULL,
  last_seen_at    INTEGER NOT NULL,
  last_ip         TEXT,
  expires_at      INTEGER,                        -- NULL = 永不过期（仅 api）
  revoked_at      INTEGER,
  password_epoch  INTEGER NOT NULL                -- 改密码后旧会话全部失效
);

CREATE TABLE channels (
  id          TEXT PRIMARY KEY,
  type        TEXT NOT NULL CHECK (type IN ('bark','desktop','webhook')),
  name        TEXT NOT NULL,
  enabled     INTEGER NOT NULL DEFAULT 1,
  config      TEXT NOT NULL,                      -- JSON；敏感字段经服务端密钥加密（见 09-security）
  session_id  TEXT REFERENCES sessions(id) ON DELETE SET NULL,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
);
CREATE UNIQUE INDEX idx_channels_desktop_session ON channels(session_id) WHERE type = 'desktop';

CREATE TABLE notifications (
  id           TEXT PRIMARY KEY,
  item_id      TEXT REFERENCES items(id) ON DELETE SET NULL,
  reminder_id  TEXT UNIQUE,                       -- 一条提醒只产生一条通知（去重）
  title        TEXT NOT NULL,
  body         TEXT NOT NULL,
  level        TEXT NOT NULL CHECK (level IN ('passive','active','time_sensitive','critical')),
  fire_at      INTEGER NOT NULL,
  created_at   INTEGER NOT NULL
);
CREATE INDEX idx_notifications_created ON notifications(created_at);

CREATE TABLE deliveries (
  id               TEXT PRIMARY KEY,
  notification_id  TEXT NOT NULL REFERENCES notifications(id) ON DELETE CASCADE,
  channel_id       TEXT NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
  state            TEXT NOT NULL CHECK (state IN ('queued','sent','acked','failed','expired')),
  attempts         INTEGER NOT NULL DEFAULT 0,
  next_attempt_at  INTEGER,
  last_error       TEXT,
  updated_at       INTEGER NOT NULL,
  UNIQUE (notification_id, channel_id)
);
CREATE INDEX idx_deliveries_queue ON deliveries(next_attempt_at) WHERE state = 'queued';

CREATE TABLE settings (
  id          INTEGER PRIMARY KEY CHECK (id = 1),
  data        TEXT NOT NULL,                      -- JSON，结构见 02-api §9
  updated_at  INTEGER NOT NULL
);

CREATE TABLE idempotency_keys (
  session_id       TEXT NOT NULL,
  key              TEXT NOT NULL,
  request_hash     BLOB NOT NULL,
  response_status  INTEGER NOT NULL,
  response_body    TEXT NOT NULL,
  created_at       INTEGER NOT NULL,
  PRIMARY KEY (session_id, key)
);
```

## 6. 变更序号 `rev` 机制

```text
BEGIN IMMEDIATE;
  UPDATE kv SET value = CAST(value AS INTEGER) + 1 WHERE key = 'current_rev' RETURNING value;  -- => r
  INSERT/UPDATE items SET ..., rev = r, version = version + 1, updated_at = now WHERE id = ?;
  -- 同事务内维护 reminders / item_tags
COMMIT;
→ 事务提交后向 EventHub 广播 changed{rev: r}
```

- SQLite 单写者 + `BEGIN IMMEDIATE`，天然保证 `rev` 严格递增且与提交顺序一致。
- 增量同步：`SELECT … FROM items WHERE rev > :since ORDER BY rev LIMIT :n`，并 `UNION` 墓碑表。
- 清理任务每日运行：删除 30 天前软删除的条目 → 写入墓碑；删除 90 天前的墓碑 → 更新 `min_available_rev`。

## 7. 数据保留策略

| 数据 | 保留 |
| --- | --- |
| 软删除条目 | 30 天后永久清除 |
| 墓碑 | 90 天 |
| 通知与投递记录 | 30 天 |
| 幂等键 | 24 小时 |
| 已吊销/过期会话 | 30 天后删除记录 |
| 已触发/已取消提醒 | 随条目保留（显示历史），条目清除时级联删除 |

## 8. 迁移规范

- `sqlx migrate`，文件名 `NNNN_描述.sql`，只增不改；服务启动时自动执行（可用 `--no-migrate` 关闭）。
- 每次迁移前自动备份数据库到 `<data_dir>/backups/pre-migrate-<version>-<时间>.db`。
- 破坏性变更（删列）分两版完成：先停止读写旧列，下一版再删除。
