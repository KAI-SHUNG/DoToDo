# DoToDo-web

DoToDo 网页端（Leptos WASM SPA）与极轻量静态托管服务 `dotodo-web-host`（默认监听 `8080`）。

## 开发与构建

```bash
# 1. 安装 WASM 编译目标与 Trunk（首次）
rustup target add wasm32-unknown-unknown
cargo install trunk

# 2. 本地开发（热重载，代理 /api 到本机 DoToDo-server:8081）
cd app && trunk serve --port 8080 --proxy-backend=http://127.0.0.1:8081/api/

# 3. 生产构建与启动静态托管服务
cd app && trunk build --release
cd ../host && cargo run -- --port 8080 --dist ../app/dist --api-base https://api.todo.example.com/api/v1
```
