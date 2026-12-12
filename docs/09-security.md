# 09 · 鉴权与安全设计

需求明确要求**“简单纯密码鉴权且浏览器缓存凭据”**。方案在“零配置复杂度、无需账号体系”的前提下，尽量把密码保护、令牌防泄漏、防暴力破解与客户端凭据隔离做到位。

## 1. 纯密码鉴权流程

```mermaid
sequenceDiagram
  participant C as 客户端（Web / Win / CLI）
  participant S as dotodo-server
  participant DB as SQLite

  C->>S: POST /api/v1/auth/login { password, device }
  S->>S: 1. 按客户端真实 IP 检查登录限流
  S->>S: 2. Argon2id 恒定时间校验 password vs password_hash
  alt 密码错误
    S->>S: 记录失败计数；递增锁定窗口
    S-->>C: 401 invalid_password（或 429 + Retry-After）
  else 密码正确
    S->>S: 生成 32 字节加密随机令牌：dtd_s_<base64url>
    S->>DB: 写入 sessions（只存 SHA-256(token)、expires_at、password_epoch）
    S-->>C: 200 { token, session }
  end
  Note over C: Web 存 localStorage（公共设备存 sessionStorage）<br/>Win 存 Windows 凭据管理器
  C->>S: 后续请求 Authorization: Bearer dtd_s_…
  S->>DB: 查 SHA-256(token) 且未吊销、未过期、epoch 匹配
  S-->>C: 200 业务响应（距上次续期 > 1 天则自动延长 expires_at）
```

> [!NOTE]
> **与 `music-player` 挑战-响应方案的差异说明**：`music-player` 面向纯内网 HTTP 场景，在前端手写 PBKDF2 挑战响应以避开明文密码；但 DoToDo 面向**公网远程部署**，无论是否做挑战响应，令牌和日程数据都必须在 HTTPS 上传输。因此 DoToDo 直接要求对外走 HTTPS（由 Caddy 自动申请证书），密码经 TLS 传输后由服务端执行 Argon2id 校验——同时保持了统一 API 对 `curl`、iOS 快捷指令、Windows 客户端的极致友好（一行 `POST /auth/login` 即可登录）。

## 2. 密码存储与轮换

- **算法**：Argon2id（`m = 19456 KiB`、`t = 2`、`p = 1`，OWASP 推荐默认参数），每盐 16 字节随机。
- **生成**：部署时运行 `dotodo-server hash-password`，将 `$argon2id$...` 写入 `/etc/dotodo/server.toml`（权限 `0600`）或环境变量 `DOTODO_AUTH__PASSWORD_HASH`。服务端启动时若未配置密码哈希，**拒绝启动**（不内置默认弱密码）。
- **无用户名枚举**：系统只有一把密码，错误时统一返回 `401 invalid_password`。
- **密码轮换**：运行 `dotodo-server rotate-password`（或更新哈希并递增 `kv.password_epoch`），所有旧会话（不含显式保留的 API 令牌，或可选一并吊销）立即失效，所有端退回登录页。

## 3. 令牌设计

| 类型 | 前缀 | 生成 | 有效期 | 权限 |
| --- | --- | --- | --- | --- |
| 设备会话令牌 | `dtd_s_` | 32 字节 `OsRng` → base64url（无填充） | 90 天，**滑动续期**（活跃即延长） | 全部端点 |
| 长期 API 令牌 | `dtd_a_` | 同上 | 可选天数或永不过期 | 条目、同步、事件、通知、通道只读；**禁止** `/sessions`、`/tokens`、`PATCH /settings` |
| SSE 一次性票据 | `dtd_t_` | 24 字节 `OsRng` | 60 秒，**单次消费**，仅存内存 | 仅 `GET /api/v1/events?ticket=` |

关键属性：

- 数据库只保存 `SHA-256(token)`，即使数据库备份泄露也无法还原令牌登录。
- 有明确前缀（`dtd_s_` / `dtd_a_`），便于密钥扫描工具识别意外提交到仓库的凭据。
- 网页端通过 `POST /events/ticket` 换取 60 秒一次性票据连接 `EventSource`，避免长期 Bearer 令牌进入浏览器历史或反代访问日志。

## 4. 客户端凭据缓存

| 客户端 | 存储位置 | 生命周期 | 安全措施 |
| --- | --- | --- | --- |
| `DoToDo-web`（默认） | `localStorage["dotodo.auth.v1"]` | 90 天滑动续期，直至退出或吊销 | 严格 CSP（无 `unsafe-inline`）防 XSS 窃取；绑定 `api_base`；退出与 401 立即清除 |
| `DoToDo-web`（勾选“公共设备”） | `sessionStorage["dotodo.auth.v1"]` | 关闭标签页即清除 | 同样受 CSP 保护，且不写入本地快照 |
| `DoToDo-win` | Windows 凭据管理器（`keyring`） | 90 天滑动续期 | 仅 Rust 核心访问，WebView 前端永不接触明文令牌 |
| CLI / 快捷指令 | 用户自行管理（API 令牌） | 可随时在网页“设置 → API 令牌”单独吊销 | 权限隔离，不能修改设置或管理其他设备 |

