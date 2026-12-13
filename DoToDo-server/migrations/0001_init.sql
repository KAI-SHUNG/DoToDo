-- 0001_init.sql: Core DoToDo schema

CREATE TABLE IF NOT EXISTS kv (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
INSERT OR IGNORE INTO kv(key, value) VALUES
  ('current_rev', '0'),
  ('min_available_rev', '0'),
  ('password_epoch', '1');

CREATE TABLE IF NOT EXISTS items (
  id            TEXT PRIMARY KEY,
  kind          TEXT NOT NULL CHECK (kind IN ('todo','event')),
  title         TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 500),
  notes         TEXT NOT NULL DEFAULT '',
  status        TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','done')),
  sched_type    TEXT CHECK (sched_type IN ('date','date_range','datetime','time_range')),
  start_date    TEXT,
  end_date      TEXT,
  start_at      INTEGER,
  end_at        INTEGER,
  tz            TEXT,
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
CREATE INDEX IF NOT EXISTS idx_items_rev     ON items(rev);
CREATE INDEX IF NOT EXISTS idx_items_dates   ON items(start_date, end_date) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_items_inbox   ON items(sort_key)
  WHERE deleted_at IS NULL AND sched_type IS NULL AND status = 'open';
CREATE INDEX IF NOT EXISTS idx_items_done    ON items(completed_at) WHERE status = 'done' AND deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_items_deleted ON items(deleted_at) WHERE deleted_at IS NOT NULL;

CREATE TABLE IF NOT EXISTS item_tags (
  item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  tag     TEXT NOT NULL CHECK (length(tag) BETWEEN 1 AND 32),
  PRIMARY KEY (item_id, tag)
);
CREATE INDEX IF NOT EXISTS idx_item_tags_tag ON item_tags(tag);

CREATE TABLE IF NOT EXISTS tombstones (
  item_id    TEXT PRIMARY KEY,
  rev        INTEGER NOT NULL,
  purged_at  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_tombstones_rev ON tombstones(rev);

CREATE TABLE IF NOT EXISTS reminders (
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
CREATE INDEX IF NOT EXISTS idx_reminders_due  ON reminders(fire_at) WHERE state = 'pending';
CREATE INDEX IF NOT EXISTS idx_reminders_item ON reminders(item_id);

CREATE TABLE IF NOT EXISTS sessions (
  id              TEXT PRIMARY KEY,
  token_hash      BLOB NOT NULL UNIQUE,
  kind            TEXT NOT NULL CHECK (kind IN ('web','win','cli','api')),
  name            TEXT NOT NULL,
  platform        TEXT,
  created_at      INTEGER NOT NULL,
  last_seen_at    INTEGER NOT NULL,
  last_ip         TEXT,
  expires_at      INTEGER,
  revoked_at      INTEGER,
  password_epoch  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS channels (
  id          TEXT PRIMARY KEY,
  type        TEXT NOT NULL CHECK (type IN ('bark','desktop','webhook')),
  name        TEXT NOT NULL,
  enabled     INTEGER NOT NULL DEFAULT 1,
  config      TEXT NOT NULL,
  session_id  TEXT REFERENCES sessions(id) ON DELETE SET NULL,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_channels_desktop_session
  ON channels(session_id) WHERE type = 'desktop';

CREATE TABLE IF NOT EXISTS notifications (
  id           TEXT PRIMARY KEY,
  item_id      TEXT REFERENCES items(id) ON DELETE SET NULL,
  reminder_id  TEXT UNIQUE,
  title        TEXT NOT NULL,
  body         TEXT NOT NULL,
  level        TEXT NOT NULL CHECK (level IN ('passive','active','time_sensitive','critical')),
  fire_at      INTEGER NOT NULL,
  created_at   INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_notifications_created ON notifications(created_at);

CREATE TABLE IF NOT EXISTS deliveries (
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
CREATE INDEX IF NOT EXISTS idx_deliveries_queue ON deliveries(next_attempt_at) WHERE state = 'queued';

CREATE TABLE IF NOT EXISTS settings (
  id          INTEGER PRIMARY KEY CHECK (id = 1),
  data        TEXT NOT NULL,
  updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS idempotency_keys (
  session_id       TEXT NOT NULL,
  key              TEXT NOT NULL,
  request_hash     BLOB NOT NULL,
  response_status  INTEGER NOT NULL,
  response_body    TEXT NOT NULL,
  created_at       INTEGER NOT NULL,
  PRIMARY KEY (session_id, key)
);
