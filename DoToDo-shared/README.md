# DoToDo-shared

`DoToDo-shared` 是 DoToDo 三个独立应用（`DoToDo-server`、`DoToDo-web`、`DoToDo-win`）唯一共享的公共组件目录。

## 组件说明

- `crates/dotodo-protocol`：协议 DTO、强类型 ID、时间封装、错误码、校验函数、分数索引与视图筛选排序（零 IO，支持 native 与 `wasm32-unknown-unknown`）。
- `crates/dotodo-quickadd`：零正则中英文自然语言快速添加解析器（前后端共用）。
- `crates/dotodo-client`：基于 `/api/v1` 的无状态客户端（`native` / `wasm` 双传输层，支持 Mock `Transport`）。
- `crates/dotodo-ui`：基于 Leptos 的受控 UI 组件与 `Backend` 抽象（无平台 API）。
- `assets/`：设计令牌 `tokens.css`、组件基础样式 `components.css` 与 Lucide 线框 SVG 图标。
- `api/`：由 `dotodo-server openapi` 导出的 OpenAPI 3.1 契约及变更日志。

## 依赖边界

1. 仅允许单向依赖：应用 → `DoToDo-shared`，`DoToDo-shared` 绝不引用任何应用目录。
2. `DoToDo-server` 只引入 `dotodo-protocol` 与 `dotodo-quickadd`。
3. `dotodo-protocol` 与 `dotodo-quickadd` 禁止引入 `regex`、`tokio`、`sqlx` 等重依赖。

## 本地验证

```bash
cd DoToDo-shared
cargo test
cargo check -p dotodo-protocol -p dotodo-quickadd --target wasm32-unknown-unknown
```