> [!TIP]
> 网页端选用 `Authorization: Bearer` + `localStorage` 而非 Cookie 的原因：网页（`:8080`）与 API（`:8081`）默认分端口/分域部署，跨站 Cookie 在 iOS Safari（ITP 规则）下容易被拦截或失效；Bearer 头同时天然免疫 CSRF，且与 Windows / CLI 保持完全一致的鉴权协议。

## 5. 服务端密钥与通道敏感配置加密

- 通道表 `channels.config` 中包含 Bark `device_key`、Bark AES 密钥、Webhook `secret` 等敏感字段。
- `dotodo-server` 首次启动在 `<data_dir>/secret.key` 生成 32 字节随机主密钥（权限 `0600`，也可通过 `DOTODO_SECRET_KEY` 环境变量注入）。
- 敏感字段入库前使用 **XChaCha20-Poly1305** 加密（附带 `channel_id` 作为 AAD 防字段置换）；查询返回 API 时永远脱敏，不回传明文。

## 6. 限流与防暴力破解

| 防护层 | 策略 |
| --- | --- |
| 登录接口（按真实 IP） | 滑动窗口 5 分钟内失败 10 次 → 锁定 5 分钟；之后每次继续失败锁定翻倍（10m → 20m → 40m → 上限 60m）；成功登录清零该 IP 计数 |
| 登录接口（全局保护） | 全局每分钟最多 60 次登录校验，防止分布式暴力破解拖垮 Argon2id CPU |
| 可信代理 | 仅当连接来源命中 `server.trusted_proxies` 时才读取 `X-Forwarded-For` 最右非可信 IP；否则取直连对端 IP，防止伪造 IP 绕过限流 |
| 已鉴权接口 | 每会话令牌桶 600 req/min（突发 60）；通道测试 10 req/min |
| 请求体积与超时 | 最大 256KB；普通请求 30s 超时 |

## 7. Web 与传输安全

| 项 | 规则 |
| --- | --- |
| TLS | 对外强制 HTTPS（TLS 1.2+），Caddy 自动签发 Let's Encrypt 证书并下发 `Strict-Transport-Security: max-age=31536000` |
| CORS | `dotodo-server` 只允许 `cors.allowed_origins` 中的白名单来源（即 `DoToDo-web` 域名）；禁止通配符 `*` |
| CSP | `dotodo-web-host` 下发严格 CSP（见 [05-web §6.3](05-web.md)），禁止内联任意脚本、禁止 `frame-ancestors`、限制 `connect-src` |
| 响应头 | `X-Content-Type-Options: nosniff`、`Referrer-Policy: no-referrer`、`X-Frame-Options: DENY`；API 响应强制 `Cache-Control: no-store` |
| 日志脱敏 | `Secret<T>` 类型包装密码、令牌、Bark Key；日志中间件屏蔽 `Authorization` 头与 `ticket` 查询参数 |

## 8. 威胁模型速览

| 威胁 | 缓解措施 |
| --- | --- |
| 密码被在线猜解 | Argon2id + IP 递增锁定 + 全局登录限流 + 禁止默认弱密码 |
| 中间人窃听令牌或日程 | 强制 HTTPS（HSTS）；客户端拒绝向非 HTTPS 公网地址发送凭据（`localhost` / 私有局域网测试除外，需显式提示） |
| XSS 窃取 `localStorage` 令牌 | 严格 CSP（脚本哈希、无 `unsafe-inline`）+ Leptos 默认文本转义（禁用 `inner_html`）+ 零第三方脚本/CDN |
| CSRF 跨站操作 | API 仅认 `Authorization: Bearer`，不认 Cookie；CORS 白名单 |
| 数据库备份泄露 | 密码存 Argon2id、令牌存 SHA-256、通道密钥 XChaCha20 加密（密钥独立于 DB） |
| 某台设备丢失 | 在任意其他设备“设置 → 设备管理”一键吊销该会话，服务端立即通过 SSE 踢下线并禁用其 desktop 通道 |
| 恶意输入 / 注入 | 全程 SQLx 参数化查询；`dotodo-protocol` 统一校验长度/字符/范围；256KB 请求体上限 |
| SSRF（自建 Bark / Webhook） | 仅已鉴权用户可配；生产默认拒绝指向链路本地（`169.254.0.0/16`）与未白名单的内网地址，禁止 HTTP 重定向到私有网段 |
