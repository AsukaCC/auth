import React, { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import {
  AlertCircle,
  AlertTriangle,
  AppWindow,
  ArrowRight,
  ArrowUpRight,
  BookOpen,
  Check,
  ChevronRight,
  Clock3,
  Code2,
  Copy,
  DownloadCloud,
  Fingerprint,
  Globe,
  Info,
  KeyRound,
  LayoutDashboard,
  LifeBuoy,
  LockKeyhole,
  LogOut,
  Mail,
  Monitor,
  Moon,
  Plus,
  RefreshCw,
  ScrollText,
  Search,
  Settings2,
  Shield,
  ShieldCheck,
  Sparkles,
  Sun,
  Terminal,
  Users,
} from "lucide-react";
import { QRCodeSVG } from "qrcode.react";
import { Alert, AlertDescription } from "@asukacc/liquid-sc/alert";
import { Avatar, AvatarFallback } from "@asukacc/liquid-sc/avatar";
import { Badge } from "@asukacc/liquid-sc/badge";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from "@asukacc/liquid-sc/breadcrumb";
import { Button, buttonVariants } from "@asukacc/liquid-sc/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from "@asukacc/liquid-sc/card";
import { Checkbox } from "@asukacc/liquid-sc/checkbox";
import {
  CodeBlock,
  CodeBlockActions,
  CodeBlockContent,
  CodeBlockCopyButton,
  CodeBlockFooter,
  CodeBlockHeader,
  CodeBlockTitle,
} from "@asukacc/liquid-sc/code-block";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@asukacc/liquid-sc/dialog";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@asukacc/liquid-sc/empty";
import {
  Field as LiquidField,
  FieldDescription,
  FieldLabel,
} from "@asukacc/liquid-sc/field";
import { Input } from "@asukacc/liquid-sc/input";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@asukacc/liquid-sc/input-group";
import { LiquidLocaleProvider } from "@asukacc/liquid-sc/locale";
import {
  NativeSelect,
  NativeSelectOption,
} from "@asukacc/liquid-sc/native-select";
import { Separator } from "@asukacc/liquid-sc/separator";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  SidebarRail,
  SidebarTrigger,
  useSidebar,
} from "@asukacc/liquid-sc/sidebar";
import { Spinner } from "@asukacc/liquid-sc/spinner";
import { Switch } from "@asukacc/liquid-sc/switch";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@asukacc/liquid-sc/table";
import { Textarea } from "@asukacc/liquid-sc/textarea";
import { Toaster, toast } from "@asukacc/liquid-sc/toast";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@asukacc/liquid-sc/tooltip";
import { cn } from "@asukacc/liquid-sc/utils";

import "./style.css";
import { AdminInsights, ProfileEditor } from "./insights";
import { actionLabel } from "./audit";
import { Deployment } from "./deployment";
import { IntegrationPrompt } from "./integration-prompt";
import { ApplicationPermissions } from "./application-permissions";
import {
  navigate,
  pageForPath,
  RouteLink,
  usePath,
  userIdForPath,
  type Page,
} from "./routes";
import {
  OAuthLogin,
  OAuthCompletion,
  OAuthBindings,
  OAuthAdmin,
  ApplicationOAuthSettings,
  OAuthDocs,
  oauthReturnError,
} from "./oauth";
import { useTheme, type ThemeMode } from "./theme";

type User = {
  id: string;
  email: string;
  name: string;
  role: string;
  tfa: boolean;
  disabled: boolean;
  created_at: number;
};
type Session = {
  id: string;
  app_id: string;
  app_name: string;
  ip: string;
  agent: string;
  last_seen: number;
  created_at: number;
  expires_at: number;
  online: boolean;
  current: boolean;
};
type Application = {
  id: string;
  name: string;
  description: string;
  key_count: number;
};
type APIKey = {
  id: string;
  app_name: string;
  name: string;
  prefix: string;
  scopes: string[];
  revoked: boolean;
  last_used: number;
};
type Audit = {
  action: string;
  detail: string;
  email: string;
  ip: string;
  created_at: number;
};
type Appeal = {
  id: string;
  email: string;
  contact: string;
  reason: string;
  status: string;
  note: string;
  created_at: number;
};
type MailConfig = {
  enabled: boolean;
  host: string;
  port: number;
  username: string;
  from: string;
  tls: string;
  has_password: boolean;
};
type Modal = { type: string; data?: any };

const labels: Record<Page, string> = {
  overview: "概览",
  sessions: "登录会话",
  security: "账户安全",
  profile: "个人资料",
  analytics: "用户分析",
  deployment: "系统更新",
  oauth: "第三方登录",
  applications: "应用管理",
  keys: "API 密钥",
  users: "用户与权限",
  mail: "邮件服务",
  appeals: "找回申诉",
  audit: "审计日志",
  docs: "接入文档",
};

const icons: Record<Page, React.ElementType> = {
  overview: LayoutDashboard,
  sessions: Monitor,
  security: ShieldCheck,
  profile: Fingerprint,
  analytics: Users,
  deployment: DownloadCloud,
  oauth: Globe,
  applications: AppWindow,
  keys: KeyRound,
  users: Users,
  mail: Mail,
  appeals: LifeBuoy,
  audit: ScrollText,
  docs: Code2,
};

const roleLabel: Record<string, string> = {
  admin: "管理员",
  developer: "开发者",
  user: "普通用户",
};

const themeLabels: Record<ThemeMode, string> = {
  system: "跟随系统外观",
  light: "浅色外观",
  dark: "深色外观",
};

const time = (n: number) =>
  n
    ? new Date(n * 1000).toLocaleString("zh-CN", {
        month: "2-digit",
        day: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
      })
    : "尚未使用";

const ago = (n: number) => {
  const s = Math.max(0, Math.floor(Date.now() / 1000) - n);
  return s < 60
    ? "刚刚"
    : s < 3600
      ? `${Math.floor(s / 60)} 分钟前`
      : s < 86400
        ? `${Math.floor(s / 3600)} 小时前`
        : time(n);
};

const fields = (e: React.FormEvent<HTMLFormElement>) =>
  Object.fromEntries(new FormData(e.currentTarget));

async function api(path: string, method = "GET", data?: unknown) {
  const res = await fetch(path, {
    method,
    credentials: "same-origin",
    headers: data ? { "Content-Type": "application/json" } : undefined,
    body: data ? JSON.stringify(data) : undefined,
  });
  const body = await res.json();
  if (!res.ok) {
    const err = new Error(body.error || "请求失败") as Error & {
      status: number;
    };
    err.status = res.status;
    throw err;
  }
  return body;
}

function ThemeToggle({
  mode,
  onCycle,
}: {
  mode: ThemeMode;
  onCycle: () => void;
}) {
  const Icon = mode === "dark" ? Moon : mode === "light" ? Sun : Monitor;
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={`切换外观：${themeLabels[mode]}`}
            onClick={onCycle}
          />
        }
      >
        <Icon className="size-4" />
      </TooltipTrigger>
      <TooltipContent>{themeLabels[mode]}</TooltipContent>
    </Tooltip>
  );
}

function EmptyState({
  icon: Icon = AppWindow,
  title,
  description,
  action,
}: {
  icon?: React.ElementType;
  title: string;
  description: string;
  action?: React.ReactNode;
}) {
  return (
    <Empty className="border-0 py-10">
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <Icon className="size-5" />
        </EmptyMedia>
        <EmptyTitle>{title}</EmptyTitle>
        <EmptyDescription>{description}</EmptyDescription>
      </EmptyHeader>
      {action && <EmptyContent>{action}</EmptyContent>}
    </Empty>
  );
}

function IdentityVisual({ compact = false }: { compact?: boolean }) {
  return (
    <div
      className={cn(
        "relative mx-auto flex shrink-0 items-center justify-center select-none",
        compact ? "size-44 sm:size-48" : "size-64",
      )}
      aria-hidden="true"
    >
      <div className="absolute inset-4 rounded-full bg-primary/15 blur-2xl" />
      <div className="auth-orbit-slow absolute inset-1 rounded-full border border-dashed border-primary/25" />
      <div className="auth-orbit-reverse absolute inset-7 rounded-full border border-border/80" />
      <div
        className={cn(
          "relative flex items-center justify-center rounded-3xl border border-border/70 bg-card/75 text-primary shadow-sm backdrop-blur-md",
          compact ? "size-20" : "size-28",
        )}
      >
        <Fingerprint size={compact ? 42 : 60} strokeWidth={1.2} />
      </div>
      <div className="absolute top-3 -left-2 flex items-center gap-1.5 rounded-full border border-border/80 bg-card/85 px-2.5 py-1 text-xs font-medium shadow-xs backdrop-blur-md">
        <AppWindow className="size-3.5 text-primary" />
        <span>应用连接</span>
      </div>
      <div className="absolute -right-2 bottom-4 flex items-center gap-1.5 rounded-full border border-border/80 bg-card/85 px-2.5 py-1 text-xs font-medium shadow-xs backdrop-blur-md">
        <ShieldCheck className="size-3.5 text-primary" />
        <span>身份保护</span>
      </div>
      <div className="absolute right-4 top-3 flex size-8 items-center justify-center rounded-full border border-border/80 bg-card/85 text-primary shadow-xs backdrop-blur-md">
        <KeyRound className="size-4" />
      </div>
    </div>
  );
}

function FormField({
  id,
  label,
  children,
  hint,
}: {
  id?: string;
  label: string;
  children: React.ReactNode;
  hint?: string;
}) {
  return (
    <LiquidField>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      {children}
      {hint && <FieldDescription>{hint}</FieldDescription>}
    </LiquidField>
  );
}

function AppSidebar({
  user,
  page,
  visibleNav,
  pending,
  version,
  onLogout,
}: {
  user: User;
  page: Page;
  visibleNav: Page[];
  pending: number;
  version: string;
  onLogout: () => void;
}) {
  const { setOpenMobile } = useSidebar();
  const workspacePages = visibleNav.filter((p) =>
    ["overview", "sessions", "security", "profile"].includes(p),
  );
  const managePages = visibleNav.filter((p) =>
    [
      "applications",
      "keys",
      "analytics",
      "users",
      "oauth",
      "mail",
      "appeals",
      "deployment",
    ].includes(p),
  );
  const morePages = visibleNav.filter((p) => ["audit", "docs"].includes(p));

  const renderNavGroup = (title: string, items: Page[]) => {
    if (!items.length) return null;
    return (
      <SidebarGroup>
        <SidebarGroupLabel>{title}</SidebarGroupLabel>
        <SidebarGroupContent>
          <SidebarMenu>
            {items.map((p) => {
              const Icon = icons[p];
              return (
                <SidebarMenuItem key={p}>
                  <SidebarMenuButton
                    isActive={page === p}
                    tooltip={labels[p]}
                    render={
                      <RouteLink
                        to={p}
                        aria-current={page === p ? "page" : undefined}
                        onClick={() => setOpenMobile(false)}
                      />
                    }
                  >
                    <Icon className="size-4" />
                    <span>{labels[p]}</span>
                    {p === "docs" && (
                      <ArrowUpRight className="ms-auto size-3.5 text-muted-foreground" />
                    )}
                  </SidebarMenuButton>
                  {p === "appeals" && pending > 0 && (
                    <SidebarMenuBadge>{pending}</SidebarMenuBadge>
                  )}
                </SidebarMenuItem>
              );
            })}
          </SidebarMenu>
        </SidebarGroupContent>
      </SidebarGroup>
    );
  };

  return (
    <Sidebar variant="inset" collapsible="icon" glass="thick">
      <SidebarHeader className="p-3">
        <SidebarMenu>
          <SidebarMenuItem>
            <SidebarMenuButton
              size="lg"
              render={
                <RouteLink
                  to="overview"
                  onClick={() => setOpenMobile(false)}
                />
              }
            >
              <img
                src="/brand-mark.svg"
                width="32"
                height="32"
                alt=""
                className="size-8 shrink-0 rounded-lg"
              />
              <div className="grid flex-1 text-left text-sm leading-tight">
                <span className="truncate font-semibold">Auth Center</span>
                <span className="truncate text-xs text-muted-foreground">
                  身份与访问管理
                </span>
              </div>
              <Badge variant="secondary" className="text-[10px]">
                控制台
              </Badge>
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarHeader>

      <SidebarContent>
        {renderNavGroup("工作空间", workspacePages)}
        {renderNavGroup("开发与管理", managePages)}
        {renderNavGroup("更多", morePages)}
      </SidebarContent>

      <SidebarFooter className="gap-2 p-3">
        <div className="flex items-center gap-2 rounded-xl border border-border/60 bg-muted/40 px-2.5 py-1.5 text-xs text-muted-foreground group-data-[collapsible=icon]:hidden">
          <span className="size-2 shrink-0 rounded-full bg-primary" />
          <span className="truncate">身份服务 · {version}</span>
        </div>
        <div className="flex items-center gap-2.5 rounded-xl p-1.5 group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:p-0">
          <Avatar size="sm">
            <AvatarFallback>
              {user.name.slice(0, 1).toUpperCase()}
            </AvatarFallback>
          </Avatar>
          <div className="min-w-0 flex-1 leading-tight group-data-[collapsible=icon]:hidden">
            <div className="truncate text-sm font-medium">{user.name}</div>
            <div className="truncate text-xs text-muted-foreground">
              {roleLabel[user.role]}
            </div>
          </div>
          <Tooltip>
            <TooltipTrigger
              render={
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  aria-label="退出登录"
                  className="shrink-0 group-data-[collapsible=icon]:hidden"
                  onClick={onLogout}
                />
              }
            >
              <LogOut className="size-4" />
            </TooltipTrigger>
            <TooltipContent>退出登录</TooltipContent>
          </Tooltip>
        </div>
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  );
}

