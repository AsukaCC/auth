import { useEffect, useState } from "react";
import {
  AlertCircle,
  ExternalLink,
  Github,
  Globe,
  Info,
  Link2,
  ShieldCheck,
  X,
} from "lucide-react";
import { Alert, AlertDescription } from "@asukacc/liquid-sc/alert";
import { Button, buttonVariants } from "@asukacc/liquid-sc/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@asukacc/liquid-sc/card";
import { Checkbox } from "@asukacc/liquid-sc/checkbox";
import { Field, FieldDescription, FieldLabel } from "@asukacc/liquid-sc/field";
import { Input } from "@asukacc/liquid-sc/input";
import { Separator } from "@asukacc/liquid-sc/separator";
import { Spinner } from "@asukacc/liquid-sc/spinner";
import { Textarea } from "@asukacc/liquid-sc/textarea";

type API = (path: string, method?: string, data?: unknown) => Promise<any>;
type Provider = "google" | "github";
const names: Record<Provider, string> = { google: "Google", github: "GitHub" };
const providers: Provider[] = ["google", "github"];
const errors: Record<string, string> = {
  invalid_state: "授权已过期或与当前浏览器不匹配，请重新开始。",
  config_changed: "登录配置已变更，请重新开始。",
  cancelled: "已取消第三方授权。",
  provider_failed: "第三方授权失败，请确认该身份的主邮箱已验证后重试。",
  binding_required:
    "此邮箱已有账户，请先使用原账户登录，再到「账户安全」绑定第三方身份。",
  registration_disabled:
    "此身份尚未绑定账户，且当前未开放第三方注册。请先登录已有账户进行绑定。",
  unavailable: "账户不可用，请联系管理员。",
};

export function oauthReturnError(code: string) {
  return errors[code] || "第三方授权未完成，请重试。";
}

function ProviderIcon({ provider }: { provider: Provider }) {
  return provider === "github" ? (
    <Github className="size-4" aria-hidden="true" />
  ) : (
    <Globe className="size-4" aria-hidden="true" />
  );
}

function ErrorAlert({ error }: { error: string }) {
  if (!error) return null;
  return (
    <Alert variant="destructive" role="alert">
      <AlertCircle className="size-4" />
      <AlertDescription>{error}</AlertDescription>
    </Alert>
  );
}

function Credentials({
  idPrefix,
  tfa,
  password,
  code,
  onPassword,
  onCode,
}: {
  idPrefix: string;
  tfa: boolean;
  password: string;
  code: string;
  onPassword: (s: string) => void;
  onCode: (s: string) => void;
}) {
  return (
    <div className="space-y-3">
      <Field>
        <FieldLabel htmlFor={`${idPrefix}-password`}>当前账户密码</FieldLabel>
        <Input
          id={`${idPrefix}-password`}
          type="password"
          autoComplete="current-password"
          required
          maxLength={72}
          value={password}
          onChange={(e) => onPassword(e.target.value)}
        />
      </Field>
      {tfa && (
        <Field>
          <FieldLabel htmlFor={`${idPrefix}-code`}>两步验证码或备用码</FieldLabel>
          <Input
            id={`${idPrefix}-code`}
            autoComplete="one-time-code"
            required
            maxLength={20}
            value={code}
            onChange={(e) => onCode(e.target.value)}
          />
        </Field>
      )}
    </div>
  );
}

export function OAuthLogin({ api }: { api: API }) {
  const [available, setAvailable] = useState<Provider[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    api("/api/auth/oauth/providers")
      .then((data) => {
        if (active)
          setAvailable(
            data.providers.map((p: { provider: Provider }) => p.provider),
          );
      })
      .catch(() => {
        if (active) setError("第三方登录入口加载失败，请刷新重试。");
      });
    return () => {
      active = false;
    };
  }, [api]);

  if (!available.length) return <ErrorAlert error={error} />;

  return (
    <div className="mt-5 space-y-3">
      <div className="relative flex items-center gap-3 text-xs text-muted-foreground">
        <Separator className="flex-1" />
        <span>或使用第三方身份</span>
        <Separator className="flex-1" />
      </div>
      <ErrorAlert error={error} />
      <div className="grid gap-2 sm:grid-cols-2">
        {available.map((provider) => (
          <Button
            key={provider}
            type="button"
            variant="outline"
            className="w-full"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              setError("");
              try {
                const result = await api(
                  `/api/auth/oauth/${provider}/start`,
                  "POST",
                  { intent: "login" },
                );
                location.assign(result.authorization_url);
              } catch (e) {
                setError((e as Error).message);
                setBusy(false);
              }
            }}
          >
            <ProviderIcon provider={provider} />
            {names[provider]} 登录
          </Button>
        ))}
      </div>
    </div>
  );
}

