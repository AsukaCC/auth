# 项目开发指南

本文件适用于整个仓库。Auth Center 使用 React、TypeScript、Rust 和 SQLite；界面和用户提示默认使用简体中文。

## 项目结构

- `rust/auth-server`：Axum 认证 API、SQLite 工作线程、SMTP/OAuth、管理和静态托管。
- `rust/auth-core`：主密钥、密码学、持久化、单实例锁、结构 4 迁移和备份。
- `rust/deploy-agent`：独立 Unix socket 代理、发布检查和持久化任务。仅此服务持有 Docker 权限。
- `rust/authctl`：宿主机离线安装、升级、恢复、兼容切换及发布打包。

以下 Go 模块为 1.x 兼容基准与测试夹具，不得纳入生产镜像或作为回退目标。

- `cmd/server/main.go`：服务入口、环境变量和 HTTP 服务生命周期。
- `internal/auth/store.go`：SQLite 表结构、持久化、主密钥和加密工具。
- `internal/auth/http.go`：路由、认证中间件、Origin 检查和限流。
- `internal/auth/account.go`：控制台登录、密码、会话、TOTP 和审计。
- `internal/auth/apps.go`：应用归属、API Key、第三方接口和用户角色。
- `internal/auth/recovery.go`：SMTP、邮件找回和管理员申诉处理。
- `internal/auth/auth_test.go`：基于临时数据库和 httptest 的行为测试。
- `internal/auth/bootstrap_test.go`、`cmd/server/main_test.go`：管理员初始化和 dotenv 加载测试。
- `web/src/main.tsx`：React 页面、表单、弹窗和 API 调用。
- `web/src/style.css`：界面样式和响应式布局。
- `Dockerfile`、`compose.yaml`、`.env.docker.example`：容器构建与部署。
- `VERSION`：Rust 发布版本；`rust/auth-core/src/lib.rs` 定义当前结构兼容版本。
- `README.md`：启动、接口约定、部署和数据备份说明。

## 常用命令

```sh
# 首次开发：复制 .env.example 为 .env，填写 AUTH_ADMIN_EMAIL 和 AUTH_ADMIN_PASSWORD。
# 然后分别在两个终端运行
make dev
cd web && npm ci && npm run dev

# 后端检查，在仓库根目录运行
make test-rust
go test ./...
go vet ./...

# 修改认证、并发或共享状态后执行
go test -race ./...

# 前端类型检查与生产构建
cd web && npm run build

# 构建本机二进制和前端
make build

# Docker 配置检查与部署
# 首次部署先复制 .env.docker.example 为 .env 并填写管理员配置。
docker compose config --quiet
docker compose up -d --build --wait
docker compose ps

# 离线包与隔离 Docker 发布测试（测试工具额外需要 Python 3.12+）
make release
python3 scripts/test_rust_bundle.py target/debug/authctl auth-center:2.0.0-amd64 auth-center-deploy-agent:2.0.0-amd64
```

开发地址为 `http://127.0.0.1:5173`，Rust 默认监听 `127.0.0.1:8080`。Vite 代理 `/api` 和 `/v1`；生产环境由 Rust 托管 `web/dist`。`/healthz` 用于容器健康检查。

## 修改约定

- 先阅读相关模块，沿用 Axum、rusqlite、React 和 lucide-react 的用法。Rust 修改运行 `cargo fmt --all` 和 `make test-rust`。
- 修改保持聚焦；不要因小功能重构全部路由、引入新的前端框架或替换数据库。
- 手工编辑使用 `apply_patch`；Go 修改后运行 `gofmt`。不要改生成的 `web/dist`、`node_modules` 或二进制。
- 前端保持现有中文界面、响应式布局、可访问的表单标签、加载状态和错误反馈。
- 新增或变更 API 时同时更新后端、前端调用和 README 中的权限及请求约定。
- 影响权限、会话、密码恢复或 2FA 的修改需要对应行为测试，覆盖拒绝路径和凭据重放。
- 测试使用 `t.TempDir()` 和独立数据库，不读写用户的 `data/`，不发送真实邮件。
- 检查仓库未提交改动，保留用户修改。没有明确要求时不要提交、推送或重置 Git 状态。