function MailSettingsForm({
  mail,
  userEmail,
  busy,
  onSave,
  onTest,
}: {
  mail: MailConfig;
  userEmail: string;
  busy: boolean;
  onSave: (payload: {
    enabled: boolean;
    host: string;
    port: number;
    username: string;
    password: string;
    from: string;
    tls: string;
  }) => Promise<void>;
  onTest: () => Promise<void>;
}) {
  const [enabled, setEnabled] = useState(mail.enabled);

  useEffect(() => {
    setEnabled(mail.enabled);
  }, [mail.enabled]);

  return (
    <form
      className="space-y-4"
      key={JSON.stringify(mail)}
      onSubmit={(e) => {
        e.preventDefault();
        const f = fields(e);
        void onSave({
          enabled,
          host: String(f.host || ""),
          port: Number(f.port),
          username: String(f.username || ""),
          password: String(f.password || ""),
          from: String(f.from || ""),
          tls: String(f.tls || "starttls"),
        });
      }}
    >
      <div className="flex items-center justify-between gap-4 rounded-xl border border-border bg-muted/30 p-3.5">
        <div className="space-y-0.5">
          <div className="text-sm font-medium">启用邮件找回</div>
          <p className="text-xs text-muted-foreground">
            关闭时，用户只能向管理员申诉找回
          </p>
        </div>
        <Switch
          aria-label="启用邮件找回"
          checked={enabled}
          onCheckedChange={setEnabled}
        />
      </div>
      <div className="grid gap-4 sm:grid-cols-[minmax(0,1fr)_8rem]">
        <FormField id="mail-host" label="SMTP 主机">
          <Input
            id="mail-host"
            name="host"
            placeholder="smtp.example.com"
            defaultValue={mail.host}
          />
        </FormField>
        <FormField id="mail-port" label="端口">
          <Input
            id="mail-port"
            name="port"
            type="number"
            min={1}
            max={65535}
            defaultValue={mail.port}
          />
        </FormField>
      </div>
      <FormField id="mail-tls" label="传输加密">
        <NativeSelect id="mail-tls" name="tls" defaultValue={mail.tls}>
          <NativeSelectOption value="starttls">
            STARTTLS（通常使用 587 端口）
          </NativeSelectOption>
          <NativeSelectOption value="tls">
            SSL / TLS（通常使用 465 端口）
          </NativeSelectOption>
        </NativeSelect>
      </FormField>
      <FormField id="mail-username" label="SMTP 用户名">
        <Input
          id="mail-username"
          name="username"
          placeholder="service@example.com"
          defaultValue={mail.username}
          autoComplete="off"
        />
      </FormField>
      <FormField
        id="mail-password"
        label="SMTP 密码 / 授权码"
        hint={
          mail.has_password
            ? "已保存密码；留空将保留现有密码"
            : "邮箱服务商可能要求使用专用授权码"
        }
      >
        <Input
          id="mail-password"
          name="password"
          type="password"
          placeholder={
            mail.has_password
              ? "••••••••（已配置）"
              : "输入邮箱密码或应用授权码"
          }
          autoComplete="new-password"
        />
      </FormField>
      <FormField id="mail-from" label="发件邮箱">
        <Input
          id="mail-from"
          name="from"
          type="email"
          placeholder="noreply@example.com"
          defaultValue={mail.from}
        />
      </FormField>
      <div className="flex flex-wrap gap-2 pt-2">
        <Button type="submit" disabled={busy}>
          {busy ? <Spinner className="size-4" /> : <Check className="size-4" />}
          保存配置
        </Button>
        <Button
          type="button"
          variant="outline"
          disabled={busy || !mail.enabled}
          onClick={() => void onTest()}
        >
          发送测试邮件至 {userEmail}
        </Button>
      </div>
    </form>
  );
}