type Pending = {
  provider: Provider;
  intent: string;
  email: string;
  name: string;
  requires_2fa: boolean;
  requires_registration: boolean;
  application: string;
};

export function OAuthCompletion({
  api,
  onDone,
  onCancel,
}: {
  api: API;
  onDone: (bound: boolean) => Promise<void>;
  onCancel: () => void;
}) {
  const [pending, setPending] = useState<Pending | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");

  useEffect(() => {
    let active = true;
    api("/api/auth/oauth/pending")
      .then((p) => {
        if (active) {
          setPending(p);
          setName(p.name);
        }
      })
      .catch((e) => {
        if (active) setError(e.message);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [api]);

  const title =
    pending?.intent === "bind"
      ? "确认绑定第三方身份"
      : pending?.requires_registration
        ? "完成账户注册"
        : "确认第三方登录";

  return (
    <main className="auth-ambient-bg flex min-h-screen items-center justify-center p-4">
      <Card
        glass="thick"
        className="w-full max-w-md"
        aria-labelledby="oauth-title"
      >
        <CardHeader className="items-center text-center">
          <img
            src="/brand-mark.svg"
            alt=""
            width="48"
            height="48"
            className="mb-2 rounded-xl"
          />
          <CardTitle>
            <h1 id="oauth-title" className="text-xl font-semibold">
              {title}
            </h1>
          </CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <ErrorAlert error={error} />
          {loading && (
            <div
              className="flex items-center justify-center gap-2 py-4 text-sm text-muted-foreground"
              role="status"
            >
              <Spinner className="size-4" />
              正在验证授权…
            </div>
          )}
          {pending && (
            <>
              <p className="text-sm text-muted-foreground">
                已验证 {names[pending.provider]} 身份{" "}
                <strong className="font-medium text-foreground">
                  {pending.email}
                </strong>
                。
              </p>
              {pending.application && (
                <Alert>
                  <Info className="size-4" />
                  <AlertDescription>
                    你正在登录应用「{pending.application}
                    」。确认后会返回该应用，由其服务端交换专属会话。
                  </AlertDescription>
                </Alert>
              )}
              {pending.intent === "bind" && (
                <p className="text-sm text-muted-foreground">
                  将此身份绑定到当前登录的 Auth Center 账户，之后可用于登录。
                </p>
              )}
              {pending.requires_registration && (
                <p className="text-sm text-muted-foreground">
                  设置本地密码，方便后续管理账户安全和找回账户。新账户的角色为普通用户。
                </p>
              )}
              <form
                className="space-y-4"
                onSubmit={async (e) => {
                  e.preventDefault();
                  if (busy) return;
                  setBusy(true);
                  setError("");
                  try {
                    const result = await api("/api/auth/oauth/complete", "POST", {
                      name,
                      password,
                      code,
                    });
                    if (result.redirect_url) {
                      location.assign(result.redirect_url);
                      return;
                    }
                    await onDone(!!result.bound);
                  } catch (e) {
                    setError((e as Error).message);
                  } finally {
                    setBusy(false);
                    setPassword("");
                    setCode("");
                  }
                }}
              >
                {pending.requires_registration && (
                  <>
                    <Field>
                      <FieldLabel htmlFor="oauth-name">姓名</FieldLabel>
                      <Input
                        id="oauth-name"
                        required
                        maxLength={80}
                        autoComplete="name"
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                      />
                    </Field>
                    <Field>
                      <FieldLabel htmlFor="oauth-password">
                        本地密码（10–72 字节）
                      </FieldLabel>
                      <Input
                        id="oauth-password"
                        required
                        type="password"
                        minLength={10}
                        maxLength={72}
                        autoComplete="new-password"
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                      />
                    </Field>
                  </>
                )}
                {pending.requires_2fa && (
                  <Field>
                    <FieldLabel htmlFor="oauth-code">
                      两步验证码或备用码
                    </FieldLabel>
                    <Input
                      id="oauth-code"
                      required
                      autoComplete="one-time-code"
                      maxLength={20}
                      value={code}
                      onChange={(e) => setCode(e.target.value)}
                    />
                  </Field>
                )}
                <Button type="submit" className="w-full" disabled={busy}>
                  {busy ? (
                    <Spinner className="size-4" />
                  ) : (
                    <ShieldCheck className="size-4" />
                  )}
                  {pending.intent === "bind"
                    ? "确认绑定"
                    : pending.requires_registration
                      ? "注册并继续"
                      : "确认登录"}
                </Button>
              </form>
            </>
          )}
          <div className="text-center">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                try {
                  await api("/api/auth/oauth/cancel", "POST");
                  onCancel();
                } catch (e) {
                  setError((e as Error).message);
                  setBusy(false);
                }
              }}
            >
              取消并返回
            </Button>
          </div>
        </CardContent>
      </Card>
    </main>
  );
}

type Identity = { provider: Provider; email: string; created_at: number };

export function OAuthBindings({
  api,
  tfa,
  onChanged,
}: {
  api: API;
  tfa: boolean;
  onChanged: () => Promise<void>;
}) {
  const [identities, setIdentities] = useState<Identity[]>([]);
  const [enabled, setEnabled] = useState<Provider[]>([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [action, setAction] = useState<{
    provider: Provider;
    unlink: boolean;
  } | null>(null);
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");

  const load = async () => {
    const [links, config] = await Promise.all([
      api("/api/account/identities"),
      api("/api/auth/oauth/providers"),
    ]);
    setIdentities(links.identities);
    setEnabled(config.providers.map((p: { provider: Provider }) => p.provider));
  };

  useEffect(() => {
    void load()
      .catch((e) => setError(e.message))
      .finally(() => setLoading(false));
  }, [api]);

  return (
    <Card className="md:col-span-2">
      <CardHeader>
        <CardTitle>第三方账户绑定</CardTitle>
        <CardDescription>
          绑定 Google 或 GitHub，使用同一个 Auth Center 账户登录。
        </CardDescription>
        <CardAction>
          <Link2 className="size-5 text-muted-foreground" />
        </CardAction>
      </CardHeader>
      <CardContent className="space-y-4">
        <ErrorAlert error={error} />
        {message && (
          <Alert role="status">
            <Info className="size-4" />
            <AlertDescription>{message}</AlertDescription>
          </Alert>
        )}
        {loading ? (
          <div
            className="flex items-center gap-2 text-sm text-muted-foreground"
            role="status"
          >
            <Spinner className="size-4" />
            正在读取绑定…
          </div>
        ) : (
          <div className="divide-y divide-border rounded-xl border border-border">
            {providers.map((provider) => {
              const identity = identities.find((i) => i.provider === provider);
              return (
                <div
                  key={provider}
                  className="flex flex-wrap items-center gap-3 p-3.5"
                >
                  <div className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary">
                    <ProviderIcon provider={provider} />
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="text-sm font-medium">{names[provider]}</div>
                    <p className="truncate text-xs text-muted-foreground">
                      {identity
                        ? identity.email
                        : enabled.includes(provider)
                          ? "尚未绑定"
                          : "管理员尚未启用此服务"}
                    </p>
                  </div>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={busy || (!identity && !enabled.includes(provider))}
                    onClick={() => {
                      setAction({ provider, unlink: !!identity });
                      setPassword("");
                      setCode("");
                      setError("");
                      setMessage("");
                    }}
                  >
                    {identity ? "解绑" : "绑定"}
                  </Button>
                </div>
              );
            })}
          </div>
        )}
        <p className="text-xs text-muted-foreground">
          第三方邮箱可以与登录邮箱不同。相同邮箱不会自动合并账户；解绑会结束其他设备和应用会话，当前会话保留。
        </p>
        {action && (
          <form
            className="space-y-4 rounded-xl border border-border bg-muted/30 p-4"
            onSubmit={async (e) => {
              e.preventDefault();
              if (busy) return;
              setBusy(true);
              setError("");
              try {
                if (action.unlink) {
                  await api(
                    `/api/account/identities/${action.provider}/unlink`,
                    "POST",
                    { password, code },
                  );
                  setAction(null);
                  setMessage("已解除绑定，并结束其他会话。");
                  await load();
                  await onChanged();
                } else {
                  const result = await api(
                    `/api/auth/oauth/${action.provider}/start`,
                    "POST",
                    { intent: "bind", password, code },
                  );
                  location.assign(result.authorization_url);
                }
              } catch (e) {
                setError((e as Error).message);
              } finally {
                setBusy(false);
                setPassword("");
                setCode("");
              }
            }}
          >
            <h3 className="text-sm font-semibold">
              {action.unlink ? "解除" : "添加"} {names[action.provider]} 绑定
            </h3>
            <Credentials
              idPrefix={`bind-${action.provider}`}
              tfa={tfa}
              password={password}
              code={code}
              onPassword={setPassword}
              onCode={setCode}
            />
            <div className="flex flex-wrap gap-2">
              <Button type="submit" disabled={busy}>
                {busy && <Spinner className="size-4" />}
                {action.unlink ? "确认解绑" : "验证并前往授权"}
              </Button>
              <Button
                type="button"
                variant="outline"
                disabled={busy}
                onClick={() => {
                  setAction(null);
                  setPassword("");
                  setCode("");
                }}
              >
                取消
              </Button>
            </div>
          </form>
        )}
      </CardContent>
    </Card>
  );
}

type Configuration = {
  provider: Provider;
  enabled: boolean;
  client_id: string;
  has_secret: boolean;
  allow_signup: boolean;
  revision: string;
  callback_url: string;
};

function ProviderSettings({
  api,
  config,
  tfa,
  onSaved,
}: {
  api: API;
  config: Configuration;
  tfa: boolean;
  onSaved: () => Promise<void>;
}) {
  const [enabled, setEnabled] = useState(config.enabled);
  const [clientID, setClientID] = useState(config.client_id);
  const [secret, setSecret] = useState("");
  const [signup, setSignup] = useState(config.allow_signup);
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");

  return (
    <Card>
      <CardHeader>
        <div className="flex items-center gap-2">
          <ProviderIcon provider={config.provider} />
          <CardTitle>{names[config.provider]}</CardTitle>
        </div>
        <CardDescription>
          {config.provider === "google"
            ? "在 Google Cloud 创建 Web 应用 OAuth 客户端，并配置同意屏幕；测试阶段需加入测试用户。"
            : "在 GitHub Developer settings 创建 OAuth App，填写站点首页与以下回调地址。"}
        </CardDescription>
        <CardAction>
          <a
            className={buttonVariants({ variant: "ghost", size: "sm" })}
            href={
              config.provider === "google"
                ? "https://console.cloud.google.com/apis/credentials"
                : "https://github.com/settings/developers"
            }
            target="_blank"
            rel="noreferrer"
          >
            创建 OAuth 应用
            <ExternalLink className="size-3.5" />
          </a>
        </CardAction>
      </CardHeader>
      <CardContent className="space-y-4">
        <Field>
          <FieldLabel htmlFor={`oauth-cb-${config.provider}`}>
            授权回调地址（精确登记）
          </FieldLabel>
          <Input
            id={`oauth-cb-${config.provider}`}
            readOnly
            value={config.callback_url}
            onFocus={(e) => e.target.select()}
            className="font-mono text-xs"
          />
        </Field>
        <ErrorAlert error={error} />
        {message && (
          <Alert role="status">
            <Info className="size-4" />
            <AlertDescription>{message}</AlertDescription>
          </Alert>
        )}
        <form
          className="space-y-4"
          onSubmit={async (e) => {
            e.preventDefault();
            if (busy) return;
            setBusy(true);
            setError("");
            setMessage("");
            try {
              await api(`/api/admin/oauth/${config.provider}`, "PUT", {
                enabled,
                client_id: clientID,
                client_secret: secret,
                allow_signup: signup,
                expected_revision: config.revision,
                password,
                code,
              });
              setMessage("配置已保存。");
              await onSaved();
            } catch (e) {
              setError((e as Error).message);
            } finally {
              setBusy(false);
              setPassword("");
              setCode("");
              setSecret("");
            }
          }}
        >
          <label className="flex cursor-pointer items-center gap-2.5 rounded-xl border border-border bg-muted/30 p-3 text-sm">
            <Checkbox
              checked={enabled}
              onCheckedChange={(checked) => setEnabled(checked === true)}
            />
            <span>启用 {names[config.provider]} 登录和绑定</span>
          </label>
          <Field>
            <FieldLabel htmlFor={`oauth-cid-${config.provider}`}>
              Client ID
            </FieldLabel>
            <Input
              id={`oauth-cid-${config.provider}`}
              required={enabled}
              autoComplete="off"
              maxLength={500}
              value={clientID}
              onChange={(e) => setClientID(e.target.value)}
            />
          </Field>
          <Field>
            <FieldLabel htmlFor={`oauth-secret-${config.provider}`}>
              Client Secret{config.has_secret ? "（已保存，留空保留）" : ""}
            </FieldLabel>
            <Input
              id={`oauth-secret-${config.provider}`}
              type="password"
              required={enabled && !config.has_secret}
              autoComplete="new-password"
              maxLength={2000}
              value={secret}
              onChange={(e) => setSecret(e.target.value)}
            />
          </Field>
          <label className="flex cursor-pointer items-center gap-2.5 rounded-xl border border-border bg-muted/30 p-3 text-sm">
            <Checkbox
              checked={signup}
              onCheckedChange={(checked) => setSignup(checked === true)}
            />
            <span>允许首次授权的身份注册普通用户账户</span>
          </label>
          <p className="text-xs text-muted-foreground">
            未开放注册时，仅已绑定身份可以登录。关闭服务保留原有绑定；修改配置将使进行中的授权失效。
          </p>
          <Separator />
          <Credentials
            idPrefix={`admin-${config.provider}`}
            tfa={tfa}
            password={password}
            code={code}
            onPassword={setPassword}
            onCode={setCode}
          />
          <Button type="submit" disabled={busy}>
            {busy && <Spinner className="size-4" />}
            保存配置
          </Button>
        </form>
      </CardContent>
    </Card>
  );
}

export function OAuthAdmin({ api, tfa }: { api: API; tfa: boolean }) {
  const [configs, setConfigs] = useState<Configuration[]>([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [message, setMessage] = useState("");

  const load = async () => {
    const result = await api("/api/admin/oauth");
    setConfigs(result.providers);
  };

  useEffect(() => {
    void load()
      .catch((e) => setError(e.message))
      .finally(() => setLoading(false));
  }, [api]);

  return (
    <div className="space-y-5">
      <Alert>
        <Info className="size-4" />
        <AlertDescription>
          生产环境请先设置实际的 AUTH_PUBLIC_URL 与 HTTPS。Client Secret
          加密保存，接口不返回已保存的明文；管理员修改配置需要重新验证身份。
        </AlertDescription>
      </Alert>
      <ErrorAlert error={error} />
      {message && (
        <Alert role="status">
          <Info className="size-4" />
          <AlertDescription>{message}</AlertDescription>
        </Alert>
      )}
      {loading && (
        <div
          className="flex items-center gap-2 text-sm text-muted-foreground"
          role="status"
        >
          <Spinner className="size-4" />
          正在读取登录服务配置…
        </div>
      )}
      <div className="grid gap-5 lg:grid-cols-2">
        {configs.map((config) => (
          <ProviderSettings
            key={`${config.provider}-${config.revision}`}
            api={api}
            config={config}
            tfa={tfa}
            onSaved={async () => {
              await load();
              setMessage(`${names[config.provider]} 配置已保存。`);
            }}
          />
        ))}
      </div>
    </div>
  );
}

export function ApplicationOAuthSettings({
  api,
  appID,
}: {
  api: API;
  appID: string;
}) {
  const [uris, setURIs] = useState("");
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [opened, setOpened] = useState(false);

  useEffect(() => {
    if (!opened) return;
    let active = true;
    api(`/api/applications/${appID}/oauth`)
      .then((data) => {
        if (active) setURIs(data.redirect_uris.join("\n"));
      })
      .catch((e) => {
        if (active) setError(e.message);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [api, appID, opened]);

  return (
    <div className="border-t border-border pt-3">
      <Button
        type="button"
        variant="ghost"
        size="sm"
        className="w-full justify-between px-2 text-xs"
        aria-expanded={opened}
        onClick={() => setOpened(!opened)}
      >
        <span className="flex items-center gap-1.5">
          <Link2 className="size-3.5" />
          第三方登录回调地址
        </span>
        {opened && <X className="size-3.5" />}
      </Button>
      {opened && (
        <div className="mt-3 space-y-3">
          <ErrorAlert error={error} />
          {message && (
            <p className="text-xs text-primary" role="status">
              {message}
            </p>
          )}
          {loading ? (
            <div
              className="flex items-center gap-2 text-xs text-muted-foreground"
              role="status"
            >
              <Spinner className="size-3.5" />
              正在读取…
            </div>
          ) : (
            <form
              className="space-y-3"
              onSubmit={async (e) => {
                e.preventDefault();
                setBusy(true);
                setError("");
                setMessage("");
                try {
                  await api(`/api/applications/${appID}/oauth`, "PUT", {
                    redirect_uris: uris
                      .split("\n")
                      .map((u) => u.trim())
                      .filter(Boolean),
                  });
                  setMessage("回调地址已保存。");
                } catch (e) {
                  setError((e as Error).message);
                } finally {
                  setBusy(false);
                }
              }}
            >
              <Field>
                <FieldLabel htmlFor={`app-oauth-${appID}`}>
                  应用回调地址，每行一个，最多 10 个
                </FieldLabel>
                <Textarea
                  id={`app-oauth-${appID}`}
                  rows={3}
                  value={uris}
                  onChange={(e) => setURIs(e.target.value)}
                  placeholder="https://app.example.com/auth/callback"
                  className="font-mono text-xs"
                />
                <FieldDescription>
                  需精确匹配，禁止通配符；本机开发允许 localhost / 127.0.0.1 的
                  HTTP 地址。服务商的授权回调地址在管理员配置中填写。
                </FieldDescription>
              </Field>
              <Button
                type="submit"
                variant="outline"
                size="sm"
                disabled={busy}
              >
                {busy ? "保存中…" : "保存回调地址"}
              </Button>
            </form>
          )}
        </div>
      )}
    </div>
  );
}

export function OAuthDocs() {
  return (
    <Card>
      <CardHeader>
        <CardTitle>Google / GitHub 登录与账户绑定</CardTitle>
        <CardDescription>
          管理员在「第三方登录」配置服务商 Client ID、Client Secret
          和回调地址；账户持有人可在「账户安全」绑定和解绑。相同邮箱不会自动合并，已有账户必须先登录后绑定。
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-3 text-sm leading-relaxed text-muted-foreground">
        <h3 className="font-medium text-foreground">业务应用授权码流程</h3>
        <ol className="list-decimal space-y-2 pl-5">
          <li>
            在「应用管理」登记精确回调地址。在服务端生成随机 state 和 PKCE
            verifier（43–128 位），计算 BASE64URL(SHA256(verifier))。
          </li>
          <li>
            服务端携带具有 auth:login 权限的 X-API-Key，POST
            /v1/auth/oauth/google/start 或 /v1/auth/oauth/github/start，提交
            redirect_uri、state、code_challenge 和 code_challenge_method: S256。
          </li>
          <li>
            将用户浏览器跳转到返回的 authorization_url。用户在身份中心确认登录，已启用
            2FA 时仍需验证码；注册还要求服务商开放注册及 Key 拥有 auth:register
            权限。
          </li>
          <li>
            应用回调校验与原浏览器会话绑定的 state，再由服务端 POST
            /v1/auth/oauth/exchange，提交 code、code_verifier、redirect_uri
            并携带原 X-API-Key。授权码 60 秒有效、仅使用一次。
          </li>
          <li>
            交换成功返回 access_token、token_type、expires_in、user，与密码登录一致。后续调用
            /v1/session 时继续携带该应用的 X-API-Key 与 Bearer Token。
          </li>
        </ol>
        <p>
          API Key、verifier 和 Bearer Token
          保留在应用服务端。授权码绑定原始 Key、应用及精确回调地址；撤销
          Key、停用所有者、取消绑定或变更认证配置均会使待处理授权失效。业务应用不会获取身份中心的管理
          Cookie。
        </p>
      </CardContent>
    </Card>
  );
}
