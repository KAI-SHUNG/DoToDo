# 11 · 部署与运维方案

目标：在一台普通 Linux VPS（1 核 512MB 内存即可）上，**10 分钟内完成远程部署**；开放网页端口与 API 端口，自动 HTTPS，支持一键备份与无感升级。

## 1. 端口与网络规划

### 方案 A：双子域 + 标准 443（推荐，最适合公网与 iOS）

Caddy 在 443 统一终止 TLS，按域名分别转发到本机两个内部端口：

| 角色 | 对外地址 | 内部监听 | 进程 |
| --- | --- | --- | --- |
| 网页端（Web / iOS） | `https://todo.example.com` | `127.0.0.1:8080` | `dotodo-web-host` |
| API 端（统一接口） | `https://api.todo.example.com` | `127.0.0.1:8081` | `dotodo-server` |

### 方案 B：直接开放两个独立端口（无子域或纯 IP / 自定义端口场景）

| 角色 | 对外端口（经 Caddy HTTPS） | 内部监听 | 进程 |
| --- | --- | --- | --- |
| 网页端口 | `:8443`（或 `:8080`） | `127.0.0.1:8080` | `dotodo-web-host` |
| API 端口 | `:8444`（或 `:8081`） | `127.0.0.1:8081` | `dotodo-server` |

> [!TIP]
> 若服务器只开放了一个对外端口（例如受防火墙限制），可在 `dotodo-web-host` 开启 `--api-proxy http://127.0.0.1:8081`（或在 Caddy 中按 `/api/*` 路径分流），网页与 API 依然是两个独立进程。

## 2. 目录与权限布局（Linux）

```text
/usr/local/bin/
├── dotodo-server          # 服务端单二进制
└── dotodo-web-host        # 网页静态托管单二进制（嵌入 dist，或配 /var/www/dotodo）

/etc/dotodo/               # root:dotodo 0750
├── server.toml            # 0640（含 Argon2id 密码哈希）
└── web.env                # 0640（网页端口与 API_BASE）

/var/lib/dotodo/           # dotodo:dotodo 0700
├── dotodo.db              # SQLite 主库（WAL）
├── secret.key             # 0600，通道敏感配置主密钥
└── backups/               # 每日自动在线备份，保留 14 份
```

创建专用低权限系统用户：

```bash
sudo useradd --system --no-create-home --shell /usr/sbin/nologin dotodo
sudo install -d -o dotodo -g dotodo -m 0700 /var/lib/dotodo
sudo install -d -o root -g dotodo -m 0750 /etc/dotodo
```

## 3. systemd 部署（推荐裸机方式）

### 3.1 `dotodo-server.service`

```ini
[Unit]
Description=DoToDo API & Reminder Server
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=dotodo
Group=dotodo
ExecStart=/usr/local/bin/dotodo-server serve --config /etc/dotodo/server.toml
Restart=on-failure
RestartSec=3
TimeoutStopSec=15

# 最小权限沙箱
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/var/lib/dotodo
CapabilityBoundingSet=
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX

[Install]
WantedBy=multi-user.target
```

### 3.2 `dotodo-web.service`

```ini
[Unit]
Description=DoToDo Web Static Host
After=network-online.target

[Service]
Type=simple
User=dotodo
Group=dotodo
EnvironmentFile=/etc/dotodo/web.env
ExecStart=/usr/local/bin/dotodo-web-host
Restart=on-failure
RestartSec=3

NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
CapabilityBoundingSet=
RestrictAddressFamilies=AF_INET AF_INET6

[Install]
WantedBy=multi-user.target
```

`/etc/dotodo/web.env` 示例：

```bash
DOTODO_WEB_BIND=127.0.0.1
DOTODO_WEB_PORT=8080
DOTODO_WEB_API_BASE=https://api.todo.example.com/api/v1
```

### 3.3 首次初始化命令

```bash
# 1. 生成密码哈希并写入 /etc/dotodo/server.toml
dotodo-server hash-password

# 2. 校验配置
sudo -u dotodo dotodo-server check-config --config /etc/dotodo/server.toml

# 3. 启用两个独立服务
sudo systemctl daemon-reload
sudo systemctl enable --now dotodo-server dotodo-web
sudo systemctl status dotodo-server dotodo-web
```

