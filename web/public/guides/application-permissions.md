# Auth Center v1 · 应用权限对接

以下示例给订单系统的普通用户分配 `reviewer` 角色，并让业务后端在审批订单前检查 `orders.approve`。所有调用都从业务服务端发起。

## 准备凭据

平台管理员在控制台「应用管理」创建应用，复制应用 ID，在「API 密钥」为该应用签发所需 scope。示例使用 Bash、curl 和 jq，在同一个 shell 中依次运行。将以下值配置到服务端环境中。

| 环境变量 | 来源及用途 |
| --- | --- |
| `AUTH_BASE_URL` | 业务服务端可访问的 Auth Center 根地址，例如 `http://127.0.0.1:8080` |
| `APP_ID` | 订单系统的应用 ID |
| `TARGET_USER_ID` | 要授权的用户 ID，取自该用户的登录响应 `user.id` |
| `AUTH_MANAGE_KEY`、`ADMIN_TOKEN` | 带 `permissions:manage` 的 Key，以及平台管理员登录此应用获得的 `access_token` |
| `AUTH_CHECK_KEY`、`USER_TOKEN` | 带 `permissions:check` 的 Key，以及目标普通用户登录此应用获得的 `access_token` |

管理员和普通用户均可通过 `POST /v1/auth/login` 获取各自的 Token。服务端使用同应用带 `auth:login` 的 Key，发送 JSON 字段 `email`、`password`。若返回 401 且 `requires_2fa: true`，提示用户输入 TOTP 或备用码，携带原登录字段和字符串 `code` 重新提交。已接入 Google/GitHub 的应用也可使用授权码交换返回的 Token。应用会话有效期 24 小时，凭据保存在服务端。

```bash
app_url="${AUTH_BASE_URL%/}/v1/applications/$APP_ID"
policy_url="$app_url/permissions"
member_url="$app_url/members/$TARGET_USER_ID/roles"
admin_headers=(-H "X-API-Key: $AUTH_MANAGE_KEY" -H "Authorization: Bearer $ADMIN_TOKEN")
user_headers=(-H "X-API-Key: $AUTH_CHECK_KEY" -H "Authorization: Bearer $USER_TOKEN")
```

## 定义角色和权限

`GET /v1/applications/{id}/permissions` 返回当前策略。首次读取为 `{"revision":0,"custom_roles":[],"rules":[]}`。以下写入示例用于空白测试应用。对于已有策略，先合并需要保留的角色和规则，再提交完整的 `rules` 数组。

```bash
policy=$(curl -fsS "${admin_headers[@]}" "$policy_url") &&
jq -e '.custom_roles == [] and .rules == []' <<<"$policy" >/dev/null &&
body=$(jq '{expected_revision:.revision, custom_roles:["reviewer"],
            rules:[{permission:"orders.approve",roles:["reviewer"]}]}' <<<"$policy") &&
curl --fail-with-body -X PUT "${admin_headers[@]}" -H 'Content-Type: application/json' \
  --data "$body" "$policy_url"
```

成功返回 HTTP 200 和保存后的策略。

```json
{"revision":1,"custom_roles":["reviewer"],"rules":[{"permission":"orders.approve","roles":["reviewer"]}]}
```

每个应用最多 64 个自定义角色和 128 项权限。标识长 1–64 字符，以小写字母开头，还可使用数字、点、短横线和下划线。平台角色名 `admin`、`developer`、`user` 为保留名。规则可引用自定义角色，或显式授予平台开发者、普通用户。平台管理员自动拥有该应用全部已定义权限。规则的 `roles: []` 表示仅平台管理员可以执行该操作。省略 `custom_roles` 会保留已有定义。删除角色会一并移除其成员授权，重建同名角色需要重新授权。

## 分配和查询成员

先用 `GET /v1/applications/{id}/members/{uid}/roles` 读取授权。目标用户必须已存在，同一用户可在不同应用获得不同角色。再用同路径 `PUT` 写入该用户在本应用的自定义角色集合。下例保留原有角色并加入 `reviewer`。

```bash
member=$(curl -fsS "${admin_headers[@]}" "$member_url") &&
body=$(jq '{expected_revision:.revision, policy_revision,
            roles:((.roles + ["reviewer"]) | unique)}' <<<"$member") &&
curl --fail-with-body -X PUT "${admin_headers[@]}" -H 'Content-Type: application/json' \
  --data "$body" "$member_url"
```

读取与保存均返回同一结构。此处 ID 为示例值。`revision` 是成员授权版本，`policy_revision` 是应用策略版本。二者都取自刚读取的响应。

```json
{"app_id":"app_example","user_id":"user_example","platform_role":"user","roles":["reviewer"],"permissions":["orders.approve"],"revision":1,"policy_revision":1}
```

`GET /v1/applications/{id}/members?page=1` 列出有显式自定义角色的用户。每页 25 人，页码从 1 开始，按 `has_more` 决定是否获取下一页。只因平台角色而拥有权限的用户不会出现在这份列表中。

```bash
curl --fail-with-body "${admin_headers[@]}" "$app_url/members?page=1"
```

```json
{"items":[{"id":"user_example","name":"示例用户","email":"user@example.test"}],"page":1,"has_more":false}
```

## 在业务后端鉴权

用户登录后，`GET /v1/session/permissions` 返回与上述成员响应相同的字段，可用于显示菜单。执行审批时，业务后端根据即将执行的操作确定权限名，使用实际操作者的 Token 调用单项鉴权接口。仅在 HTTP 200 且 `allowed` 为布尔值 `true` 时继续，并由业务系统检查该订单的归属。

```bash
curl --fail-with-body "${user_headers[@]}" "${AUTH_BASE_URL%/}/v1/session/permissions"
curl --fail-with-body "${user_headers[@]}" "${AUTH_BASE_URL%/}/v1/permissions/orders.approve"
```

单项鉴权成功响应：

```json
{"allowed":true,"app_id":"app_example","user_id":"user_example","permission":"orders.approve"}
```

## 撤销并验证

重新读取两个版本，仅移除目标角色。传 `roles: []` 可撤销该用户在本应用的所有显式角色。权限取多个角色的并集，其他匹配规则仍会生效。

```bash
member=$(curl -fsS "${admin_headers[@]}" "$member_url") &&
body=$(jq '{expected_revision:.revision, policy_revision, roles:(.roles - ["reviewer"])}' <<<"$member") &&
curl --fail-with-body -X PUT "${admin_headers[@]}" -H 'Content-Type: application/json' \
  --data "$body" "$member_url"
curl -i "${user_headers[@]}" "${AUTH_BASE_URL%/}/v1/permissions/orders.approve"
```

在本示例的普通用户仅通过 `reviewer` 获得审批权限时，最后一个请求使用同一会话即返回 HTTP 403 和 `{"error":"用户没有此应用权限"}`。未知权限标识同样返回 403。

## 错误处理

| HTTP | 接入方处理 |
| --- | --- |
| 400 | 核对角色及权限标识、请求体和页码。成员授权只接受本应用已定义的自定义角色。 |
| 401 | 检查 Key 和 Bearer Token 是否有效、是否属于同一应用，以及账户状态和会话有效期。 |
| 403 | 核对 Key scope、路径中的应用 ID 和当前用户权限。管理接口还要求平台管理员会话。 |
| 404 | 查询或分配成员角色时，确认目标用户 ID 存在。 |
| 409 | 重新读取策略和成员授权，核对并合并并发修改，再使用最新版本提交。 |
| 429、5xx 或网络错误 | 当前业务操作不放行。限流后退避；写入超时先查询实际状态。 |
