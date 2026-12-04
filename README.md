# Auth Center

React + TypeScript 前端、Rust 后端的身份与访问管理系统。使用 SQLite 持久化，首次启动时根据 `.env` / 环境变量创建管理员，网页仅提供登录，没有公开的管理员初始化入口。

后续开发请先阅读 [AGENTS.md](AGENTS.md)。使用 Docker 部署可直接跳到下方的 [Docker 部署](#docker-部署)。

2.0 的认证服务、部署代理和管理工具均为 Rust。Go 代码仅用于历史兼容验证。升级旧实例请先阅读 [Rust 迁移说明](docs/rust-migration.md)，不要直接用新容器打开旧卷。

## 本地运行

需要 Rust 1.91.1+、Node.js 22+。运行历史兼容测试另需 Go 1.26+。

```sh
# 在项目根目录准备配置，然后填写管理员邮箱和密码
cp .env.example .env

# 终端一，项目根目录
 make dev

# 终端二
 cd web
 npm ci
 npm run dev
```

在 `.env` 中填写 `AUTH_ADMIN_EMAIL`、`AUTH_ADMIN_PASSWORD`，可选填写 `AUTH_ADMIN_NAME`，再启动服务。访问 http://127.0.0.1:5173 ，使用配置的管理员账户登录。开发服务器将 `/api`、`/v1`、`/health` 和 `/healthz` 转发到 Rust 服务。使用其他地址时，设置 `AUTH_PUBLIC_URL` 为浏览器实际访问的完整地址。

## 页面地址

登录入口为 `/`，登录后的概览为 `/overview`。控制台支持直接打开、刷新、收藏页面和浏览器前进后退。未登录时打开控制台页面会先进入登录页，通过密码登录后返回有权访问的目标页。

| 使用场景 | 页面路径 |
| --- | --- |
| 账户 | `/profile`、`/security`、`/sessions`、`/audit`、`/docs` |
| 开发者与管理员 | `/applications`、`/keys` |
| 管理员 | `/admin/users`、`/admin/analytics`、`/admin/oauth`、`/admin/mail`、`/admin/appeals`、`/admin/deployment` |
| 单个用户详情（管理员） | `/admin/users/{用户ID}` |
| 找回与第三方登录 | `/forgot-password`、`/account-appeal`、`/reset-password`、`/oauth/complete` |

## 管理员初始化

- `AUTH_ADMIN_EMAIL`：首次启动必填，必须是有效邮箱。
- `AUTH_ADMIN_PASSWORD`：首次启动必填，长度为 10–72 字节；没有默认密码。
- `AUTH_ADMIN_NAME`：可选，默认“管理员”，最多 80 字节。

服务在开始监听 HTTP 之前检查用户表：如果没有用户，则验证配置并创建管理员；配置缺失或无效会直接退出，不会提供网页初始化入口。密码只以 bcrypt 摘要写入数据库。原来的 `POST /api/setup` 已移除，返回 404；`GET /api/status` 返回 `mail_enabled`、`version`（程序版本）和 `schema_version`（支持的数据库结构版本），不再包含 `setup_required`。

用户表已有数据时跳过初始化，兼容旧版已通过网页创建的账户。重启、升级或修改 `.env` 不会覆盖已有邮箱、姓名、角色、停用状态、密码或 2FA，也不会根据新邮箱增建管理员。修改密码请通过账户安全或找回流程操作；初始化配置不是重置密码接口。

本地 Rust 程序自动读取当前工作目录的 `.env`，已有进程环境变量优先。Docker Compose 从 `.env` 读取上述配置并注入容器，文件不会打包进镜像。密码含 `$`、`#`、空格等字符时，使用 dotenv 的单引号格式，例如 `AUTH_ADMIN_PASSWORD='这里填写你设置的密码'`，不要使用示例文字作为实际密码。不要输出完整 `docker compose config` 或容器环境到日志，以免泄露初始化密码。

## 功能

- 个人资料：姓名、电话（未验证）、组织、部门、职位、地区、简介、语言和时区偏好；本人编辑、管理员查看。资料与管理员内部标签使用版本检查防止并发覆盖。
- 管理员用户分析：独立用户在线、日/7 日/30 日活跃、登录/新增趋势、应用分布、角色与 2FA 构成；支持分页搜索和个人用户详情、内部标签与备注。统计按 UTC 自然日，心跳不等于实际停留时长。
- 管理员：用户角色与停用、第三方 SMTP 邮件配置和测试、找回申诉、全局审计。
- 管理员创建应用并管理各应用的角色、成员授权和 Key。开发者可维护已有归属应用及其普通业务 Key。
- 普通用户：密码修改、TOTP 验证器绑定与关闭、一次性备用码、查看并撤销自己的应用登录会话。
- 账户恢复：邮件启用时发送 30 分钟有效的一次性找回链接；未启用时只允许管理员核实申诉并提供找回链接。邮件不可用时也能申诉。
- 邮件支持 SMTP STARTTLS（通常 587）和隐式 TLS（通常 465），可使用邮箱服务商的专用授权码。
- 第三方登录同样执行 2FA 验证，第三方会话不能访问控制台管理 API。
- 在线状态以最近 120 秒内收到心跳为准，不代表设备实时网络连接；应用需每 30 秒调用心跳接口。

密码用 bcrypt 保存；API Key、会话 Token、恢复 Token 和备用码只保存 SHA-256 摘要。SMTP 密码和 TOTP 密钥用 AES-256-GCM 加密。Cookie 为 HttpOnly、SameSite=Strict；写接口检查 Origin；认证和安全验证请求有 IP 频率限制；6 位 TOTP 验证码防重放。

## 公开健康查询

以下接口公开访问，无需登录 Cookie、`X-API-Key` 或 Bearer Token，也无需请求体：

| 端点 | 正常响应 | 数据库不可用 |
| --- | --- | --- |
| `GET /health` | HTTP 200，`{"status":"ok"}` | HTTP 503，`{"error":"服务暂不可用"}` |
| `GET /api/health` | 与 `/health` 相同，便于通过 API 路径查询 | 与 `/health` 相同 |
| `GET /healthz` | HTTP 204，无响应体，供容器探针使用 | HTTP 503，`{"error":"服务暂不可用"}` |

接口检查服务及 SQLite 数据库连接，数据库检查超时为 2 秒；不检查 SMTP 送达或其他外部服务，不返回数据库错误详情。响应使用 `Cache-Control: no-store`。

```sh
# 查看健康状态及 HTTP 状态码；生产环境替换为实际服务地址
curl -i http://127.0.0.1:8080/health

# 通过 API 查询，非 2xx 状态时 curl 返回非零退出码
curl --fail-with-body http://127.0.0.1:8080/api/health
```

同源前端可直接查询（本地开发时也支持 Vite 代理）：

```js
try {
  const response = await fetch('/api/health', { credentials: 'omit', cache: 'no-store' });
  const health = await response.json();
  if (!response.ok) throw new Error(health.error || '健康检查失败');
  console.log(health.status); // ok
} catch (error) {
  console.error('服务不可用或网络连接失败', error);
}
```

## 第三方接入

### 应用业务权限

接入方可以在控制台「接入文档」下载完整指南，或直接读取部署站点的 `/guides/application-permissions.md`。文档提供服务端凭据配置、可运行的 curl 命令、JSON 响应和撤销验证。[应用权限 API 对接指南](web/public/guides/application-permissions.md)

管理员在「应用管理 → 业务权限」添加自定义角色（如 `reviewer`），为操作（如 `orders.approve`）勾选角色并保存。随后搜索用户，勾选一个或多个角色并保存用户授权。权限取所选角色的并集。角色、规则和成员授权均按应用隔离，同名角色可在不同应用拥有不同权限。删除角色会同步清除本应用中的关联授权，重新创建同名角色需要重新分配用户。

有效的平台管理员在每个应用中自动拥有**全部已定义的业务权限**。未定义的权限统一拒绝。也可显式将某一操作授予该应用中所有平台普通用户或所有平台开发者。旧规则继续按原有的全局角色匹配。应用角色只用于业务操作，平台角色由控制台管理员单独维护。

业务服务执行受保护操作前，从服务端代码确定操作标识，用当前用户的 Bearer 会话发起检查：

```sh
curl --fail-with-body "$AUTH_BASE_URL/v1/permissions/orders.approve" \
  -H "X-API-Key: $AUTH_APP_API_KEY" \
  -H "Authorization: Bearer $ACCESS_TOKEN"
```

仅 HTTP 200 且 `allowed` 为 `true` 时放行，响应还包含 `app_id`、`user_id` 和 `permission`。401 表示凭据无效、会话过期或所属应用不匹配；403 表示 Key 缺少 scope，或用户当前角色没有该权限；格式错误的标识返回 400。检查使用当前规则和角色，业务端在网络异常时也应拒绝该操作。单条记录的归属（例如只能编辑本人的订单）由业务端另行检查。

#### 管理和查询接口

管理员通过控制台 `POST /api/applications` 创建应用，请求体为 `{"name":"订单系统","description":"审批与履约"}`。业务系统使用下列接口，所有请求携带服务端 `X-API-Key` 和本应用的 `Authorization: Bearer <access_token>`。

| 方法与路径 | Key scope | 行为 |
| --- | --- | --- |
| `GET /v1/session/permissions` | `permissions:check` | 查询当前用户在本应用的 `platform_role`、自定义 `roles` 和有效 `permissions` |
| `GET /v1/permissions/{permission}` | `permissions:check` | 校验当前用户的单项权限 |
| `GET / PUT /v1/applications/{id}/permissions` | `permissions:manage` | 读取、整份保存角色和规则 |
| `GET /v1/applications/{id}/members?page=1` | `permissions:manage` | 列出已显式分配角色的用户，每页 25 人，返回 `items` 和 `has_more` |
| `GET / PUT /v1/applications/{id}/members/{uid}/roles` | `permissions:manage` | 查看目标用户的角色及有效权限，或替换其自定义角色 |

管理接口同时校验当前平台管理员身份，以及 Key、会话和路径的应用归属。管理 scope 仅由管理员签发，普通业务后端使用独立的鉴权 Key。控制台的对应管理路径使用 `/api/applications/{id}/…` 和管理员 Cookie。

保存策略时使用读取到的 `revision`，例如 `{"expected_revision":0,"custom_roles":["reviewer"],"rules":[{"permission":"orders.approve","roles":["reviewer"]}]}`。每个应用最多 64 个自定义角色和 128 条权限，标识长 1–64 字符，以小写字母开头，可含小写字母、数字、点、短横线和下划线。内置角色名保留。省略 `custom_roles` 保留已有角色定义。权限的角色列表为空时仅平台管理员可执行。

分配角色前读取目标用户的授权，然后提交例如 `{"expected_revision":0,"policy_revision":1,"roles":["reviewer"]}`。清空 `roles` 撤销该用户的显式授权。版本冲突返回 409，应重新读取并核对修改后提交。授权变更于下一次请求生效。

### Google / GitHub 登录与绑定

管理员在「第三方登录」配置 Google、GitHub OAuth Client ID、Client Secret 和精确回调地址；Secret 加密保存，登录页自动显示已启用的服务。已有用户在「账户安全」验证密码及已启用的 2FA 后绑定或解绑；相同邮箱不会自动合并账户，第三方登录继续要求本地 2FA。新身份能否注册由管理员分别控制，默认关闭；开放后仅创建普通用户，并要求设置本地密码。

业务应用先在「应用管理」登记 HTTPS 回调地址，再由服务端使用 `auth:login` Key 调用 `POST /v1/auth/oauth/{google|github}/start`，传入 `redirect_uri`、随机 `state`、S256 `code_challenge` 和 `code_challenge_method:"S256"`，将浏览器跳转到返回的 `authorization_url`。用户确认后返回应用，应用校验浏览器 state，再用原 Key 调用 `POST /v1/auth/oauth/exchange`，提交 `code`、`code_verifier` 和原 `redirect_uri`，换取与密码登录一致的应用 Bearer 会话。授权码 60 秒、一次使用；注册还需 `auth:register` scope。API Key 和 verifier 仅保留在应用服务端。

完整的服务商后台配置、控制台 API、业务应用请求/响应、Node.js PKCE 示例、错误码及结构 3 升级说明见 **[docs/oauth.md](docs/oauth.md)**。服务商回调是本站 `/api/auth/oauth/google/callback`、`/api/auth/oauth/github/callback`；应用登记的回调是业务应用自己的接收地址，两者分别配置。Google/GitHub 应用凭据需由你在服务商后台创建并填写。

### 现有账户、资料和分析接口

新增控制台 API（均使用 HttpOnly Cookie；第三方 Bearer 不能访问）：

| 端点 | 权限 | 请求 / 响应约定 |
| --- | --- | --- |
| `GET /api/profile` | 本人 | 独立自述资料，含 `revision`、`updated_at` |
| `PUT /api/profile` | 本人 | `name`、`phone`、`organization`、`department`、`job_title`、`location`、`bio`、`locale`、`time_zone` 和 `expected_revision`；整份替换，名称必填 |
| `GET /api/admin/analytics` | 管理员 | 当前快照的 `summary`、30 日 `days`、前 20 应用 `apps`、角色 `roles`、`generated_at`、`timezone: UTC` |
| `GET /api/admin/directory` | 管理员 | `q` 搜索姓名/邮箱/组织/部门/标签；`role=admin/developer/user`，`state=online/enabled/disabled`；`page` 从 1 开始，固定每页 25；返回 `items`、`total`、`page`、`page_size` |
| `GET /api/admin/users/{id}` | 管理员 | 用户、资料、内部标签、30 日统计、最多 50 会话和 50 操作；不包含认证秘密 |
| `PUT /api/admin/users/{id}/annotations` | 管理员 | `tags` 数组、`notes`、`expected_revision`；最多 12 标签，每个 48 字节，备注最多 2000 字节 |

资料字段长度上限按 UTF-8 字节计算：姓名 80、电话 32（数字与 `+() .-`）、组织/地区 160、部门/职位 120、简介 1000；语言为例如 `zh-CN`、`en-US` 的语言标记，时区使用例如 `Asia/Shanghai` 的 IANA 名称。偏好作为资料保存，不改变当前中文界面或 UTC 统计口径。初次 `revision=0`，保存后递增；缺少 `expected_revision` 返回 400，版本冲突返回 409，请重新获取资料后保存。电话未经验证，不参与登录或找回。

资料和内部标签不会扩展第三方 `user` 响应，也不改变角色权限；提交 `role`、`email` 等未声明资料字段返回 400。`/api/admin/users` 旧列表保留兼容，前端改用分页目录。活跃记录由成功登录及有效心跳写入，注销后保留；旧库仅根据现存审计与会话回填，缺失历史不会伪造。

功能核查和未实现项见 [功能核查](docs/function-review.md)；负载均衡、多实例与跨地域数据一致性方案见 [部署演进](docs/architecture.md)。当前仍仅支持单 SQLite Auth 实例。

先由管理员创建应用，再为业务服务签发所需 scope 的 API Key。Key 的完整值仅在创建时显示，必须存放在应用服务端。

| 端点 | 权限 | 请求内容 |
| --- | --- | --- |
| `POST /v1/auth/register` | `auth:register` | `email`、`name`、`password` |
| `POST /v1/auth/login` | `auth:login` | `email`、`password`、可选 `code` |
| `POST /v1/auth/oauth/{provider}/start` | `auth:login`（注册还需 `auth:register`） | `redirect_uri`、`state`、`code_challenge`、`code_challenge_method:S256`；返回浏览器 `authorization_url` |
| `POST /v1/auth/oauth/exchange` | 开始流程的同一 `auth:login` Key | `code`、`code_verifier`、原 `redirect_uri`；返回应用 Bearer 会话 |
| `GET /v1/session` | `session:read` | Bearer Token |
| `POST /v1/session/heartbeat` | `session:read` | Bearer Token |
| `POST /v1/auth/logout` | 任意有效的本应用 Key | Bearer Token |

所有上述接口都需要 `X-API-Key`。会话接口还需要 `Authorization: Bearer <access_token>`，Key 与 Token 必须属于同一应用。注册创建全局普通用户。随后可通过密码登录或 Google/GitHub 授权流程获得应用会话。Key 的 scope 决定应用可调用的接口，应用权限规则决定当前用户可执行的业务操作。

```sh
# 在应用服务端调用
curl http://127.0.0.1:8080/v1/auth/register \
  -H 'Content-Type: application/json' \
  -H 'X-API-Key: YOUR_API_KEY' \
  -d '{"email":"user@example.com","name":"示例用户","password":"a-long-password"}'

curl http://127.0.0.1:8080/v1/auth/login \
  -H 'Content-Type: application/json' \
  -H 'X-API-Key: YOUR_API_KEY' \
  -d '{"email":"user@example.com","password":"a-long-password","code":"123456"}'

curl http://127.0.0.1:8080/v1/session \
  -H 'X-API-Key: YOUR_API_KEY' \
  -H 'Authorization: Bearer ACCESS_TOKEN'
```

未启用 2FA 时省略 `code`。启用时可填写 TOTP 验证码或备用码。缺少验证码会返回 `401` 和 `requires_2fa: true`。TOTP 验证码接受前后 30 秒时间偏差，同一码只能使用一次；绑定时使用的码也会被消耗。

登录成功响应：

```json
{
  "access_token": "...",
  "token_type": "Bearer",
  "expires_in": 86400,
  "user": {"id": "...", "email": "user@example.com", "name": "示例用户", "role": "user", "tfa": true, "disabled": false, "created_at": 1793318400}
}
```

第三方 Token 有效期 24 小时，控制台 Cookie 有效期 7 天；无自动续期。注销、用户撤销会话、停用账户或密码找回后立即失效。修改密码和启用 2FA 保留当前控制台会话、撤销其他会话。撤销 Key 立即阻止该 Key 调用，其他本应用的有效 Key 仍可维护该应用的已有会话。开发者被降为普通用户或停用时，其应用 Key 不可用；角色恢复后，未撤销的 Key 可继续使用。

错误统一为 `{"error":"原因"}`：400 参数或恢复凭据无效，401 认证失败，403 权限不足，404 资源不存在，409 状态冲突，429 频率限制。每个真实连接 IP 每分钟最多 30 次认证、安全验证和第三方 POST 请求，不信任客户端 X-Forwarded-For。反向代理后请求共享代理 IP 的限额，大规模部署需在可信网关调整限流机制。

## 账户恢复与申诉

邮件找回对存在与不存在的邮箱返回相同成功提示，避免枚举账户；实际发信失败会写审计日志。密码至少 10 字节、最多 72 字节（bcrypt 上限）。

管理员需先核实申诉人的账户归属，填写处理说明后批准或拒绝。批准会作废先前找回链接，并显示一个新的 30 分钟链接，管理员通过已核实的联系方式交给用户；系统不自动向申诉联系方式发送任何信息。实际重置密码时，撤销账户所有登录会话。

重置密码默认保留两步验证。验证器丢失时可使用备用码，或由管理员在申诉处理中明确勾选“同时重置两步验证”；这会立即清除验证器与备用码并撤销会话。管理员不能批准自己的验证器重置申诉，需由其他管理员处理。

## 构建与部署

```sh
make build
make run
```

Rust 服务直接托管构建后的 React 文件，访问 http://127.0.0.1:8080 。

环境变量（本地参考 `.env.example`；程序自动加载 `.env`，进程环境变量优先）：

| 变量 | 默认值 | 用途 |
| --- | --- | --- |
| `AUTH_ADDR` | `127.0.0.1:8080` | 监听地址 |
| `AUTH_DATA_DIR` | `./data` | SQLite 和加密主密钥目录 |
| `AUTH_WEB_DIR` | `./web/dist` | 前端构建目录 |
| `AUTH_PUBLIC_URL` | `http://127.0.0.1:5173` | 允许的前端 Origin、找回链接基址 |
| `AUTH_SECURE_COOKIE` | `false` | HTTPS 部署设为 `true` |
| `AUTH_ADMIN_EMAIL` | 无 | 空用户表首次启动时创建的管理员邮箱 |
| `AUTH_ADMIN_PASSWORD` | 无 | 首次管理员密码，10–72 字节；只用于初始化 |
| `AUTH_ADMIN_NAME` | `管理员` | 首次管理员姓名 |

生产部署应在 HTTPS 反向代理后运行，设置实际 `AUTH_PUBLIC_URL` 和 `AUTH_SECURE_COOKIE=true`，启动前配置管理员凭据。备份整个 `AUTH_DATA_DIR`（包含 `auth.db`、SQLite WAL 和 `master.key`），建议停服或使用 SQLite 在线备份机制保证一致性。丢失主密钥将无法解密邮件凭据与 TOTP 密钥。

## Docker 部署

需要 Docker Engine / Docker Desktop 和 Docker Compose v2.20+。镜像会构建 React 和 Rust，宿主机无需安装 Node.js、Rust 或 SQLite。一个容器同时提供前端与 API。

### 一键启动

在仓库根目录复制 Docker 配置样例，填写管理员邮箱和密码后再启动。如果已经有 `.env`，直接补充配置，不要覆盖原文件：

```sh
cp .env.docker.example .env
# 编辑 .env，填写 AUTH_ADMIN_EMAIL 和 AUTH_ADMIN_PASSWORD
docker compose up -d --build --wait
docker compose ps
```

配置完成后也可使用 `make docker-up`。浏览器访问 http://127.0.0.1:8080 ，使用 `.env` 中配置的管理员账户登录。默认仅绑定本机回环地址，并在 `auth-center_auth-data` 命名卷中保存数据库和主密钥；镜像及容器重建不会清空数据。该卷独立于直接运行 Rust 时使用的本地 `./data` 目录。首次未填写管理员配置时容器会退出，`--wait` 不能成功；通过 `docker compose logs auth` 查看缺少哪个配置项。

Auth 容器以 UID/GID `10001:10001` 运行，根文件系统只读，只有 `/data` 数据卷和 `/tmp` 可写。`/healthz` 检查数据库连接，正常返回 HTTP 204，Docker 状态显示 `healthy`。健康状态不会检查第三方 SMTP 的送达情况。

Docker 部署默认同时启动独立的 `deploy-agent` 服务，无需额外开启网页更新。它拥有安装目录读写与 Docker 控制权，用于停服备份、健康检查和兼容回退；Auth 只读挂载本地 Socket，不具备 Docker 权限。首次安装会等待代理就绪，管理页可直接检查正式发布。源码开发直接运行 Rust 时不启动该代理。

### 修改端口与访问域名

编辑现有 `.env` 中的端口或域名后，重新启动：

```sh
# 编辑 .env
docker compose up -d --wait
```

Compose 会自动读取 `.env`；请使用 `.env.docker.example`，不要复制面向本机 Rust 开发的 `.env.example`。

| Compose 配置 | 默认值 | 说明 |
| --- | --- | --- |
| `AUTH_BIND_ADDRESS` | `127.0.0.1` | 宿主机端口绑定地址；需要其他机器直接访问时改为 `0.0.0.0` |
| `AUTH_PORT` | `8080` | 宿主机端口；修改时同步更新 `AUTH_PUBLIC_URL` |
| `AUTH_PUBLIC_URL` | `http://127.0.0.1:8080` | 用户实际访问地址，也是邮件找回链接的基址 |
| `AUTH_SECURE_COOKIE` | `false` | 用户通过 HTTPS 访问时设为 `true` |
| `AUTH_ADMIN_EMAIL` | 无 | 空用户表首次启动必填 |
| `AUTH_ADMIN_PASSWORD` | 无 | 空用户表首次启动必填，10–72 字节 |
| `AUTH_ADMIN_NAME` | `管理员` | 首次创建的管理员姓名 |

例如在宿主机使用 Nginx / Caddy 提供 `https://auth.example.com`，将请求反向代理到 `http://127.0.0.1:8080`，并设置：

```dotenv
AUTH_BIND_ADDRESS=127.0.0.1
AUTH_PORT=8080
AUTH_PUBLIC_URL=https://auth.example.com
AUTH_SECURE_COOKIE=true
```

上面的域名设置与管理员初始化配置放在同一个 `.env` 中，管理员会在服务启动时自动创建。HTTP 调试时保留 `AUTH_SECURE_COOKIE=false`，否则浏览器不会正常回传登录 Cookie。

### 日常管理与升级

下面是源码部署命令。需要安装包版本记录、自动备份和回退时，使用后面的“版本发布、更新与回退”，不要混用手工 `compose up --build` 与发布管理命令。

```sh
# 查看状态与最近日志
docker compose ps
docker compose logs -f --tail=100 auth

# 更新源代码后重新构建并替换容器，保留命名数据卷
docker compose up -d --build --wait

# 停止并移除容器，保留数据卷
docker compose down

# 再次启动
docker compose up -d --wait
```

不要给停止命令添加 `-v`，该参数会删除数据库和主密钥所在的数据卷。当前 SQLite 部署保持一个服务实例，不要对 `auth` 使用多副本扩容。

### 版本发布、更新与回退

`make release` 构建 Linux AMD64 离线包；ARM64 使用 `AUTH_RELEASE_PLATFORM=linux/arm64 make release`。包内含两个 Rust 镜像和本机 `authctl`，部署主机无需编译器。只使用受信任的发行包。

新安装使用 `./authctl install .`。从 Go 升级请按 [单向迁移步骤](docs/rust-migration.md) 在宿主机执行；不能通过网页发起首次升级。仅允许相同数据库结构的 Rust 镜像之间回退。

### 站点图标与 SEO

浏览器标签页、Apple 桌面图标、Android/Maskable 图标和登录/控制台品牌标识统一使用蓝色玻璃盾牌，分享封面为 1200×630 PNG。图标源文件位于 `web/public/`；修改 SVG 后在 `web/` 执行 `npm ci && npm run icons` 重新生成 PNG/ICO（分享封面的中文渲染需要系统安装中文字体）。`site.webmanifest` 提供图标和站点信息，保持浏览器模式，不注册离线缓存或 Service Worker。

生产服务直接在 HTML 中输出描述、Open Graph、Twitter Card、canonical 和 JSON-LD，爬虫无需执行 JavaScript。将 `AUTH_PUBLIC_URL` 设置为实际访问的根域名，例如 `https://auth.example.com`；canonical、分享图片绝对地址、`robots.txt` 的 Sitemap 地址和 `sitemap.xml` 都使用该配置，不采用客户端 Host/转发头。当前应用部署于域名根路径。

公开登录首页可收录；站点地图仅列出首页。API、健康检查、包含查询参数（包括密码找回凭据）的页面和带控制台 Cookie 的 HTML 返回 `X-Robots-Tag: noindex`，管理界面/找回流程同时设置前端 robots 元信息。不存在的页面和资源返回真实 404，不再返回登录 HTML。搜索引擎策略不替代身份认证和权限校验。

### 备份与恢复

完整备份需要同时包含数据库和 `master.key`。停服后导出数据卷，避免复制处于写入中的 SQLite 数据库：

```sh
umask 077
mkdir -p backups
docker compose stop auth
docker compose run --rm --no-deps -T --entrypoint tar auth \
  -czf - -C /data . > backups/auth-data.tar.gz
docker compose up -d --wait
```

备份目录已排除出 Git 和 Docker 构建上下文。恢复应在**空数据卷的新部署**中进行，不能覆盖正在运行的数据库；保留旧数据卷以便回退：

```sh
docker compose build
docker compose run --rm --no-deps -T --entrypoint tar auth \
  -xzf - -C /data < backups/auth-data.tar.gz
docker compose up -d --wait
```

如果要将原来的本机 `./data` 迁移到 Docker，先停止本机服务，然后归档整个目录，再按上面的空卷恢复步骤导入。不要只复制 `auth.db` 而遗漏主密钥或 WAL：

```sh
umask 077
mkdir -p backups
tar -czf backups/auth-data.tar.gz -C data .
```

### 不使用 Compose

先将 `AUTH_ADMIN_EMAIL`、`AUTH_ADMIN_PASSWORD`、`AUTH_ADMIN_NAME` 导出为当前 shell 的环境变量，再运行以下命令。下面的 `-e` 只传变量名，避免把密码写入命令参数；使用 `.env` 文件部署时推荐前面的 Compose 方式。

```sh
docker build -t auth-center:local .
docker run -d --name auth-center --restart unless-stopped \
  -p 127.0.0.1:8080:8080 \
  -e AUTH_PUBLIC_URL=http://127.0.0.1:8080 \
  -e AUTH_ADMIN_EMAIL -e AUTH_ADMIN_PASSWORD -e AUTH_ADMIN_NAME \
  -v auth-center-data:/data auth-center:local
```

这个命令使用的 `auth-center-data` 卷与 Compose 的默认卷不同。两种运行方式选择其一，迁移时通过备份恢复数据。

## 验证

```sh
go test ./...
go vet ./...
go test -race ./...
cd web && npm run build
```

测试覆盖环境配置初始化、无效配置拒绝启动、重启不覆盖已有账户、公开初始化接口移除、dotenv 加载与环境变量优先级、角色与应用归属、API 权限范围、第三方/控制台会话隔离、密钥撤销、TOTP 防重放、备用码单次使用、申诉找回、恢复链接过期与重用、邮件凭据加密及持久化、Origin 检查、限流、停用账户和会话过期。新增覆盖资料归属与并发版本冲突、管理员画像隐私、分页筛选、UTC 活跃窗口与多应用去重、统计/审计失败的事务回滚、旧库迁移及重复启动。SMTP 真实送达需在管理员邮件页配置实际服务商后测试。

离线包安装、更新、回退、备份、健康失败恢复与数据卷持久化使用隔离 Docker 测试；真实结构升级还需同时提供实际旧版和新版包（Python 3.12+）：

```sh
python3 scripts/test_release.py dist/auth-center-1.1.0-rc.1-amd64.tar.gz
python3 scripts/test_schema_upgrade.py dist/auth-center-1.0.0-amd64.tar.gz dist/auth-center-1.1.0-rc.1-amd64.tar.gz
```

第二项分别验证 `update` 和 `adopt`：迁移门槛拒绝时保留原状态；允许升级后保留账户、会话、应用、主密钥和活跃历史；拒绝跨结构回退；中断后向前恢复，重建后资料与统计保留。脚本只清理本次随机创建的临时项目、数据卷及测试镜像，不操作已有部署。