## 4. Caddy 反向代理（自动 HTTPS + SSE 无缓冲）

```caddyfile
todo.example.com {
    reverse_proxy 127.0.0.1:8080
}

api.todo.example.com {
    # SSE 必须关闭缓冲，flush_interval -1 保证事件零延迟下发
    reverse_proxy 127.0.0.1:8081 {
        flush_interval -1
        header_up X-Forwarded-For {remote_host}
    }
}
```

若使用 Nginx，务必为 `/api/v1/events` 配置 `proxy_buffering off;`、`proxy_cache off;`、`proxy_read_timeout 3600s;`、`proxy_http_version 1.1;`、`proxy_set_header Connection "";`。

## 5. Docker Compose 部署（可选）

每个应用独立镜像，不把网页和服务端打进同一个容器：

```yaml
services:
  dotodo-server:
    image: ghcr.io/<org>/dotodo-server:1
    restart: unless-stopped
    volumes:
      - ./data:/var/lib/dotodo
      - ./server.toml:/etc/dotodo/server.toml:ro
    ports:
      - "127.0.0.1:8081:8081"
    healthcheck:
      test: ["CMD", "/usr/local/bin/dotodo-server", "check-config", "--config", "/etc/dotodo/server.toml"]
      interval: 30s
      timeout: 5s
      retries: 3

  dotodo-web:
    image: ghcr.io/<org>/dotodo-web:1
    restart: unless-stopped
    environment:
      DOTODO_WEB_BIND: "0.0.0.0"
      DOTODO_WEB_PORT: "8080"
      DOTODO_WEB_API_BASE: "https://api.todo.example.com/api/v1"
    ports:
      - "127.0.0.1:8080:8080"

  caddy:
    image: caddy:2-alpine
    restart: unless-stopped
    ports:
      - "80:80"
      - "443:443"
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - caddy_data:/data
      - caddy_config:/config

volumes:
  caddy_data:
  caddy_config:
```

## 6. 备份、恢复与升级

### 6.1 备份与恢复

- **自动备份**：`dotodo-server` 每日 `04:10` 调用 SQLite 在线备份 API（`VACUUM INTO` 或 `sqlite3_backup`），写入 `/var/lib/dotodo/backups/dotodo-YYYYMMDD.db`，自动保留最近 14 份。
- **手动热备**：`sudo -u dotodo dotodo-server backup --config /etc/dotodo/server.toml --out /tmp/dotodo.db`（服务运行中安全执行，不锁死写入）。
- **异地备份**：配合 `restic` / `rclone` 同步 `backups/` 与 `secret.key`（切记单独加密保管 `secret.key`，否则恢复后 Bark Key 无法解密）。
- **恢复**：`systemctl stop dotodo-server` → 替换 `dotodo.db`（删除旧 `-wal` / `-shm`）→ `systemctl start dotodo-server`。

### 6.2 独立升级

得益于解耦架构，三个应用可按任意顺序独立升级：

| 目标 | 升级方式 | 影响 |
| --- | --- | --- |
| `DoToDo-server` | 替换二进制 → `systemctl restart dotodo-server`（自动先备份再迁移） | 中断 < 2 秒，客户端 SSE 自动重连补同步；旧会话保留 |
| `DoToDo-web` | 替换 `dotodo-web-host`（或更新 `dist/`）→ `systemctl restart dotodo-web` | API 与提醒零中断；用户刷新即用新版 |
| `DoToDo-win` | 运行新版本 NSIS 安装包（或应用内更新） | 自动覆盖安装，保留凭据管理器令牌与 `%APPDATA%\DoToDo\settings.toml` |

## 7. 监控与排查

| 检查项 | 方式 |
| --- | --- |
| 存活 / 就绪 | `GET /api/v1/healthz`（200）、`GET /api/v1/readyz`（检查 SQLite 读写） |
| 实时日志 | `journalctl -u dotodo-server -f`、`journalctl -u dotodo-web -f` |
| 提醒未送达排查 | 网页“设置 → 通知 → 最近记录”看 `deliveries.state` 与 `last_error`；点“发送测试”复现 |
| 外部探活 | 可选 Uptime Kuma 监控 `https://api.todo.example.com/api/v1/readyz` 与 `https://todo.example.com/config.json` |
