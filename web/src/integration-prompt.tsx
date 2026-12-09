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
管理员在「应用管理」创建应用，在「API 密钥」勾选 auth:login 和 session:read。需要自助注册时加选 auth:register。真实 Key 由业务服务端注入。完整接入指南可从 ${window.location.origin}/guides/application-integration.md 下载。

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

管理员身份
业务服务端在执行管理员操作前调用 GET /v1/session，仅在 HTTP 200 且 user.is_admin === true 时放行。200 且为 false 表示已登录的非管理员，普通功能仍可使用，管理员操作返回 403。查询失败或字段缺失时终止管理员操作。用独立账户验证管理员、非管理员、跨应用 Token 和退出后的请求。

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
