import { useState } from "react";
import { ChevronDown, Copy, Sparkles } from "lucide-react";
import { Button } from "@asukacc/liquid-sc/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@asukacc/liquid-sc/card";
import {
  CodeBlock,
  CodeBlockActions,
  CodeBlockContent,
  CodeBlockHeader,
  CodeBlockTitle,
} from "@asukacc/liquid-sc/code-block";
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@asukacc/liquid-sc/collapsible";
import { cn } from "@asukacc/liquid-sc/utils";

export function IntegrationPrompt({ copy }: { copy: (text: string) => void }) {
  const [open, setOpen] = useState(false);
  const prompt = `请在当前业务项目中接入 Auth Center。先阅读项目现有的服务端路由、登录表单、会话存储和测试，沿用现有框架完成实现。交付可运行的代码、环境变量示例和本地验证命令。

服务端配置
AUTH_BASE_URL=${window.location.origin}
AUTH_APP_API_KEY=<部署时通过服务端环境变量注入>
将 AUTH_BASE_URL 设为业务服务端可访问的 Auth Center 根地址。管理员在「应用管理」创建应用，在「API 密钥」为该应用签发所需 scope。真实 Key 仅由部署人员配置，示例使用占位符。

密码登录与注册
所有 /v1 请求都由业务服务端发起，携带 X-API-Key: <AUTH_APP_API_KEY>。有请求体时使用 Content-Type: application/json。
1. POST /v1/auth/login 需要 auth:login。提交 {"email":"user@example.com","password":"<用户输入>"}。若收到 401 且 requires_2fa 为 true，提示输入验证器验证码或备用码，再携带原 email、password 和字符串 code 提交。一次性验证码由用户重新输入。
2. 登录成功返回 200，包含 access_token、token_type（Bearer）、expires_in（86400 秒）和 user。以 user.id 关联业务用户。在业务服务端会话中保存 Token 和到期时间，浏览器仅持有业务系统自己的 HttpOnly 会话 Cookie，生产 HTTPS 启用 Secure。日志对密码、验证码、Key 和 Token 脱敏。
3. 产品需要自助注册时，使用具备 auth:register 的 Key 调用 POST /v1/auth/register，提交 email、name、password（10–72 个 UTF-8 字节）。201 返回 {"user":{…}}。注册只创建普通账户，后续登录单独完成。

会话与退出
以下请求同时携带同一应用的 X-API-Key 和 Authorization: Bearer <access_token>。
- GET /v1/session 需要 session:read，200 返回 app_id、session_id、user。受保护的业务入口通过此接口确认当前身份。
- POST /v1/session/heartbeat 需要 session:read，无请求体，200 返回 {"ok":true}。需要在线状态时，仅在用户使用应用期间每 30 秒发送一次，退出后停止。
- POST /v1/auth/logout 接受该应用任意有效 Key，无请求体，成功返回 {"ok":true}。退出时撤销远端会话并清除业务会话。Token 到期或会话失效后重新登录。

业务操作鉴权
本实例的完整接口及可运行示例位于 ${window.location.origin}/guides/application-permissions.md。集成测试使用独立应用和普通用户，验证授予 reviewer 后审批返回 200，撤销后以同一 Token 再查返回 403；另用独立应用验证同名角色的授权隔离。
在「应用管理 → 业务权限」为操作标识勾选可执行的角色，并为业务服务端的 Key 开启 permissions:check。业务后端在执行操作前自行确定权限名，例如审批订单时调用 GET /v1/permissions/orders.approve，携带本应用的 X-API-Key 和当前用户的 Bearer Token。仅在 200 且 allowed === true 时继续。未知权限、角色不匹配或缺少 scope 返回 403，会话无效返回 401，服务异常时拒绝操作。涉及具体订单还需在业务端校验记录归属。
GET /v1/session/permissions 返回当前用户的 platform_role、应用自定义 roles 和有效 permissions，可用于显示业务菜单。管理员自动拥有本应用已定义的权限，普通用户的多个应用角色权限取并集。
业务系统需要管理授权时，使用专用 permissions:manage Key 及同应用平台管理员的 Bearer 会话。先 GET /v1/applications/{id}/permissions，再 PUT 到同一路径，例如 {"expected_revision":0,"custom_roles":["reviewer"],"rules":[{"permission":"orders.approve","roles":["reviewer"]}]}。GET /v1/applications/{id}/members?page=1 分页列出已分配用户。GET /v1/applications/{id}/members/{uid}/roles 读取成员版本和策略版本，再 PUT {"expected_revision":0,"policy_revision":1,"roles":["reviewer"]} 分配角色，传空数组撤销。版本请使用 GET 的实际值，遇到 409 重新读取并核对差异。应用 ID 取自服务端配置。

按需接入 Google / GitHub
仅当业务需要第三方登录时实现此段。管理员先启用相应服务商，开发者在应用设置中登记业务系统的精确回调地址。使用 auth:login，若允许新身份注册还需 auth:register 和服务商注册开关。
1. 业务服务端分别生成随机 state、code_verifier（各用 32 字节安全随机数做无填充 Base64URL 编码），保存在当前浏览器对应的服务端会话中。code_challenge 为 SHA-256(code_verifier) 的无填充 Base64URL 编码。
2. POST /v1/auth/oauth/{provider}/start，provider 取 google 或 github。提交 redirect_uri、state、code_challenge 和 code_challenge_method:"S256"。将用户浏览器跳转至响应中的 authorization_url。
3. 业务回调先核对并一次性消费与当前会话绑定的 state。使用发起授权时的同一把 Key 调用 POST /v1/auth/oauth/exchange，提交 code、原 code_verifier 和原 redirect_uri。授权码 60 秒内有效且只能使用一次。成功响应按密码登录的方式保存，随后重定向到无授权码的业务页面。

错误与验收
读取错误响应的 error 字段。分别处理 400 参数错误、401 凭据或会话失效、403 权限不足或账户停用、409 冲突、429 限流以及服务不可用。对限流退避，对一次性验证码和授权码避免自动重试。
用模拟响应或独立测试应用验证登录成功、2FA 二次提交、会话失效、缺少 scope 和退出后访问受保护页面。若实现 OAuth，再验证 state 不匹配时终止流程。最后列出已修改文件、所需 scope、部署配置和测试结果。`;

  return (
    <Card glass="regular">
      <CardHeader>
        <div className="flex items-center gap-2">
          <Sparkles className="size-4 text-primary" />
          <CardTitle>AI 接入提示词</CardTitle>
        </div>
        <CardDescription>
          复制到业务项目的 AI 编程助手中，即可让它按当前技术栈实现登录和会话管理。提示词已填入本站地址，真实 API Key 在业务服务端配置。
        </CardDescription>
        <CardAction>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => copy(prompt)}
          >
            <Copy className="size-3.5" />
            复制提示词
          </Button>
        </CardAction>
      </CardHeader>
      <CardContent>
        <Collapsible open={open} onOpenChange={setOpen}>
          <CollapsibleTrigger
            render={
              <Button type="button" variant="ghost" size="sm" className="px-2" />
            }
          >
            <ChevronDown
              className={cn(
                "size-4 transition-transform duration-200",
                open && "rotate-180",
              )}
            />
            {open ? "收起完整提示词" : "查看完整提示词"}
          </CollapsibleTrigger>
          <CollapsibleContent className="pt-3">
            <CodeBlock>
              <CodeBlockHeader>
                <CodeBlockTitle>Prompt</CodeBlockTitle>
                <CodeBlockActions>
                  <Button type="button" variant="ghost" size="icon-xs" aria-label="复制完整提示词" onClick={() => copy(prompt)}>
                    <Copy className="size-3.5" />
                  </Button>
                </CodeBlockActions>
              </CodeBlockHeader>
              <CodeBlockContent wrap className="max-h-96 overflow-y-auto text-xs leading-relaxed">
                {prompt}
              </CodeBlockContent>
            </CodeBlock>
          </CollapsibleContent>
        </Collapsible>
      </CardContent>
    </Card>
  );
}