## 必须保持的认证约束

- 首位管理员仅在用户表为空时由 `.env` / 环境变量在服务监听之前创建；缺少有效邮箱或密码时拒绝启动。禁止恢复公开的 `/api/setup` 接口或网页初始化表单。
- `AUTH_ADMIN_*` 仅用于初始化，不得在重启时覆盖、重置或提升已有用户的权限。初始密码不得保留在长期运行的应用配置中。
- 角色为 `admin`、`developer`、`user`。权限与应用归属必须在后端校验，不能只隐藏前端按钮。
- 开发者仅管理自己的应用和 Key；管理员可管理全部应用。第三方注册只能创建普通用户。
- 控制台使用 HttpOnly Cookie；第三方会话使用 Bearer Token，不能用于控制台管理接口。
- 第三方接口必须验证 `X-API-Key`、scope、应用归属，以及应用所有者的当前角色和停用状态。
- 密码使用 bcrypt；Token、API Key、找回凭据和备用码仅保存摘要；SMTP 凭据和 TOTP 密钥使用 AES-GCM 加密。
- 不把凭据写入日志、审计详情、Git、镜像或构建上下文。完整 API Key 和备用码只在创建时返回。
- TOTP 接受的时间窗口必须防重放，包括绑定时的验证码；备用码、找回 Token 都只能使用一次。
- 邮件密码找回保留 2FA；只有经过管理员明确批准的验证器恢复流程才可清除 2FA。
- 密码找回完成后撤销所有会话；保留现有停用账户、修改密码、启用 2FA 的会话失效规则。
- 不信任任意 `X-Forwarded-For`，不为了调通开发环境而移除 Origin 校验或放宽为任意来源。

## 数据库与部署

- 当前 SQLite 连接池只有一个连接。持有未关闭的 `Rows` 或事务时，不要再次通过 `a.db` 发起嵌套查询；事务内部使用 `tx`。
- 表结构的 `CREATE TABLE IF NOT EXISTS` 不会升级已有表。修改存量结构时，提供可重复执行的迁移和已有数据的兼容验证。
- `/data` 必须持久化，并同时保存数据库、WAL 和 `master.key`。主密钥不可在镜像构建时生成或在重建容器时替换。
- 同一个数据卷只运行一个 Auth 实例；不要直接给当前 SQLite 部署增加多副本。
- Auth 容器使用非 root 用户；前端与 Rust 编译在多阶段构建中完成；部署宿主机无需安装 Rust、Go 或 Node.js。
- Compose 默认只发布到 `127.0.0.1:8080`。公网部署设置实际 `AUTH_PUBLIC_URL`，通过 HTTPS 代理访问时启用 `AUTH_SECURE_COOKIE=true`。
- 程序使用 godotenv 自动读取当前工作目录 `.env`，已有进程环境变量优先；dotenv 解析错误不得输出可能含密码的原始行。Docker Compose 读取根目录 `.env` 并注入 `AUTH_ADMIN_*` 等环境变量；Docker 配置样例是 `.env.docker.example`。
- 不自动执行 `docker compose down -v`、删除用户数据卷或覆盖用户数据库。重建与升级必须保留数据卷；只允许清理本次验证创建且确定不含用户数据的临时测试卷。
- 容器相关修改至少验证 Compose 配置、镜像构建、健康检查、静态资源和重建后的数据持久化；没有可用 Docker 时说明未验证项。
- 发布工具只清理安装目录 `packages/` 中更早的托管安装包，保留当前和上一可回退版本；不得自动删除数据备份、用户下载、数据卷或其他 Docker 镜像。
- 发布状态保存在 `.deployment/`，更新前停服备份并按不可变镜像 ID 回退；跨数据库结构版本不能自动降级。新增迁移时同时审查 `SchemaVersion`、镜像标签和发布工具的兼容检查。
- 数据目录文件锁必须在接触数据库/主密钥前持有，关闭数据库后释放；不要删除锁文件或忽略锁失败。
