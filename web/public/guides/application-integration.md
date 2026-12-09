# Auth Center 第三方应用接入指南

业务服务端用应用 Key 调用 Auth Center，以 `user.id` 关联业务账户。需要管理员身份的操作，在执行前查询当前用户的会话，读取布尔字段 `user.is_admin`。

## 1. 准备应用 Key

管理员在「应用管理」创建应用，在「API 密钥」为该应用签发 Key。登录和会话查询需要 `auth:login`、`session:read`。应用提供自助注册时，再勾选 `auth:register`。Key 只在创建时完整显示，请将它配置在业务服务端。

以下命令在同一个 Bash 会话中执行，需要 curl 和 jq。将 `AUTH_BASE_URL` 设为服务端可访问的 Auth Center 根地址，将 `AUTH_APP_API_KEY` 设为该应用的 Key。

## 2. 登录并保存应用会话

以下示例使用已有账户。密码在终端中隐藏输入。启用两步验证的账户填写当前验证码或备用码，其他账户直接回车。

```bash
unset ACCESS_TOKEN
read -rp '邮箱: ' email
read -rsp '密码: ' password && echo
read -rsp '两步验证码（可留空）: ' code && echo
login_body=$(printf '%s' "$password" | jq -Rs --arg email "$email" --arg code "$code" \
  '{email: $email, password: .} + (if $code == "" then {} else {code: $code} end)')
unset password code
login=$(curl -fsS "$AUTH_BASE_URL/v1/auth/login" \
  -H "X-API-Key: $AUTH_APP_API_KEY" -H 'Content-Type: application/json' \
  --data-binary @- <<< "$login_body") && ACCESS_TOKEN=$(jq -er '.access_token' <<< "$login")
unset login_body login
```

成功时返回 HTTP 200，含 `access_token`、`token_type: "Bearer"`、`expires_in: 86400` 和 `user`。业务服务端保存 Token，浏览器使用业务系统自己的 HttpOnly 会话 Cookie。若登录返回 401 且响应含 `requires_2fa: true`，提示用户输入验证码，再提交邮箱、密码和字符串 `code`。自助注册使用 `POST /v1/auth/register`，提交 `email`、`name`、`password`，成功返回 201 和普通账户，随后单独登录。

## 3. 查询会话并判断管理员

```bash
curl -fsS "$AUTH_BASE_URL/v1/session" \
  -H "X-API-Key: $AUTH_APP_API_KEY" \
  -H "Authorization: Bearer $ACCESS_TOKEN"
```

管理员会话返回如下结构。

```json
{
  "app_id": "example-app",
  "session_id": "example-session",
  "user": {
    "id": "example-user", "name": "示例管理员", "email": "admin@example.com",
    "is_admin": true, "disabled": false, "tfa": true, "created_at": 1793318400
  }
}
```

| 查询结果 | 业务服务端处理 |
| --- | --- |
| 200，`user.is_admin === true` | 允许执行需要平台管理员身份的操作。 |
| 200，`user.is_admin === false` | 用户已登录，可继续普通操作。对管理员操作返回 403。开发者和普通用户都属于这一类。 |
| 401 | 检查 Key 是否有效、Key 与 Token 是否属于同一应用。用户会话已过期或已撤销时要求重新登录。 |
| 403 | 检查该应用 Key 是否具有 `session:read`。 |
| 网络失败、响应异常或缺少布尔字段 | 终止本次管理员操作。 |

账户升降级会反映在下一次会话查询中。使用本次查询结果执行服务端检查。登录时的身份快照可用于初次显示菜单。

## 4. 心跳与退出

需要在线状态时，用户活跃期间每 30 秒调用一次 `POST /v1/session/heartbeat`。使用与会话查询相同的两个请求头。退出时停止心跳、撤销远端会话并清理业务系统的本地会话。

```bash
curl -fsS -X POST "$AUTH_BASE_URL/v1/auth/logout" \
  -H "X-API-Key: $AUTH_APP_API_KEY" \
  -H "Authorization: Bearer $ACCESS_TOKEN"
```

退出成功返回 `{"ok":true}`。用原 Token 再查询会话应返回 401。

## Google / GitHub 登录

在控制台启用服务商并为应用登记精确回调地址。业务服务端生成随机 `state`、PKCE `code_verifier`，保存在当前浏览器对应的业务会话中。用 `auth:login` Key 调用 `POST /v1/auth/oauth/{provider}/start`（`provider` 为 `google` 或 `github`），提交 `redirect_uri`、`state`、`code_challenge` 和 `code_challenge_method: "S256"`，将浏览器跳转至返回的 `authorization_url`。

回调时校验并一次性消费 `state`，用开始授权时的同一把 Key 调用 `POST /v1/auth/oauth/exchange`，提交 `code`、原 `code_verifier` 和原 `redirect_uri`。授权码 60 秒有效，只能交换一次。成功后按第 3 步查询身份。开放新身份注册还需开启服务商的注册选项，并为 Key 配置 `auth:register`。

## 旧版应用升级

将读取第三方 `user.role` 或调用 `/v1/session/permissions` 的管理员判断改为查询 `GET /v1/session`。仅带旧业务权限 scope 的 Key 需要更换为带 `session:read` 的 Key。旧的单项权限、应用角色和成员授权接口已经下线。原来依赖具体业务角色的操作，需要在业务系统中明确这些操作的访问规则。