function CreateKeyForm({
  apps,
  defaultAppId,
  admin,
  busy,
  onSubmit,
}: {
  apps: Application[];
  defaultAppId?: string;
  admin: boolean;
  busy: boolean;
  onSubmit: (payload: {
    app_id: string;
    name: string;
    scopes: string[];
  }) => Promise<void>;
}) {
  const allScopes = [
    ["auth:register", "注册账户", "允许应用创建普通用户账户"],
    ["auth:login", "账户登录", "验证密码和两步验证码，创建会话"],
    ["session:read", "读取与维护会话", "获取当前用户并更新在线心跳"],
    ["permissions:check", "鉴定业务权限", "检查当前用户能否执行本应用的指定操作"],
    ...(admin ? [["permissions:manage", "管理应用授权", "配合本应用的管理员会话管理角色、权限和用户授权"]] : []),
  ] as const;
  const [selectedScopes, setSelectedScopes] = useState<string[]>([
    "auth:register",
    "auth:login",
    "session:read",
  ]);

  const toggleScope = (scope: string, checked: boolean) => {
    setSelectedScopes((prev) =>
      checked
        ? prev.includes(scope)
          ? prev
          : [...prev, scope]
        : prev.filter((s) => s !== scope),
    );
  };

  return (
    <form
      className="space-y-4"
      onSubmit={(e) => {
        e.preventDefault();
        const data = new FormData(e.currentTarget);
        void onSubmit({
          app_id: String(data.get("app_id") || ""),
          name: String(data.get("name") || ""),
          scopes: selectedScopes,
        });
      }}
    >
      <FormField id="key-app" label="所属应用">
        <NativeSelect
          id="key-app"
          name="app_id"
          defaultValue={defaultAppId || apps[0]?.id}
          required
        >
          {apps.map((a) => (
            <NativeSelectOption key={a.id} value={a.id}>
              {a.name}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      </FormField>
      <FormField id="key-name" label="密钥名称">
        <Input
          id="key-name"
          name="name"
          placeholder="例如：生产环境服务端"
          required
          maxLength={80}
        />
      </FormField>
      <div className="space-y-2">
        <div className="text-sm font-medium">授权范围</div>
        <div className="space-y-2">
          {allScopes.map(([scope, label, desc]) => (
            <label
              key={scope}
              className="flex cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-muted/30 p-3 text-sm"
            >
              <Checkbox
                checked={selectedScopes.includes(scope)}
                onCheckedChange={(checked) =>
                  toggleScope(scope, checked === true)
                }
                className="mt-0.5"
              />
              <span className="space-y-0.5">
                <span className="block font-medium">
                  {label}{" "}
                  <code className="rounded bg-muted px-1.5 py-0.5 text-xs font-normal">
                    {scope}
                  </code>
                </span>
                <span className="block text-xs text-muted-foreground">
                  {desc}
                </span>
              </span>
            </label>
          ))}
        </div>
      </div>
      <Button type="submit" className="w-full" disabled={busy}>
        {busy && <Spinner className="size-4" />}
        生成 API 密钥
      </Button>
    </form>
  );
}

function ManageUserForm({
  account,
  busy,
  onSubmit,
}: {
  account: User;
  busy: boolean;
  onSubmit: (payload: { role: string; disabled: boolean }) => Promise<void>;
}) {
  const [disabled, setDisabled] = useState(account.disabled);
  return (
    <form
      className="space-y-4"
      onSubmit={(e) => {
        e.preventDefault();
        const f = fields(e);
        void onSubmit({
          role: String(f.role || account.role),
          disabled,
        });
      }}
    >
      <p className="text-sm text-muted-foreground">{account.email}</p>
      <FormField id="user-role" label="身份角色">
        <NativeSelect id="user-role" name="role" defaultValue={account.role}>
          <NativeSelectOption value="user">
            普通用户 — 管理自己的账户与会话
          </NativeSelectOption>
          <NativeSelectOption value="developer">
            开发者 — 管理自己已有的应用和 API Key
          </NativeSelectOption>
          <NativeSelectOption value="admin">
            管理员 — 管理全部用户与系统配置
          </NativeSelectOption>
        </NativeSelect>
      </FormField>
      <label className="flex cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-muted/30 p-3 text-sm">
        <Checkbox
          checked={disabled}
          onCheckedChange={(checked) => setDisabled(checked === true)}
          className="mt-0.5"
        />
        <span className="space-y-0.5">
          <span className="block font-medium">停用账户</span>
          <span className="block text-xs text-muted-foreground">
            撤销全部登录会话，并停用其应用 API Key
          </span>
        </span>
      </label>
      <Button type="submit" className="w-full" disabled={busy}>
        {busy && <Spinner className="size-4" />}
        保存权限
      </Button>
    </form>
  );
}

function ResolveAppealForm({
  appeal,
  busy,
  onSubmit,
}: {
  appeal: Appeal;
  busy: boolean;
  onSubmit: (payload: {
    approve: boolean;
    note: string;
    reset_2fa: boolean;
  }) => Promise<void>;
}) {
  const [reset2fa, setReset2fa] = useState(false);
  return (
    <form
      className="space-y-4"
      onSubmit={(e) => {
        e.preventDefault();
        const f = fields(e);
        void onSubmit({
          approve: f.action === "approve",
          note: String(f.note || ""),
          reset_2fa: reset2fa,
        });
      }}
    >
      <Alert>
        <AlertTriangle className="size-4" />
        <AlertDescription>
          请先通过联系信息核实账户归属，再批准申诉。
        </AlertDescription>
      </Alert>
      <div className="rounded-xl border border-border bg-muted/30 p-3 text-sm">
        <div>
          <span className="text-muted-foreground">账户：</span>
          <span className="font-medium">{appeal.email}</span>
        </div>
        <div className="mt-1">
          <span className="text-muted-foreground">联系方式：</span>
          <span>{appeal.contact}</span>
        </div>
      </div>
      <FormField id="appeal-action" label="处理结果">
        <NativeSelect id="appeal-action" name="action" defaultValue="approve">
          <NativeSelectOption value="approve">
            批准 — 生成一次性找回链接
          </NativeSelectOption>
          <NativeSelectOption value="reject">拒绝申诉</NativeSelectOption>
        </NativeSelect>
      </FormField>
      <FormField id="appeal-note" label="核实与处理说明">
        <Textarea
          id="appeal-note"
          name="note"
          required
          maxLength={2000}
          rows={3}
          placeholder="记录身份核实方式与处理依据"
        />
      </FormField>
      <label className="flex cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-muted/30 p-3 text-sm">
        <Checkbox
          checked={reset2fa}
          onCheckedChange={(checked) => setReset2fa(checked === true)}
          className="mt-0.5"
        />
        <span className="space-y-0.5">
          <span className="block font-medium">同时重置两步验证</span>
          <span className="block text-xs text-muted-foreground">
            仅在已核实验证器丢失时勾选，原备用码也将失效
          </span>
        </span>
      </label>
      <Button type="submit" className="w-full" disabled={busy}>
        {busy && <Spinner className="size-4" />}
        确认处理
      </Button>
    </form>
  );
}

function App() {
  const path = usePath();
  const route = pageForPath(path);
  const selectedUser = userIdForPath(path);
  const consolePage =
    route && Object.hasOwn(labels, route) ? (route as Page) : undefined;
  const page = consolePage ?? "overview";
  const authMode =
    route === "forgot" || route === "appeal" || route === "reset"
      ? route
      : "login";

  const theme = useTheme();

  const [status, setStatus] = useState<{
    mail_enabled: boolean;
    version: string;
    schema_version: number;
  } | null>(null);
  const [user, setUser] = useState<User | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [modal, setModal] = useState<Modal | null>(null);
  const [sessions, setSessions] = useState<Session[]>([]);
  const [apps, setApps] = useState<Application[]>([]);
  const [keys, setKeys] = useState<APIKey[]>([]);
  const [appeals, setAppeals] = useState<Appeal[]>([]);
  const [audits, setAudits] = useState<Audit[]>([]);
  const [mail, setMail] = useState<MailConfig | null>(null);
  const [search, setSearch] = useState("");
  const [refreshing, setRefreshing] = useState(false);
  const [insightsVersion, setInsightsVersion] = useState(0);

  const resetToken = useRef(
    new URLSearchParams(location.search).get("reset") || "",
  );

  const privileged = user?.role === "admin" || user?.role === "developer";
  const visibleNav: Page[] = [
    "overview",
    "sessions",
    "security",
    "profile",
    ...(privileged ? (["applications", "keys"] as const) : []),
    ...(user?.role === "admin"
      ? ([
          "analytics",
          "users",
          "oauth",
          "mail",
          "appeals",
          "deployment",
        ] as const)
      : []),
    "audit",
    "docs",
  ];

  const returnPage = pageForPath(history.state?.returnTo);
  const returnUser = userIdForPath(history.state?.returnTo);
  const permittedReturn = visibleNav.find((p) => p === returnPage) ?? "overview";

  let redirect: Page | "login" | undefined;
  if (consolePage && !user) redirect = "login";
  else if (consolePage && !visibleNav.includes(consolePage))
    redirect = "overview";
  else if (
    user &&
    route &&
    !consolePage &&
    route !== "completion" &&
    route !== "reset"
  )
    redirect = permittedReturn;

  useEffect(() => {
    if (!loading && redirect) {
      const target =
        redirect === "users" && returnUser ? { userId: returnUser } : redirect;
      navigate(target, true, redirect === "login" ? path : undefined);
    }
  }, [loading, redirect, path, returnUser]);

  useEffect(() => {
    const authTitles: Record<string, string> = {
      login: "登录",
      forgot: "找回密码",
      reset: "重置密码",
      appeal: "账户申诉",
    };
    let title = authTitles[authMode] + " · Auth Center · 身份与访问管理";
    if (!route) title = "页面不存在 · Auth Center";
    if (route === "completion") title = "第三方登录确认 · Auth Center";
    if (consolePage) title = labels[consolePage] + " · Auth Center";
    if (selectedUser) title = "用户详情 · Auth Center";
    document.title = title;
    const robots = document.querySelector<HTMLMetaElement>(
      'meta[name="robots"]',
    );
    if (robots)
      robots.content =
        user || route !== "login" || location.search
          ? "noindex, nofollow, noarchive"
          : "index, follow";
  }, [user?.id, authMode, consolePage, route, selectedUser]);

  const notify = (s: string) => {
    toast.add({ title: s, type: "success" });
  };

  async function refresh() {
    const current: User = await api("/api/me");
    setUser(current);
    const tasks = [
      api("/api/sessions").then(setSessions),
      api("/api/audit").then(setAudits),
    ];
    if (current.role !== "user")
      tasks.push(
        api("/api/applications").then(setApps),
        api("/api/keys").then(setKeys),
      );
    else {
      setApps([]);
      setKeys([]);
    }
    if (current.role === "admin")
      tasks.push(
        api("/api/admin/appeals").then(setAppeals),
        api("/api/admin/mail").then(setMail),
      );
    await Promise.all(tasks);
    setInsightsVersion((value) => value + 1);
  }

  useEffect(() => {
    (async () => {
      const query = new URLSearchParams(location.search);
      const oauthError = query.get("oauth_error");
      if (resetToken.current) navigate("reset", true);
      else if (query.get("oauth") === "complete") navigate("completion", true);
      else if (oauthError || location.pathname === "/index.html")
        navigate("login", true);
      if (oauthError) setError(oauthReturnError(oauthError));
      try {
        setStatus(await api("/api/status"));
        try {
          await refresh();
        } catch (e) {
          if ((e as any).status !== 401) throw e;
        }
      } catch (e) {
        setError((e as Error).message);
      } finally {
        setLoading(false);
      }
    })();
  }, []);

  useEffect(() => {
    if (!user) return;
    let cancelled = false;
    const beat = async () => {
      try {
        await api("/api/heartbeat", "POST");
        const rows = await api("/api/sessions");
        if (!cancelled) setSessions(rows);
      } catch (e) {
        if (!cancelled && (e as any).status === 401) {
          setUser(null);
          setError("登录已失效，请重新登录");
        }
      }
    };
    void beat();
    const t = setInterval(beat, 30000);
    return () => {
      cancelled = true;
      clearInterval(t);
    };
  }, [user?.id]);

  useEffect(() => {
    setSearch("");
    window.scrollTo(0, 0);
  }, [path]);

  useEffect(() => {
    const dismiss = (event: Event) => {
      setModal(null);
      if (!(event instanceof CustomEvent && event.detail.replace)) setError("");
      if (location.pathname !== "/reset-password") resetToken.current = "";
    };
    window.addEventListener("popstate", dismiss);
    window.addEventListener("routechange", dismiss);
    return () => {
      window.removeEventListener("popstate", dismiss);
      window.removeEventListener("routechange", dismiss);
    };
  }, []);

  async function run(task: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      await task();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  }

  const open = (type: string, data?: any) => {
    setError("");
    setModal({ type, data });
  };

  const close = () => {
    if (!busy) {
      setModal(null);
      setError("");
    }
  };

  const copy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      notify("已复制到剪贴板");
    } catch {
      setError("复制失败，请手动选择并复制");
    }
  };

  if (loading || redirect)
    return (
      <div className="auth-ambient-bg flex min-h-screen flex-col items-center justify-center gap-3 text-sm text-muted-foreground">
        <div className="flex size-12 items-center justify-center rounded-2xl bg-primary/10 text-primary">
          <Shield className="size-6" />
        </div>
        <div className="flex items-center gap-2">
          <Spinner className="size-4" />
          正在连接身份服务…
        </div>
      </div>
    );

  if (!route)
    return (
      <main className="auth-ambient-bg flex min-h-screen items-center justify-center p-6">
        <Card glass="thick" className="w-full max-w-sm text-center">
          <CardHeader>
            <CardTitle>页面不存在</CardTitle>
            <CardDescription>你访问的页面地址无效或已移动。</CardDescription>
          </CardHeader>
          <CardFooter className="justify-center">
            <RouteLink
              to={user ? "overview" : "login"}
              className={buttonVariants({ variant: "default" })}
            >
              返回首页
            </RouteLink>
          </CardFooter>
        </Card>
      </main>
    );

  if (route === "completion")
    return (
      <OAuthCompletion
        api={api}
        onDone={async (bound) => {
          await refresh();
          navigate(bound ? "security" : "overview", true);
          if (bound) notify("第三方身份已绑定。");
        }}
        onCancel={() => navigate(user ? "security" : "login", true)}
      />
    );

  if (!user || route === "reset") {
    return (
      <div className="auth-ambient-bg grid min-h-screen lg:grid-cols-2">
        <aside className="relative hidden flex-col justify-between overflow-hidden border-r border-border/60 p-10 lg:flex xl:p-14">
          <a href="/" className="flex items-center gap-3">
            <img
              src="/brand-mark.svg"
              width="38"
              height="38"
              alt=""
              className="rounded-xl"
            />
            <div className="leading-tight">
              <div className="text-base font-semibold tracking-tight">
                Auth Center
              </div>
              <div className="text-xs text-muted-foreground">
                身份与访问管理
              </div>
            </div>
          </a>

          <div className="my-auto space-y-8 py-10">
            <div className="space-y-4">
              <Badge variant="secondary" glass className="gap-1.5 px-3 py-1">
                <Sparkles className="size-3.5 text-primary" />
                一个身份，无限连接
              </Badge>
              <h1 className="text-4xl font-semibold tracking-tight xl:text-5xl">
                安全，
                <br />
                从身份开始。
              </h1>
              <p className="max-w-md text-base leading-relaxed text-muted-foreground">
                将每一次登录，变成安心的连接。
                <br />
                你的账户、应用与访问权限，在这里井然有序。
              </p>
            </div>
            <IdentityVisual />
          </div>

          <div className="flex flex-wrap items-center gap-6 text-xs text-muted-foreground">
            <span className="flex items-center gap-1.5">
              <ShieldCheck className="size-4 text-primary" />
              统一身份认证
            </span>
            <span className="flex items-center gap-1.5">
              <Fingerprint className="size-4 text-primary" />
              多重安全保护
            </span>
            <span className="flex items-center gap-1.5">
              <AppWindow className="size-4 text-primary" />
              应用轻松接入
            </span>
          </div>
        </aside>

        <main className="relative flex flex-col items-center justify-between p-6 sm:p-10">
          <div className="flex w-full items-center justify-between">
            <a href="/" className="flex items-center gap-2.5 lg:invisible">
              <img
                src="/brand-mark.svg"
                width="32"
                height="32"
                alt=""
                className="rounded-lg"
              />
              <span className="text-sm font-semibold">Auth Center</span>
            </a>
            <ThemeToggle mode={theme.mode} onCycle={theme.cycle} />
          </div>

          <div className="my-8 w-full max-w-md">
            <Card glass="thick">
              <CardHeader className="space-y-2">
                <div className="flex size-11 items-center justify-center rounded-2xl bg-primary/10 text-primary">
                  <Shield className="size-5" strokeWidth={1.7} />
                </div>
                <div className="text-[11px] font-semibold tracking-wider text-primary uppercase">
                  AUTH CENTER / 你的身份工作空间
                </div>
                <CardTitle className="text-2xl font-semibold tracking-tight">
                  {authMode === "login"
                    ? "欢迎回来"
                    : authMode === "forgot"
                      ? "找回账户密码"
                      : authMode === "appeal"
                        ? "向管理员申诉"
                        : "设置新密码"}
                </CardTitle>
                <CardDescription>
                  {authMode === "login"
                    ? "登录以管理你的账户、应用与访问权限。"
                    : authMode === "forgot"
                      ? "通过绑定邮箱接收安全的密码重置链接。"
                      : authMode === "appeal"
                        ? "请提供可核实的信息，管理员将与你联系。"
                        : "链接有效期为 30 分钟，且只能使用一次。"}
                </CardDescription>
              </CardHeader>

              <CardContent>
                {error && (
                  <Alert variant="destructive" role="alert" className="mb-4">
                    <AlertCircle className="size-4" />
                    <AlertDescription>{error}</AlertDescription>
                  </Alert>
                )}

                <form
                  className="space-y-4"
                  onSubmit={(e) => {
                    e.preventDefault();
                    const f = fields(e);
                    void run(async () => {
                      if (authMode === "login") {
                        await api("/api/auth/login", "POST", f);
                        await refresh();
                      } else if (authMode === "forgot") {
                        const b = await api("/api/auth/forgot", "POST", f);
                        notify(b.message);
                      } else if (authMode === "appeal") {
                        const b = await api("/api/auth/appeal", "POST", f);
                        notify(b.message);
                        navigate("login", true);
                      } else {
                        const b = await api("/api/auth/reset", "POST", {
                          ...f,
                          token: resetToken.current,
                        });
                        notify(b.message);
                        resetToken.current = "";
                        setUser(null);
                        navigate("login", true);
                      }
                    });
                  }}
                  key={authMode}
                >
                  {authMode !== "reset" && (
                    <FormField id="auth-email" label="账户邮箱">
                      <Input
                        id="auth-email"
                        name="email"
                        type="email"
                        placeholder="name@company.com"
                        required
                        autoComplete="username"
                      />
                    </FormField>
                  )}
                  {(authMode === "login" || authMode === "reset") && (
                    <FormField
                      id="auth-password"
                      label={authMode === "reset" ? "新密码" : "密码"}
                      hint={
                        authMode === "reset"
                          ? "密码需要 10–72 个字节"
                          : undefined
                      }
                    >
                      <Input
                        id="auth-password"
                        type="password"
                        name="password"
                        minLength={authMode === "reset" ? 10 : undefined}
                        maxLength={72}
                        placeholder="输入密码"
                        autoComplete={
                          authMode === "reset"
                            ? "new-password"
                            : "current-password"
                        }
                        required
                      />
                    </FormField>
                  )}
                  {authMode === "login" && (
                    <FormField
                      id="auth-code"
                      label="两步验证码（已启用时填写）"
                    >
                      <Input
                        id="auth-code"
                        name="code"
                        placeholder="6 位验证码或备用恢复码"
                        autoComplete="one-time-code"
                        maxLength={20}
                      />
                    </FormField>
                  )}
                  {authMode === "appeal" && (
                    <>
                      <FormField id="appeal-contact" label="可联系的方式">
                        <Input
                          id="appeal-contact"
                          name="contact"
                          placeholder="备用邮箱 / 电话 / 其他联系方式"
                          required
                          maxLength={300}
                        />
                      </FormField>
                      <FormField id="appeal-reason" label="申诉说明">
                        <Textarea
                          id="appeal-reason"
                          name="reason"
                          placeholder="说明账户使用情况及需要找回的原因"
                          required
                          maxLength={2000}
                          rows={4}
                        />
                      </FormField>
                    </>
                  )}
                  {authMode === "reset" && !resetToken.current && (
                    <Alert variant="destructive">
                      <AlertCircle className="size-4" />
                      <AlertDescription>
                        请重新打开邮件或管理员提供的完整重置链接。
                      </AlertDescription>
                    </Alert>
                  )}
                  <Button
                    type="submit"
                    className="w-full"
                    disabled={
                      busy || (authMode === "reset" && !resetToken.current)
                    }
                  >
                    {busy && <Spinner className="size-4" />}
                    {authMode === "login"
                      ? "登录控制台"
                      : authMode === "forgot"
                        ? "发送找回邮件"
                        : authMode === "appeal"
                          ? "提交申诉"
                          : "重置密码"}
                    <ArrowUpRight className="size-4" />
                  </Button>
                </form>

                {authMode === "login" && <OAuthLogin api={api} />}

                <div className="mt-5 flex flex-wrap items-center justify-between gap-2 text-xs">
                  {authMode === "login" ? (
                    <RouteLink
                      to={status?.mail_enabled ? "forgot" : "appeal"}
                      className="text-muted-foreground transition-colors hover:text-foreground"
                    >
                      忘记密码？{!status?.mail_enabled ? "联系管理员找回" : ""}
                    </RouteLink>
                  ) : (
                    <RouteLink
                      to="login"
                      className="text-muted-foreground transition-colors hover:text-foreground"
                    >
                      返回登录
                    </RouteLink>
                  )}
                  {authMode === "forgot" && (
                    <RouteLink
                      to="appeal"
                      className="text-muted-foreground transition-colors hover:text-foreground"
                    >
                      无法收取邮件？提交申诉
                    </RouteLink>
                  )}
                </div>
              </CardContent>

              <CardFooter className="justify-center border-t border-border/60 py-3 text-xs text-muted-foreground">
                <span className="flex items-center gap-1.5">
                  <LockKeyhole className="size-3.5" />
                  安全访问，安心连接
                </span>
              </CardFooter>
            </Card>
          </div>

          <footer className="text-xs text-muted-foreground">
            AUTH CENTER · 统一身份与访问管理
          </footer>
        </main>
      </div>
    );
  }

  const filtered = <T,>(items: T[], pick: (item: T) => string) =>
    items.filter((item) =>
      pick(item).toLowerCase().includes(search.toLowerCase()),
    );
  const online = sessions.filter((s) => s.online).length;
  const pending = appeals.filter((a) => a.status === "pending").length;

  const submit =
    (task: (f: Record<string, FormDataEntryValue>) => Promise<void>) =>
    (e: React.FormEvent<HTMLFormElement>) => {
      e.preventDefault();
      const f = fields(e);
      void run(() => task(f));
    };

  const modalTitle =
    ({
      application: "创建应用",
      key: "创建 API 密钥",
      secret: "请保存你的密钥",
      password: "修改账户密码",
      setup2fa: "配置两步验证",
      verify2fa: "绑定身份验证器",
      backup: "保存备用恢复码",
      disable2fa: "关闭两步验证",
      revokeSession: "结束登录会话",
      revokeKey: "撤销 API 密钥",
      user: "管理用户权限",
      appeal: "处理账户申诉",
      recovery: "账户找回链接",
    } as Record<string, string>)[modal?.type || ""] || "";

  return (
    <div className="auth-ambient-bg min-h-screen">
      <a
        href="#main-content"
        className="sr-only focus:not-sr-only focus:fixed focus:top-3 focus:left-3 focus:z-50 focus:rounded-lg focus:bg-primary focus:px-3 focus:py-2 focus:text-xs focus:text-primary-foreground"
      >
        跳转到主要内容
      </a>
      <SidebarProvider>
        <AppSidebar
          user={user}
          page={page}
          visibleNav={visibleNav}
          pending={pending}
          version={status?.version || "dev"}
          onLogout={() =>
            void run(async () => {
              await api("/api/auth/logout", "POST");
              setUser(null);
              navigate("login", true);
            })
          }
        />

        <SidebarInset className="bg-transparent">
          <header className="auth-glass-bar sticky top-0 z-20 flex h-14 shrink-0 items-center justify-between gap-2 px-4 sm:px-6">
            <div className="flex min-w-0 items-center gap-2">
              <SidebarTrigger className="-ml-1" />
              <Separator orientation="vertical" className="mr-1 h-4" />
              <Breadcrumb>
                <BreadcrumbList>
                  <BreadcrumbItem className="hidden sm:inline-flex">
                    <BreadcrumbLink render={<RouteLink to="overview" />}>
                      工作空间
                    </BreadcrumbLink>
                  </BreadcrumbItem>
                  <BreadcrumbSeparator className="hidden sm:inline-flex" />
                  <BreadcrumbItem>
                    <BreadcrumbPage>
                      {selectedUser ? "用户详情" : labels[page]}
                    </BreadcrumbPage>
                  </BreadcrumbItem>
                </BreadcrumbList>
              </Breadcrumb>
            </div>

            <div className="flex items-center gap-1.5 sm:gap-2">
              <Button
                type="button"
                variant="ghost"
                size="sm"
                className="hidden sm:inline-flex"
                onClick={() => navigate("docs")}
              >
                <BookOpen className="size-4" />
                接入指南
              </Button>
              <Badge
                variant="outline"
                glass
                className="hidden gap-1.5 font-normal md:inline-flex"
              >
                <span className="size-1.5 rounded-full bg-primary" />
                身份服务已连接
              </Badge>
              <ThemeToggle mode={theme.mode} onCycle={theme.cycle} />
              <Tooltip>
                <TooltipTrigger
                  render={
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      aria-label="查看个人资料"
                      onClick={() => navigate("profile")}
                      className="rounded-full p-0"
                    />
                  }
                >
                  <Avatar size="sm">
                    <AvatarFallback>
                      {user.name.slice(0, 1).toUpperCase()}
                    </AvatarFallback>
                  </Avatar>
                </TooltipTrigger>
                <TooltipContent>个人资料</TooltipContent>
              </Tooltip>
            </div>
          </header>

          <main
            id="main-content"
            tabIndex={-1}
            className="mx-auto flex w-full max-w-6xl flex-1 flex-col gap-6 p-4 outline-none sm:p-6 lg:p-8"
          >
            <div className="flex flex-wrap items-end justify-between gap-4">
              <div className="space-y-1">
                <div className="text-[11px] font-semibold tracking-wider text-primary uppercase">
                  {page === "overview"
                    ? "WORKSPACE OVERVIEW"
                    : `WORKSPACE / ${page.toUpperCase()}`}
                </div>
                <h1 className="text-2xl font-semibold tracking-tight sm:text-3xl">
                  {selectedUser
                    ? "用户详情"
                    : page === "overview"
                      ? `欢迎回来，${user.name}`
                      : labels[page]}
                </h1>
                <p className="text-sm text-muted-foreground">
                  {
                    {
                      overview: "每一次连接，都在你的掌握之中。",
                      sessions:
                        "查看账户登录的应用与设备，随时结束不再需要的会话。",
                      security:
                        "管理密码和两步验证，为你的账户增加一道保护。",
                      profile: "完善个人信息，让每一次连接更有温度。",
                      analytics:
                        "了解用户活跃、应用使用与每一位用户的身份画像。",
                      deployment: "管理正式版本更新、服务健康与兼容回退。",
                      oauth:
                        "配置 Google 与 GitHub，让用户安全地登录与绑定账户。",
                      applications: "连接你的业务应用，统一管理注册与登录。",
                      keys: "为应用分配最小必要的 API 权限，安全调用身份服务。",
                      users: "管理账户状态与角色，明确每个人的访问边界。",
                      mail: "连接第三方 SMTP 服务，为用户提供邮件密码找回。",
                      appeals: "核实账户归属后，协助用户安全地找回账户。",
                      audit: "追踪身份、权限和配置变更，保留关键操作记录。",
                      docs: "从创建应用到完成登录，快速接入 Auth API。",
                    }[page]
                  }
                </p>
              </div>

              <div className="flex items-center gap-2">
                {page === "applications" && user.role === "admin" ? (
                  <Button onClick={() => open("application")}>
                    <Plus className="size-4" />
                    创建应用
                  </Button>
                ) : page === "keys" ? (
                  <Button onClick={() => open("key")} disabled={!apps.length}>
                    <Plus className="size-4" />
                    创建 API 密钥
                  </Button>
                ) : page === "overview" ? (
                  <Button
                    variant="outline"
                    disabled={refreshing}
                    onClick={async () => {
                      setRefreshing(true);
                      try {
                        await refresh();
                        notify("已更新");
                      } catch (e) {
                        setError((e as Error).message);
                      } finally {
                        setRefreshing(false);
                      }
                    }}
                  >
                    <RefreshCw
                      className={cn("size-4", refreshing && "animate-spin")}
                    />
                    刷新状态
                  </Button>
                ) : null}
              </div>
            </div>

            {error && !modal && (
              <Alert variant="destructive" role="alert">
                <AlertCircle className="size-4" />
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            )}

            {page === "overview" && (
              <>
                <Card
                  glass="regular"
                  className="auth-hero-surface overflow-hidden"
                  aria-label="身份工作空间"
                >
                  <CardContent className="grid items-center gap-6 py-7 md:grid-cols-[minmax(0,1fr)_auto]">
                    <div className="space-y-4">
                      <Badge variant="secondary" glass className="gap-1.5">
                        <span className="size-1.5 rounded-full bg-primary" />
                        AUTH CENTER · 你的身份工作空间
                      </Badge>
                      <h2 className="text-2xl font-semibold tracking-tight sm:text-3xl">
                        所有连接，
                        <span className="text-primary">尽在掌握。</span>
                      </h2>
                      <p className="max-w-lg text-sm leading-relaxed text-muted-foreground">
                        一个身份，连接你的每一个应用。从登录到访问，让安全变得简单。
                      </p>
                      <div className="flex flex-wrap items-center gap-3 pt-1">
                        <Button onClick={() => navigate("security")}>
                          <ShieldCheck className="size-4" />
                          管理账户安全
                          <ArrowRight className="size-4" />
                        </Button>
                        <Button
                          variant="outline"
                          onClick={() => navigate("docs")}
                        >
                          探索接入指南
                          <ArrowUpRight className="size-4" />
                        </Button>
                      </div>
                    </div>
                    <IdentityVisual compact />
                  </CardContent>
                </Card>

                <div
                  className="grid gap-3 md:grid-cols-3"
                  aria-label="快捷操作"
                >
                  {[
                    {
                      icon: ShieldCheck,
                      title: "安全中心",
                      desc: user.tfa ? "两步验证已开启" : "为账户再加一道保护",
                      to: "security" as Page,
                    },
                    {
                      icon: Monitor,
                      title: "我的设备",
                      desc: `${sessions.length} 个有效登录会话`,
                      to: "sessions" as Page,
                    },
                    {
                      icon: Settings2,
                      title: privileged ? "应用工作台" : "个人资料",
                      desc: privileged
                        ? "管理应用与身份接入"
                        : "管理你的身份信息",
                      to: (privileged ? "applications" : "profile") as Page,
                    },
                  ].map((item) => {
                    const Icon = item.icon;
                    return (
                      <Card
                        key={item.title}
                        glass="clear"
                        size="sm"
                        className="cursor-pointer transition-colors hover:bg-accent/50"
                        onClick={() => navigate(item.to)}
                      >
                        <CardContent className="flex items-center gap-3 py-1">
                          <div className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary">
                            <Icon className="size-5" />
                          </div>
                          <div className="min-w-0 flex-1">
                            <div className="text-sm font-medium">
                              {item.title}
                            </div>
                            <div className="truncate text-xs text-muted-foreground">
                              {item.desc}
                            </div>
                          </div>
                          <ChevronRight className="size-4 shrink-0 text-muted-foreground" />
                        </CardContent>
                      </Card>
                    );
                  })}
                </div>

                <div className="space-y-3">
                  <div className="flex items-baseline justify-between">
                    <h2 className="text-base font-semibold">工作空间概况</h2>
                    <span className="text-xs text-muted-foreground">
                      账户与连接的实时动态
                    </span>
                  </div>
                  <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    <Stat
                      label="当前登录应用"
                      value={new Set(sessions.map((s) => s.app_id)).size}
                      icon={AppWindow}
                      note="包含 Auth 管理控制台"
                    />
                    <Stat
                      label="在线会话"
                      value={online}
                      icon={Monitor}
                      note="最近 2 分钟内有心跳"
                      active
                    />
                    <Stat
                      label={privileged ? "有效 API 密钥" : "活跃登录会话"}
                      value={
                        privileged
                          ? keys.filter((k) => !k.revoked).length
                          : sessions.length
                      }
                      icon={KeyRound}
                      note={
                        privileged
                          ? "按应用和权限授权"
                          : "可随时撤销设备访问"
                      }
                    />
                    <Stat
                      label="两步验证"
                      value={user.tfa ? "已启用" : "待配置"}
                      icon={Fingerprint}
                      note={
                        user.tfa
                          ? "验证器正在保护你的账户"
                          : "建议开启额外身份保护"
                      }
                      active={user.tfa}
                    />
                  </div>
                </div>

                <div className="grid gap-5 lg:grid-cols-2">
                  <Card>
                    <CardHeader>
                      <CardTitle>登录中的应用</CardTitle>
                      <CardDescription>账户当前的应用访问情况</CardDescription>
                      <CardAction>
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={() => navigate("sessions")}
                        >
                          全部会话
                          <ChevronRight className="size-4" />
                        </Button>
                      </CardAction>
                    </CardHeader>
                    <CardContent className="space-y-2">
                      {sessions.slice(0, 4).map((s) => (
                        <div
                          key={s.id}
                          className="flex items-center gap-3 rounded-xl border border-border/70 p-3"
                        >
                          <div className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary">
                            {s.app_id === "console" ? (
                              <Shield className="size-4" />
                            ) : (
                              <AppWindow className="size-4" />
                            )}
                          </div>
                          <div className="min-w-0 flex-1">
                            <div className="truncate text-sm font-medium">
                              {s.app_name}
                            </div>
                            <div className="truncate text-xs text-muted-foreground">
                              {s.current ? "当前设备" : s.ip} ·{" "}
                              {ago(s.last_seen)}
                            </div>
                          </div>
                          <Badge variant={s.online ? "default" : "secondary"}>
                            {s.online ? "在线" : "离线"}
                          </Badge>
                        </div>
                      ))}
                    </CardContent>
                    <CardFooter className="gap-1.5 text-xs text-muted-foreground">
                      <LockKeyhole className="size-3.5" />
                      发现陌生设备？前往登录会话撤销访问。
                    </CardFooter>
                  </Card>

                  <Card>
                    <CardHeader>
                      <CardTitle>安全检查</CardTitle>
                      <CardDescription>让账户保持良好的安全状态</CardDescription>
                      <CardAction>
                        <ShieldCheck className="size-5 text-muted-foreground" />
                      </CardAction>
                    </CardHeader>
                    <CardContent className="divide-y divide-border">
                      <SecurityRow
                        done
                        title="账户密码"
                        detail="使用密码保护账户访问"
                        action="修改"
                        onClick={() => open("password")}
                      />
                      <SecurityRow
                        done={user.tfa}
                        title="两步验证"
                        detail={
                          user.tfa
                            ? "已绑定身份验证器"
                            : "增加验证码，进一步保护账户"
                        }
                        action={user.tfa ? "管理" : "去开启"}
                        onClick={() => navigate("security")}
                      />
                      <SecurityRow
                        done={status?.mail_enabled || false}
                        title="账户找回"
                        detail={
                          status?.mail_enabled
                            ? "可通过邮箱重置账户密码"
                            : "通过管理员申诉找回账户"
                        }
                        action={user.role === "admin" ? "配置" : "查看"}
                        onClick={() =>
                          navigate(
                            user.role === "admin" ? "mail" : "security",
                          )
                        }
                      />
                    </CardContent>
                  </Card>
                </div>

                <Card>
                  <CardHeader>
                    <CardTitle>最近活动</CardTitle>
                    <CardDescription>身份与访问的重要动态</CardDescription>
                    <CardAction>
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => navigate("audit")}
                      >
                        查看日志
                        <ChevronRight className="size-4" />
                      </Button>
                    </CardAction>
                  </CardHeader>
                  <CardContent>
                    <AuditTable audits={audits.slice(0, 5)} />
                  </CardContent>
                </Card>

                <div className="flex items-center justify-between px-1 text-xs text-muted-foreground">
                  <span className="flex items-center gap-1.5">
                    <Shield className="size-3.5" />
                    Auth Center
                  </span>
                  <span>安全连接，从身份开始。</span>
                </div>
              </>
            )}

            {page === "sessions" && (
              <Card>
                <CardHeader>
                  <CardTitle className="flex items-center gap-2">
                    全部会话
                    <Badge variant="secondary">{sessions.length}</Badge>
                  </CardTitle>
                  <CardAction>
                    <Badge>{online} 个在线</Badge>
                  </CardAction>
                </CardHeader>
                <CardContent>
                  <Table>
                    <TableHeader>
                      <TableRow>
                        <TableHead>应用 / 设备</TableHead>
                        <TableHead>IP 地址</TableHead>
                        <TableHead>最后活跃</TableHead>
                        <TableHead>状态</TableHead>
                        <TableHead className="text-right">操作</TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {sessions.map((s) => (
                        <TableRow key={s.id}>
                          <TableCell>
                            <div className="flex items-center gap-3">
                              <div className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary">
                                <Monitor className="size-4" />
                              </div>
                              <div className="min-w-0">
                                <div className="flex items-center gap-1.5 font-medium">
                                  <span>{s.app_name}</span>
                                  {s.current && (
                                    <Badge variant="secondary">当前</Badge>
                                  )}
                                </div>
                                <div
                                  className="max-w-xs truncate text-xs text-muted-foreground"
                                  title={s.agent}
                                >
                                  {s.agent || "未知客户端"}
                                </div>
                              </div>
                            </div>
                          </TableCell>
                          <TableCell>
                            <code className="rounded bg-muted px-1.5 py-0.5 text-xs">
                              {s.ip}
                            </code>
                          </TableCell>
                          <TableCell className="text-muted-foreground">
                            {ago(s.last_seen)}
                          </TableCell>
                          <TableCell>
                            <Badge variant={s.online ? "default" : "secondary"}>
                              {s.online ? "在线" : "离线"}
                            </Badge>
                          </TableCell>
                          <TableCell className="text-right">
                            <Button
                              variant="ghost"
                              size="sm"
                              className="text-destructive hover:text-destructive"
                              onClick={() => open("revokeSession", s)}
                            >
                              结束会话
                            </Button>
                          </TableCell>
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </CardContent>
                <CardFooter className="gap-1.5 text-xs text-muted-foreground">
                  <Clock3 className="size-3.5" />
                  在线状态依据心跳更新。第三方应用需每 30 秒调用一次心跳接口。
                </CardFooter>
              </Card>
            )}

            {page === "security" && (
              <div className="grid gap-5 md:grid-cols-2">
                <Card className="flex flex-col">
                  <CardHeader>
                    <div className="mb-2 flex size-11 items-center justify-center rounded-2xl bg-primary/10 text-primary">
                      <LockKeyhole className="size-5" />
                    </div>
                    <CardTitle>账户密码</CardTitle>
                    <CardDescription>
                      建议使用独立、足够长的密码。修改后，其他设备上的会话会自动退出。
                    </CardDescription>
                  </CardHeader>
                  <CardContent className="flex-1">
                    <div className="flex items-center justify-between rounded-xl border border-border bg-muted/30 px-3.5 py-2.5 text-sm">
                      <span className="text-muted-foreground">登录邮箱</span>
                      <span className="font-medium">{user.email}</span>
                    </div>
                  </CardContent>
                  <CardFooter>
                    <Button
                      variant="outline"
                      onClick={() => open("password")}
                    >
                      修改密码
                    </Button>
                  </CardFooter>
                </Card>

                <Card className="flex flex-col">
                  <CardHeader>
                    <div className="mb-2 flex size-11 items-center justify-center rounded-2xl bg-primary/10 text-primary">
                      <Fingerprint className="size-5" />
                    </div>
                    <CardTitle>两步验证（2FA）</CardTitle>
                    <CardAction>
                      <Badge variant={user.tfa ? "default" : "secondary"}>
                        {user.tfa ? "已启用" : "未启用"}
                      </Badge>
                    </CardAction>
                    <CardDescription>
                      支持 Google Authenticator、Microsoft Authenticator 等 TOTP
                      验证器，并提供一次性备用恢复码。
                    </CardDescription>
                  </CardHeader>
                  <CardContent className="flex-1">
                    <div className="flex items-center gap-2 rounded-xl border border-border bg-muted/30 px-3.5 py-2.5 text-sm text-muted-foreground">
                      <ShieldCheck className="size-4 text-primary" />
                      <span>登录时额外验证你的身份</span>
                    </div>
                  </CardContent>
                  <CardFooter>
                    <Button
                      variant={user.tfa ? "outline" : "default"}
                      onClick={() =>
                        open(user.tfa ? "disable2fa" : "setup2fa")
                      }
                    >
                      {user.tfa ? "关闭两步验证" : "配置身份验证器"}
                      <ArrowUpRight className="size-4" />
                    </Button>
                  </CardFooter>
                </Card>

                <Card glass="regular" className="md:col-span-2">
                  <CardContent className="flex items-start gap-3.5 pt-6">
                    <div className="flex size-10 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary">
                      <LifeBuoy className="size-5" />
                    </div>
                    <div className="space-y-1">
                      <h3 className="text-sm font-semibold">账户找回方式</h3>
                      <p className="text-sm leading-relaxed text-muted-foreground">
                        {status?.mail_enabled
                          ? "邮件服务已启用，你可以在登录页面申请密码重置邮件。"
                          : "当前未配置邮件服务。忘记密码时，请在登录页面向管理员提交申诉。"}{" "}
                        验证器丢失时，可使用备用恢复码，或由管理员核实后处理。
                      </p>
                    </div>
                  </CardContent>
                </Card>

                <OAuthBindings api={api} tfa={user.tfa} onChanged={refresh} />
              </div>
            )}

            {page === "applications" &&
              (apps.length ? (
                <div className="grid gap-5 md:grid-cols-2 lg:grid-cols-3">
                  {apps.map((a) => (
                    <Card key={a.id} className="flex flex-col">
                      <CardHeader>
                        <div className="flex items-center justify-between gap-2">
                          <div className="flex size-10 items-center justify-center rounded-xl bg-primary/10 text-primary">
                            <AppWindow className="size-5" />
                          </div>
                          <Badge variant="secondary">已创建</Badge>
                        </div>
                        <CardTitle className="pt-2">{a.name}</CardTitle>
                        <CardDescription>
                          {a.description || "尚未填写应用描述"}
                        </CardDescription>
                      </CardHeader>
                      <CardContent className="flex-1 space-y-4">
                        <div className="flex items-center justify-between gap-2 rounded-xl border border-border bg-muted/40 px-3 py-2 text-xs">
                          <span className="shrink-0 font-medium text-muted-foreground">
                            APP ID
                          </span>
                          <code className="truncate text-foreground">
                            {a.id}
                          </code>
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon-xs"
                            aria-label="复制应用 ID"
                            onClick={() => copy(a.id)}
                          >
                            <Copy className="size-3.5" />
                          </Button>
                        </div>

                        <div className="flex items-center justify-between text-xs text-muted-foreground">
                          <span className="flex items-center gap-1.5">
                            <KeyRound className="size-3.5" />
                            {a.key_count} 个有效密钥
                          </span>
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => {
                              navigate("keys");
                              open("key", a);
                            }}
                          >
                            创建密钥
                            <ArrowUpRight className="size-3.5" />
                          </Button>
                        </div>

                        <ApplicationOAuthSettings api={api} appID={a.id} />
                        {user.role === "admin" && <ApplicationPermissions api={api} appID={a.id} />}
                      </CardContent>
                    </Card>
                  ))}
                </div>
              ) : (
                <Card>
                  <CardContent>
                    <EmptyState
                      title="连接你的第一个应用"
                      description="管理员创建应用后，可为业务服务签发 API Key。"
                      action={
                        user.role === "admin" && <Button onClick={() => open("application")}>
                          <Plus className="size-4" />
                          创建应用
                        </Button>
                      }
                    />
                  </CardContent>
                </Card>
              ))}

            {page === "keys" && (
              <>
                <Alert>
                  <KeyRound className="size-4" />
                  <AlertDescription className="flex flex-wrap items-center justify-between gap-2">
                    <span>
                      密钥仅在创建时完整显示。请将其保存在应用服务端，并按需授予权限。
                    </span>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => navigate("docs")}
                    >
                      接入文档
                      <ArrowUpRight className="size-3.5" />
                    </Button>
                  </AlertDescription>
                </Alert>

                <Card>
                  <TableToolbar
                    title="API 密钥"
                    count={keys.length}
                    search={search}
                    setSearch={setSearch}
                  />
                  <CardContent>
                    {keys.length ? (
                      <>
                        <Table>
                          <TableHeader>
                            <TableRow>
                              <TableHead>密钥名称 / 应用</TableHead>
                              <TableHead>密钥前缀</TableHead>
                              <TableHead>权限范围</TableHead>
                              <TableHead>最近调用</TableHead>
                              <TableHead>状态</TableHead>
                              <TableHead className="text-right" />
                            </TableRow>
                          </TableHeader>
                          <TableBody>
                            {filtered(keys, (k) => k.name + k.app_name).map(
                              (k) => (
                                <TableRow key={k.id}>
                                  <TableCell>
                                    <div className="font-medium">{k.name}</div>
                                    <div className="text-xs text-muted-foreground">
                                      {k.app_name}
                                    </div>
                                  </TableCell>
                                  <TableCell>
                                    <code className="rounded bg-muted px-1.5 py-0.5 text-xs">
                                      {k.prefix}••••••
                                    </code>
                                  </TableCell>
                                  <TableCell>
                                    <div className="flex flex-wrap gap-1">
                                      {k.scopes.map((v) => (
                                        <Badge variant="outline" key={v}>
                                          {v}
                                        </Badge>
                                      ))}
                                    </div>
                                  </TableCell>
                                  <TableCell className="text-muted-foreground">
                                    {time(k.last_used)}
                                  </TableCell>
                                  <TableCell>
                                    <Badge
                                      variant={
                                        k.revoked ? "secondary" : "default"
                                      }
                                    >
                                      {k.revoked ? "已撤销" : "有效"}
                                    </Badge>
                                  </TableCell>
                                  <TableCell className="text-right">
                                    {!k.revoked && (
                                      <Button
                                        variant="ghost"
                                        size="sm"
                                        className="text-destructive hover:text-destructive"
                                        onClick={() => open("revokeKey", k)}
                                      >
                                        撤销
                                      </Button>
                                    )}
                                  </TableCell>
                                </TableRow>
                              ),
                            )}
                          </TableBody>
                        </Table>
                        {!filtered(keys, (k) => k.name + k.app_name).length && (
                          <p className="py-8 text-center text-sm text-muted-foreground">
                            没有匹配的密钥
                          </p>
                        )}
                      </>
                    ) : (
                      <EmptyState
                        icon={KeyRound}
                        title="还没有 API 密钥"
                        description={
                          apps.length
                            ? "为应用创建一个带权限的密钥，开始调用身份服务。"
                            : "先创建一个应用，再为它分配 API 密钥。"
                        }
                        action={
                          <Button
                            onClick={() =>
                              apps.length
                                ? open("key")
                                : navigate("applications")
                            }
                          >
                            {apps.length ? "创建密钥" : "前往应用管理"}
                            <ArrowUpRight className="size-4" />
                          </Button>
                        }
                      />
                    )}
                  </CardContent>
                </Card>
              </>
            )}

            {page === "users" && user.role === "admin" && (
              <AdminInsights
                api={api}
                directoryOnly
                selected={selectedUser}
                version={insightsVersion}
                manage={(account) => open("user", account)}
              />
            )}

            {page === "profile" && (
              <ProfileEditor api={api} onSaved={refresh} />
            )}

            {page === "deployment" && user.role === "admin" && (
              <Deployment api={api} tfa={user.tfa} />
            )}

            {page === "oauth" && user.role === "admin" && (
              <OAuthAdmin api={api} tfa={user.tfa} />
            )}

            {page === "analytics" && user.role === "admin" && (
              <AdminInsights
                api={api}
                version={insightsVersion}
                manage={(account) => open("user", account)}
              />
            )}

            {page === "mail" && mail && (
              <div className="grid gap-5 lg:grid-cols-[minmax(0,1fr)_20rem] lg:items-start">
                <Card>
                  <CardHeader>
                    <CardTitle>SMTP 邮件配置</CardTitle>
                    <CardDescription>
                      支持企业邮箱、QQ 邮箱、Gmail 等第三方邮件服务
                    </CardDescription>
                    <CardAction>
                      <Badge variant={mail.enabled ? "default" : "secondary"}>
                        {mail.enabled ? "已启用" : "未启用"}
                      </Badge>
                    </CardAction>
                  </CardHeader>
                  <CardContent>
                    <MailSettingsForm
                      mail={mail}
                      userEmail={user.email}
                      busy={busy}
                      onSave={async (payload) => {
                        await run(async () => {
                          await api("/api/admin/mail", "PUT", payload);
                          await refresh();
                          setStatus(await api("/api/status"));
                          notify("邮件配置已保存");
                        });
                      }}
                      onTest={async () => {
                        await run(async () => {
                          await api("/api/admin/mail/test", "POST");
                          notify(`测试邮件已发送至 ${user.email}`);
                        });
                      }}
                    />
                  </CardContent>
                </Card>

                <Card glass="regular">
                  <CardHeader>
                    <div className="mb-2 flex size-11 items-center justify-center rounded-2xl bg-primary/10 text-primary">
                      <Mail className="size-5" />
                    </div>
                    <CardTitle>让账户找回更顺畅</CardTitle>
                    <CardDescription>
                      启用后，用户可在登录页通过邮箱获取一次性密码重置链接。
                    </CardDescription>
                  </CardHeader>
                  <CardContent className="space-y-4 text-sm">
                    {[
                      [
                        "1",
                        "填写服务配置",
                        "在邮箱服务商处开启 SMTP，获取专用授权码。",
                      ],
                      [
                        "2",
                        "测试邮件发送",
                        "保存配置后，向当前管理员邮箱发送测试邮件。",
                      ],
                      [
                        "3",
                        "随时处理申诉",
                        "无法访问邮箱的用户仍可提交管理员申诉。",
                      ],
                    ].map(([num, title, desc]) => (
                      <div key={num} className="flex items-start gap-3">
                        <span className="flex size-6 shrink-0 items-center justify-center rounded-full bg-primary/10 text-xs font-semibold text-primary">
                          {num}
                        </span>
                        <div className="space-y-0.5">
                          <div className="font-medium">{title}</div>
                          <p className="text-xs text-muted-foreground">
                            {desc}
                          </p>
                        </div>
                      </div>
                    ))}
                  </CardContent>
                  <CardFooter className="gap-1.5 text-xs text-muted-foreground">
                    <LockKeyhole className="size-3.5" />
                    SMTP 凭据经过加密保存
                  </CardFooter>
                </Card>
              </div>
            )}

            {page === "appeals" && (
              <Card>
                <CardHeader>
                  <CardTitle>账户找回申诉</CardTitle>
                  <CardAction>
                    <Badge variant={pending > 0 ? "default" : "secondary"}>
                      {pending} 项待处理
                    </Badge>
                  </CardAction>
                </CardHeader>
                <CardContent>
                  {appeals.length ? (
                    <div className="space-y-3">
                      {appeals.map((a) => (
                        <div
                          key={a.id}
                          className="space-y-2.5 rounded-xl border border-border p-4"
                        >
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <h3 className="text-sm font-semibold">{a.email}</h3>
                            <Badge
                              variant={
                                a.status === "pending"
                                  ? "secondary"
                                  : a.status === "approved"
                                    ? "default"
                                    : "outline"
                              }
                            >
                              {a.status === "pending"
                                ? "待核实"
                                : a.status === "approved"
                                  ? "已批准"
                                  : "已拒绝"}
                            </Badge>
                          </div>
                          <p className="text-sm text-muted-foreground">
                            {a.reason}
                          </p>
                          <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
                            <span>联系方式：{a.contact}</span>
                            <span>{time(a.created_at)}</span>
                          </div>
                          {a.note && (
                            <div className="rounded-lg bg-muted/50 px-3 py-2 text-xs text-muted-foreground">
                              处理说明：{a.note}
                            </div>
                          )}
                          {a.status === "pending" && (
                            <div className="pt-1">
                              <Button
                                variant="outline"
                                size="sm"
                                onClick={() => open("appeal", a)}
                              >
                                核实并处理
                                <ChevronRight className="size-4" />
                              </Button>
                            </div>
                          )}
                        </div>
                      ))}
                    </div>
                  ) : (
                    <EmptyState
                      icon={LifeBuoy}
                      title="暂无找回申诉"
                      description="用户提交的账户申诉会显示在这里。请核实账户归属后再提供找回链接。"
                    />
                  )}
                </CardContent>
              </Card>
            )}

            {page === "audit" && (
              <Card>
                <TableToolbar
                  title="操作记录"
                  count={audits.length}
                  search={search}
                  setSearch={setSearch}
                />
                <CardContent>
                  <AuditTable
                    audits={filtered(
                      audits,
                      (a) =>
                        a.email + a.action + (actionLabel[a.action] || ""),
                    )}
                  />
                </CardContent>
                <CardFooter className="text-xs text-muted-foreground">
                  展示最近 100 条记录。
                  {user.role === "admin"
                    ? "管理员可查看所有用户操作。"
                    : "仅展示你自己的操作。"}
                </CardFooter>
              </Card>
            )}

            {page === "docs" && (
              <div className="space-y-5">
                <Docs copy={copy} />
                <OAuthDocs />
              </div>
            )}
          </main>
        </SidebarInset>
      </SidebarProvider>

      <Dialog
        open={!!modal}
        onOpenChange={(nextOpen) => {
          if (!nextOpen) close();
        }}
      >
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>{modalTitle}</DialogTitle>
          </DialogHeader>

          {error && (
            <Alert variant="destructive" role="alert">
              <AlertCircle className="size-4" />
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}

          {modal?.type === "application" && (
            <form
              className="space-y-4"
              onSubmit={submit(async (f) => {
                await api("/api/applications", "POST", f);
                await refresh();
                setModal(null);
                notify("应用已创建");
              })}
            >
              <FormField id="app-name" label="应用名称">
                <Input
                  id="app-name"
                  name="name"
                  placeholder="例如：客户服务平台"
                  required
                  maxLength={80}
                />
              </FormField>
              <FormField id="app-desc" label="应用描述">
                <Textarea
                  id="app-desc"
                  name="description"
                  placeholder="描述应用的用途"
                  maxLength={500}
                  rows={3}
                />
              </FormField>
              <Button type="submit" className="w-full" disabled={busy}>
                {busy && <Spinner className="size-4" />}
                创建应用
              </Button>
            </form>
          )}

          {modal?.type === "key" && (
            <CreateKeyForm
              admin={user.role === "admin"}
              apps={apps}
              defaultAppId={modal.data?.id}
              busy={busy}
              onSubmit={async (payload) => {
                await run(async () => {
                  const b = await api("/api/keys", "POST", payload);
                  await refresh();
                  setModal({ type: "secret", data: b.key });
                });
              }}
            />
          )}

          {(modal?.type === "secret" || modal?.type === "recovery") && (
            <div className="space-y-4">
              <Alert>
                <Info className="size-4" />
                <AlertDescription>
                  {modal.type === "secret"
                    ? "完整密钥只显示这一次，请妥善保存。"
                    : "此链接 30 分钟内有效。请通过已核实的联系方式交给申诉人，仅显示一次。"}
                </AlertDescription>
              </Alert>
              <div className="rounded-xl border border-border bg-muted/50 p-3 font-mono text-xs break-all select-all">
                {modal.data}
              </div>
              <Button className="w-full" onClick={() => copy(modal.data)}>
                <Copy className="size-4" />
                复制{modal.type === "secret" ? "密钥" : "链接"}
              </Button>
            </div>
          )}

          {modal?.type === "password" && (
            <form
              className="space-y-4"
              onSubmit={submit(async (f) => {
                await api("/api/password", "POST", f);
                setModal(null);
                notify("密码已更新，其他设备会话已撤销");
              })}
            >
              <FormField id="pwd-current" label="当前密码">
                <Input
                  id="pwd-current"
                  type="password"
                  name="current_password"
                  autoComplete="current-password"
                  required
                />
              </FormField>
              <FormField id="pwd-new" label="新密码" hint="10–72 个字节">
                <Input
                  id="pwd-new"
                  type="password"
                  name="password"
                  minLength={10}
                  maxLength={72}
                  autoComplete="new-password"
                  required
                />
              </FormField>
              {user.tfa && (
                <FormField id="pwd-code" label="两步验证码 / 备用恢复码">
                  <Input
                    id="pwd-code"
                    name="code"
                    autoComplete="one-time-code"
                    required
                  />
                </FormField>
              )}
              <Button type="submit" className="w-full" disabled={busy}>
                {busy && <Spinner className="size-4" />}
                更新密码
              </Button>
            </form>
          )}

          {modal?.type === "setup2fa" && (
            <form
              className="space-y-4"
              onSubmit={submit(async (f) => {
                const b = await api("/api/2fa/setup", "POST", f);
                setModal({ type: "verify2fa", data: b });
              })}
            >
              <p className="text-sm text-muted-foreground">
                先验证账户密码，然后使用验证器扫描二维码。
              </p>
              <FormField id="tfa-setup-pwd" label="当前密码">
                <Input
                  id="tfa-setup-pwd"
                  type="password"
                  name="password"
                  required
                  autoComplete="current-password"
                />
              </FormField>
              <Button type="submit" className="w-full" disabled={busy}>
                {busy && <Spinner className="size-4" />}
                继续
                <ChevronRight className="size-4" />
              </Button>
            </form>
          )}

          {modal?.type === "verify2fa" && (
            <div className="space-y-4">
              <p className="text-sm text-muted-foreground">
                在身份验证器中扫描二维码，输入生成的 6 位验证码完成绑定。
              </p>
              <div className="flex justify-center">
                <div className="rounded-2xl border border-border bg-white p-3">
                  <QRCodeSVG
                    value={modal.data.url}
                    size={176}
                    marginSize={2}
                  />
                </div>
              </div>
              <FormField label="也可手动输入密钥">
                <div className="flex items-center justify-between gap-2 rounded-xl border border-border bg-muted/40 px-3 py-2 text-xs">
                  <code className="break-all">{modal.data.secret}</code>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-xs"
                    aria-label="复制验证器密钥"
                    onClick={() => copy(modal.data.secret)}
                  >
                    <Copy className="size-3.5" />
                  </Button>
                </div>
              </FormField>
              <form
                className="space-y-4"
                onSubmit={submit(async (f) => {
                  const b = await api("/api/2fa/enable", "POST", f);
                  await refresh();
                  setModal({ type: "backup", data: b.backup_codes });
                })}
              >
                <FormField id="tfa-verify-code" label="验证器验证码">
                  <Input
                    id="tfa-verify-code"
                    name="code"
                    placeholder="000000"
                    pattern="[0-9]{6}"
                    inputMode="numeric"
                    autoComplete="one-time-code"
                    required
                  />
                </FormField>
                <Button type="submit" className="w-full" disabled={busy}>
                  {busy && <Spinner className="size-4" />}
                  验证并开启
                </Button>
              </form>
            </div>
          )}

          {modal?.type === "backup" && (
            <div className="space-y-4">
              <Alert>
                <Info className="size-4" />
                <AlertDescription>
                  每个备用码只能使用一次。验证器不可用时可用它登录，请立即离线保存。
                </AlertDescription>
              </Alert>
              <div className="grid grid-cols-2 gap-2">
                {modal.data.map((c: string) => (
                  <code
                    key={c}
                    className="rounded-lg border border-border bg-muted/50 px-3 py-2 text-center text-xs font-medium"
                  >
                    {c}
                  </code>
                ))}
              </div>
              <Button
                className="w-full"
                onClick={() => copy(modal.data.join("\n"))}
              >
                <Copy className="size-4" />
                复制全部备用码
              </Button>
            </div>
          )}

          {modal?.type === "disable2fa" && (
            <form
              className="space-y-4"
              onSubmit={submit(async (f) => {
                await api("/api/2fa/disable", "POST", f);
                await refresh();
                setModal(null);
                notify("两步验证已关闭");
              })}
            >
              <Alert variant="destructive">
                <AlertTriangle className="size-4" />
                <AlertDescription>
                  关闭后，登录账户只需要邮箱和密码。
                </AlertDescription>
              </Alert>
              <FormField id="tfa-disable-pwd" label="账户密码">
                <Input
                  id="tfa-disable-pwd"
                  type="password"
                  name="password"
                  required
                  autoComplete="current-password"
                />
              </FormField>
              <FormField id="tfa-disable-code" label="验证码或备用恢复码">
                <Input
                  id="tfa-disable-code"
                  name="code"
                  required
                  autoComplete="one-time-code"
                />
              </FormField>
              <Button
                type="submit"
                variant="destructive"
                className="w-full"
                disabled={busy}
              >
                {busy && <Spinner className="size-4" />}
                关闭两步验证
              </Button>
            </form>
          )}

          {(modal?.type === "revokeKey" ||
            modal?.type === "revokeSession") && (
            <div className="space-y-4">
              <p className="text-sm text-muted-foreground">
                {modal.type === "revokeKey"
                  ? `撤销「${modal.data.name}」后，使用此密钥的 API 调用将立即失效。`
                  : `确定结束「${modal.data.app_name}」的登录会话？该设备需要重新登录。`}
              </p>
              <div className="flex flex-wrap justify-end gap-2">
                <Button variant="outline" onClick={close} disabled={busy}>
                  取消
                </Button>
                <Button
                  variant="destructive"
                  disabled={busy}
                  onClick={() =>
                    void run(async () => {
                      if (modal.type === "revokeKey") {
                        await api(`/api/keys/${modal.data.id}`, "DELETE");
                        await refresh();
                      } else {
                        await api(`/api/sessions/${modal.data.id}`, "DELETE");
                        if (modal.data.current) {
                          setUser(null);
                        } else {
                          await refresh();
                        }
                      }
                      setModal(null);
                      notify("访问已撤销");
                    })
                  }
                >
                  {busy && <Spinner className="size-4" />}
                  确认{modal.type === "revokeKey" ? "撤销" : "结束"}
                </Button>
              </div>
            </div>
          )}

          {modal?.type === "user" && (
            <ManageUserForm
              account={modal.data}
              busy={busy}
              onSubmit={async (payload) => {
                await run(async () => {
                  await api(
                    `/api/admin/users/${modal.data.id}`,
                    "PATCH",
                    payload,
                  );
                  await refresh();
                  setModal(null);
                  notify("用户权限已更新");
                });
              }}
            />
          )}

          {modal?.type === "appeal" && (
            <ResolveAppealForm
              appeal={modal.data}
              busy={busy}
              onSubmit={async (payload) => {
                await run(async () => {
                  const b = await api(
                    `/api/admin/appeals/${modal.data.id}/resolve`,
                    "POST",
                    payload,
                  );
                  if (b.recovery_url) {
                    setModal({ type: "recovery", data: b.recovery_url });
                    await refresh();
                  } else {
                    await refresh();
                    setModal(null);
                    notify("申诉已拒绝");
                  }
                });
              }}
            />
          )}
        </DialogContent>
      </Dialog>
    </div>
  );
}

function Stat({
  label,
  value,
  icon: Icon,
  note,
  active = false,
}: {
  label: string;
  value: string | number;
  icon: React.ElementType;
  note: string;
  active?: boolean;
}) {
  return (
    <Card size="sm">
      <CardHeader className="pb-1">
        <CardDescription>{label}</CardDescription>
        <CardAction>
          <Icon className="size-4 text-muted-foreground" />
        </CardAction>
      </CardHeader>
      <CardContent className="space-y-1">
        <div className="flex items-baseline gap-1 text-2xl font-semibold tracking-tight tabular-nums">
          <span>{value}</span>
          {typeof value === "number" && (
            <span className="text-xs font-normal text-muted-foreground">
              个
            </span>
          )}
        </div>
        <p className="flex items-center gap-1.5 text-xs text-muted-foreground">
          <span
            className={cn(
              "size-1.5 shrink-0 rounded-full",
              active ? "bg-primary" : "bg-muted-foreground/40",
            )}
          />
          {note}
        </p>
      </CardContent>
    </Card>
  );
}

function SecurityRow({
  done,
  title,
  detail,
  action,
  onClick,
}: {
  done: boolean;
  title: string;
  detail: string;
  action: string;
  onClick: () => void;
}) {
  return (
    <div className="flex items-center gap-3 py-3 first:pt-0 last:pb-0">
      <div
        className={cn(
          "flex size-7 shrink-0 items-center justify-center rounded-full",
          done
            ? "bg-primary/15 text-primary"
            : "bg-muted text-muted-foreground",
        )}
      >
        {done ? (
          <Check className="size-3.5" />
        ) : (
          <LockKeyhole className="size-3.5" />
        )}
      </div>
      <div className="min-w-0 flex-1">
        <div className="text-sm font-medium">{title}</div>
        <div className="truncate text-xs text-muted-foreground">{detail}</div>
      </div>
      <Button variant="ghost" size="sm" onClick={onClick}>
        {action}
        <ChevronRight className="size-3.5" />
      </Button>
    </div>
  );
}

function TableToolbar({
  title,
  count,
  search,
  setSearch,
}: {
  title: string;
  count: number;
  search: string;
  setSearch: (s: string) => void;
}) {
  return (
    <CardHeader className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
      <CardTitle className="flex items-center gap-2">
        {title}
        <Badge variant="secondary">{count}</Badge>
      </CardTitle>
      <InputGroup className="sm:w-64">
        <InputGroupAddon align="inline-start">
          <Search className="size-4 text-muted-foreground" />
        </InputGroupAddon>
        <InputGroupInput
          aria-label="搜索"
          placeholder="搜索…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
      </InputGroup>
    </CardHeader>
  );
}

function AuditTable({ audits }: { audits: Audit[] }) {
  return audits.length ? (
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead>操作事件</TableHead>
          <TableHead>操作账户</TableHead>
          <TableHead>IP 地址</TableHead>
          <TableHead>时间</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {audits.map((a, i) => {
          const warn =
            a.action.includes("revoke") || a.action.includes("failed");
          return (
            <TableRow key={i}>
              <TableCell>
                <div className="flex items-center gap-2 font-medium">
                  <span
                    className={cn(
                      "size-1.5 shrink-0 rounded-full",
                      warn ? "bg-destructive" : "bg-primary",
                    )}
                  />
                  <span>{actionLabel[a.action] || a.action}</span>
                </div>
                {a.detail && (
                  <div
                    className="mt-0.5 max-w-md truncate text-xs text-muted-foreground"
                    title={a.detail}
                  >
                    {a.detail}
                  </div>
                )}
              </TableCell>
              <TableCell>{a.email}</TableCell>
              <TableCell>
                <code className="rounded bg-muted px-1.5 py-0.5 text-xs">
                  {a.ip}
                </code>
              </TableCell>
              <TableCell className="text-muted-foreground">
                {time(a.created_at)}
              </TableCell>
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  ) : (
    <EmptyState
      icon={ScrollText}
      title="暂无操作记录"
      description="账户登录、配置变更等操作会记录在这里。"
    />
  );
}

function Docs({ copy }: { copy: (s: string) => void }) {
  const healthSnippet = `# 公开健康查询，无需登录或 API Key
curl -i '${location.origin}/health'

# 通过 API 路径查询，非 2xx 状态时返回非零退出码
curl --fail-with-body '${location.origin}/api/health'`;
  const snippet = `# 在应用服务端调用，禁止在浏览器暴露 API Key\ncurl -X POST '${location.origin}/v1/auth/login' \\\n  -H 'Content-Type: application/json' \\\n  -H 'X-API-Key: YOUR_API_KEY' \\\n  -d '{"email":"user@example.com","password":"your-password","code":"123456"}'`;

  return (
    <div className="space-y-5">
      <Card glass="regular">
        <CardHeader>
          <div className="mb-2 flex size-11 items-center justify-center rounded-2xl bg-primary/10 text-primary">
            <Terminal className="size-5" />
          </div>
          <CardTitle>开始连接你的应用</CardTitle>
          <CardDescription>
            管理员创建应用 → 配置应用角色和用户授权 → 创建 API Key →
            在应用服务端调用接口。
          </CardDescription>
        </CardHeader>
        <CardContent>
          <Alert>
            <Info className="size-4" />
            <AlertDescription>
              所有账户共用一个身份目录。第三方注册创建普通用户，不会授予管理权限。
            </AlertDescription>
          </Alert>
        </CardContent>
      </Card>

      <IntegrationPrompt copy={copy} />

      <Card>
        <CardHeader>
          <CardTitle>应用权限 API 对接</CardTitle>
          <CardDescription>以订单审批为例，从创建 reviewer 角色到验证撤销结果。</CardDescription>
        </CardHeader>
        <CardContent className="space-y-3 text-sm leading-relaxed">
          <ol className="list-decimal space-y-2 pl-5">
            <li>管理端使用 <code>permissions:manage</code> Key 和本应用的管理员 Bearer 会话，读取权限策略，再携带其版本保存角色和操作规则。</li>
            <li>读取目标用户的角色，将 <code>reviewer</code> 加入已有集合。保存时携带成员版本和策略版本，收到 409 时重新读取并合并修改。</li>
            <li>业务端使用 <code>permissions:check</code> Key 和实际操作者的 Bearer 会话，调用 <code>GET /v1/permissions/orders.approve</code>。仅在 HTTP 200 且 <code>allowed === true</code> 时执行审批。</li>
          </ol>
          <a href="/guides/application-permissions.md" download className="inline-flex text-primary underline">
            下载完整权限 API 对接文档（Markdown，含 curl 命令及 JSON 响应）
          </a>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>公开健康查询</CardTitle>
          <CardAction>
            <Badge variant="secondary">无需认证</Badge>
          </CardAction>
          <CardDescription>
            用于监控服务及 SQLite 数据库连接，无需登录 Cookie、X-API-Key 或
            Bearer Token，无需请求体。
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>方法 / 路径</TableHead>
                <TableHead>正常响应</TableHead>
                <TableHead>用途</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {[
                ["/health", '200 · {"status":"ok"}', "公开健康查询"],
                ["/api/health", '200 · {"status":"ok"}', "通过 API 路径查询"],
                ["/healthz", "204 · 无响应体", "容器健康探针"],
              ].map(([path, response, usage]) => (
                <TableRow key={path}>
                  <TableCell className="space-x-1.5">
                    <Badge variant="secondary">GET</Badge>
                    <code className="text-xs">{path}</code>
                  </TableCell>
                  <TableCell>
                    <code className="text-xs">{response}</code>
                  </TableCell>
                  <TableCell className="text-muted-foreground">
                    {usage}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
          <p className="text-xs leading-relaxed text-muted-foreground">
            数据库不可用时均返回 HTTP 503 与{" "}
            <code className="rounded bg-muted px-1 py-0.5 text-foreground">
              {'{"error":"服务暂不可用"}'}
            </code>
            。数据库检查超时为 2
            秒，响应禁止缓存，不返回内部错误详情；健康检查不包含 SMTP
            送达或其他外部服务。
          </p>
        </CardContent>
      </Card>

      <CodeBlock>
        <CodeBlockHeader>
          <CodeBlockTitle>健康查询调用示例</CodeBlockTitle>
          <CodeBlockActions>
            <CodeBlockCopyButton value={healthSnippet} />
          </CodeBlockActions>
        </CodeBlockHeader>
        <CodeBlockContent>{healthSnippet}</CodeBlockContent>
        <CodeBlockFooter>
          示例使用当前访问地址，生产环境请替换为实际 Auth
          服务地址。调用方应同时处理 HTTP 503、请求超时与网络连接失败。
        </CodeBlockFooter>
      </CodeBlock>

      <Card>
        <CardHeader>
          <CardTitle>第三方认证 API 端点</CardTitle>
          <CardAction>
            <Badge>v1</Badge>
          </CardAction>
          <CardDescription>
            以下 /v1 接口均需要 X-API-Key；会话接口还需要 Bearer Token。API Key
            仅保存在应用服务端。
          </CardDescription>
        </CardHeader>
        <CardContent>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>方法 / 路径</TableHead>
                <TableHead>所需权限</TableHead>
                <TableHead>说明</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {[
                [
                  "POST",
                  "/v1/auth/register",
                  "auth:register",
                  "注册：email、name、password",
                ],
                [
                  "POST",
                  "/v1/auth/login",
                  "auth:login",
                  "登录：email、password、code（启用 2FA 时必填）",
                ],
                [
                  "GET",
                  "/v1/session",
                  "session:read",
                  "获取登录用户，需要 Bearer Token",
                ],
                [
                  "GET",
                  "/v1/permissions/{permission}",
                  "permissions:check",
                  "携带本应用 Bearer Token；已授权返回 200 和 allowed:true，未授权返回 403。",
                ],
                ["GET / PUT", "/v1/applications/{id}/permissions", "permissions:manage", "管理员读取或保存应用角色和权限规则，需要同应用管理员 Bearer Token。"],
                ["GET", "/v1/session/permissions", "permissions:check", "查看当前用户在本应用的角色和有效权限。"],
                ["GET", "/v1/applications/{id}/members", "permissions:manage", "管理员分页查看本应用已分配自定义角色的用户。"],
                ["GET / PUT", "/v1/applications/{id}/members/{uid}/roles", "permissions:manage", "管理员查询用户的有效权限，或分配、撤销本应用角色。"],
                [
                  "POST",
                  "/v1/session/heartbeat",
                  "session:read",
                  "每 30 秒上报心跳，需要 Bearer Token",
                ],
                [
                  "POST",
                  "/v1/auth/logout",
                  "任意有效 Key",
                  "撤销当前会话，需要 Bearer Token",
                ],
              ].map(([method, path, scope, desc]) => (
                <TableRow key={path}>
                  <TableCell className="space-x-1.5">
                    <Badge variant={method === "GET" ? "secondary" : "default"}>
                      {method}
                    </Badge>
                    <code className="text-xs">{path}</code>
                  </TableCell>
                  <TableCell>
                    <code className="rounded bg-muted px-1.5 py-0.5 text-xs">
                      {scope}
                    </code>
                  </TableCell>
                  <TableCell className="text-muted-foreground">
                    {desc}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </CardContent>
      </Card>

      <CodeBlock>
        <CodeBlockHeader>
          <CodeBlockTitle>登录调用示例</CodeBlockTitle>
          <CodeBlockActions>
            <CodeBlockCopyButton value={snippet} />
          </CodeBlockActions>
        </CodeBlockHeader>
        <CodeBlockContent>{snippet}</CodeBlockContent>
        <CodeBlockFooter>
          登录响应包含 access_token，有效期 24 小时。会话接口需同时携带
          X-API-Key 和 Authorization: Bearer
          &lt;access_token&gt;，且必须属于同一应用。
        </CodeBlockFooter>
      </CodeBlock>

      <Card>
        <CardHeader>
          <CardTitle>处理两步验证与错误</CardTitle>
        </CardHeader>
        <CardContent className="space-y-2 text-sm leading-relaxed text-muted-foreground">
          <p>
            未提交验证码时，启用 2FA 的账户会收到 401 与{" "}
            <code className="rounded bg-muted px-1 py-0.5 text-xs text-foreground">
              requires_2fa: true
            </code>
            。提示用户输入验证码或备用恢复码后，再次提交登录请求。验证码不可重复使用。
          </p>
          <p>
            400：请求不合法 · 401：认证失败 · 403：权限不足 · 409：账户冲突 ·
            429：请求频繁（每 IP 每分钟最多 30 次认证请求）。
          </p>
        </CardContent>
      </Card>
    </div>
  );
}

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <LiquidLocaleProvider defaultLocale="zh">
      <TooltipProvider>
        <App />
        <Toaster />
      </TooltipProvider>
    </LiquidLocaleProvider>
  </React.StrictMode>,
);
