# DoToDo-server

DoToDo 后端服务单二进制程序：提供 `/api/v1` REST 与 SSE 接口、SQLite 持久化存储、提醒调度器与多通道通知投递（Bark / Desktop / Webhook）。

## 快速开始

```bash
# 生成访问密码的 Argon2id 哈希
cargo run -- hash-password

# 导出 OpenAPI 契约到 DoToDo-shared/api/openapi.json
cargo run -- openapi --out ../DoToDo-shared/api/openapi.json

# 校验配置
cargo run -- check-config --config config/dotodo-server.example.toml

# 启动服务
DOTODO_AUTH__PASSWORD_HASH='$argon2id$...' cargo run -- serve --port 8081
```
