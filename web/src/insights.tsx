import React, { useEffect, useRef, useState } from "react";
import { actionLabel } from "./audit";
import { RouteLink } from "./routes";
import {
  Activity,
  AlertCircle,
  ArrowLeft,
  Building2,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Fingerprint,
  Info,
  LogIn,
  RefreshCw,
  Search,
  UserRound,
  Users,
} from "lucide-react";
import { Alert, AlertDescription } from "@asukacc/liquid-sc/alert";
import { Avatar, AvatarFallback } from "@asukacc/liquid-sc/avatar";
import { Badge } from "@asukacc/liquid-sc/badge";
import { Button, buttonVariants } from "@asukacc/liquid-sc/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@asukacc/liquid-sc/card";
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@asukacc/liquid-sc/collapsible";
import { Field, FieldDescription, FieldLabel } from "@asukacc/liquid-sc/field";
import { Input } from "@asukacc/liquid-sc/input";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@asukacc/liquid-sc/input-group";
import {
  NativeSelect,
  NativeSelectOption,
} from "@asukacc/liquid-sc/native-select";
import { Progress } from "@asukacc/liquid-sc/progress";
import { Spinner } from "@asukacc/liquid-sc/spinner";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@asukacc/liquid-sc/table";
import { Tabs, TabsList, TabsTrigger } from "@asukacc/liquid-sc/tabs";
import { Textarea } from "@asukacc/liquid-sc/textarea";
import { cn } from "@asukacc/liquid-sc/utils";

type API = (path: string, method?: string, data?: unknown) => Promise<any>;
type Account = {
  id: string;
  name: string;
  email: string;
  role: string;
  disabled: boolean;
  tfa: boolean;
  created_at: number;
};
type Profile = {
  name: string;
  phone: string;
  organization: string;
  department: string;
  job_title: string;
  location: string;
  bio: string;
  locale: string;
  time_zone: string;
  revision: number;
  updated_at: number;
};
type Stats = {
  generated_at: number;
  timezone: string;
  summary: {
    total_users: number;
    enabled_users: number;
    disabled_users: number;
    tfa_users: number;
    online_users: number;
    active_today: number;
    active_7d: number;
    active_30d: number;
    logins_30d: number;
    new_users_30d: number;
    last_seen: number;
  };
  days: { date: string; active: number; logins: number; new_users: number }[];
  apps: { id: string; name: string; active_users: number; logins: number }[];
  roles: { name: string; count: number }[];
};
type Detail = {
  user: Account;
  profile: Profile;
  annotations: { tags: string[]; notes: string; revision: number };
  analytics: Stats;
  sessions: {
    id: string;
    app_name: string;
    ip: string;
    agent: string;
    last_seen: number;
    online: boolean;
  }[];
  audits: { action: string; detail: string; created_at: number; ip: string }[];
};
type Directory = {
  items: {
    user: Account;
    organization: string;
    department: string;
    tags: string[];
    last_seen: number;
    online: boolean;
  }[];
  total: number;
  page: number;
  page_size: number;
};

const roles: Record<string, string> = {
  admin: "管理员",
  developer: "开发者",
  user: "普通用户",
};
const date = (value: number) =>
  value ? new Date(value * 1000).toLocaleString("zh-CN") : "暂无记录";

function useResource<T>(path: string, api: API, revision = 0) {
  const [state, setState] = useState<{
    data: T | null;
    error: string;
    loading: boolean;
  }>({ data: null, error: "", loading: true });

  useEffect(() => {
    let current = true;
    setState({ data: null, error: "", loading: true });
    api(path)
      .then((data) => {
        if (current) setState({ data, error: "", loading: false });
      })
      .catch((error) => {
        if (current)
          setState({ data: null, error: error.message, loading: false });
      });
    return () => {
      current = false;
    };
  }, [path, api, revision]);

  return state;
}

function ResourceStatus({
  loading,
  error,
}: {
  loading: boolean;
  error: string;
}) {
  if (error)
    return (
      <Alert variant="destructive" role="alert">
        <AlertCircle className="size-4" />
        <AlertDescription>{error}</AlertDescription>
      </Alert>
    );
  return loading ? (
    <div
      className="flex items-center gap-2 py-8 text-sm text-muted-foreground"
      role="status"
    >
      <Spinner className="size-4" />
      正在读取数据…
    </div>
  ) : null;
}

function InputField({
  id,
  label,
  name,
  value,
  limit,
  required = false,
  hint,
}: {
  id: string;
  label: string;
  name: string;
  value: string;
  limit: number;
  required?: boolean;
  hint?: string;
}) {
  return (
    <Field>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Input
        id={id}
        name={name}
        defaultValue={value}
        maxLength={limit}
        required={required}
      />
      {hint && <FieldDescription>{hint}</FieldDescription>}
    </Field>
  );
}

export function ProfileEditor({
  api,
  onSaved,
}: {
  api: API;
  onSaved: () => Promise<void>;
}) {
  const [revision, setRevision] = useState(0);
  const state = useResource<Profile>("/api/profile", api, revision);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);

  return (
    <div className="grid gap-5 lg:grid-cols-[minmax(0,1fr)_20rem] lg:items-start">
      <Card>
        <CardHeader>
          <CardTitle>个人资料</CardTitle>
          <CardDescription>完善工作信息，让你的身份更清晰</CardDescription>
          <CardAction>
            <UserRound className="size-5 text-muted-foreground" />
          </CardAction>
        </CardHeader>
        <CardContent>
          <ResourceStatus {...state} />
          {state.data && (
            <form
              className="space-y-4"
              key={`${revision}-${state.data.revision}`}
              onSubmit={async (event) => {
                event.preventDefault();
                if (busy) return;
                const values = Object.fromEntries(
                  new FormData(event.currentTarget),
                );
                setBusy(true);
                setError("");
                setSaved(false);
                try {
                  await api("/api/profile", "PUT", {
                    ...values,
                    expected_revision: state.data!.revision,
                  });
                  setRevision((value) => value + 1);
                  await onSaved();
                  setSaved(true);
                } catch (err) {
                  setError((err as Error).message);
                } finally {
                  setBusy(false);
                }
              }}
            >
              {error && (
                <Alert variant="destructive" role="alert">
                  <AlertCircle className="size-4" />
                  <AlertDescription className="flex flex-wrap items-center justify-between gap-2">
                    <span>{error}</span>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      onClick={() => {
                        setError("");
                        setRevision((value) => value + 1);
                      }}
                    >
                      重新加载
                    </Button>
                  </AlertDescription>
                </Alert>
              )}
              {saved && (
                <Alert role="status">
                  <Info className="size-4" />
                  <AlertDescription>个人资料已保存</AlertDescription>
                </Alert>
              )}
              <InputField
                id="profile-name"
                label="姓名 / 显示名称"
                name="name"
                value={state.data.name}
                limit={80}
                required
              />
              <div className="grid gap-4 sm:grid-cols-2">
                <InputField
                  id="profile-org"
                  label="组织 / 公司"
                  name="organization"
                  value={state.data.organization}
                  limit={160}
                />
                <InputField
                  id="profile-dept"
                  label="部门"
                  name="department"
                  value={state.data.department}
                  limit={120}
                />
                <InputField
                  id="profile-title"
                  label="职位"
                  name="job_title"
                  value={state.data.job_title}
                  limit={120}
                />
                <InputField
                  id="profile-location"
                  label="所在地区"
                  name="location"
                  value={state.data.location}
                  limit={160}
                />
              </div>
              <InputField
                id="profile-phone"
                label="联系电话（可选）"
                name="phone"
                value={state.data.phone}
                limit={32}
                hint="仅作为资料保存，未验证，不可用于登录或找回账户。"
              />
              <Field>
                <FieldLabel htmlFor="profile-bio">个人简介</FieldLabel>
                <Textarea
                  id="profile-bio"
                  name="bio"
                  defaultValue={state.data.bio}
                  maxLength={1000}
                  rows={3}
                />
              </Field>
              <div className="grid gap-4 sm:grid-cols-2">
                <InputField
                  id="profile-locale"
                  label="语言偏好"
                  name="locale"
                  value={state.data.locale}
                  limit={35}
                  hint="例如 zh-CN、en-US；当前界面使用简体中文。"
                />
                <InputField
                  id="profile-tz"
                  label="时区偏好"
                  name="time_zone"
                  value={state.data.time_zone}
                  limit={80}
                  hint="例如 Asia/Shanghai；活跃统计统一使用 UTC。"
                />
              </div>
              <div className="flex flex-wrap gap-2 pt-2">
                <Button type="submit" disabled={busy}>
                  {busy && <Spinner className="size-4" />}
                  保存资料
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  disabled={busy}
                  onClick={() => {
                    setError("");
                    setSaved(false);
                    setRevision((value) => value + 1);
                  }}
                >
                  重新加载
                </Button>
              </div>
            </form>
          )}
        </CardContent>
      </Card>

      <Card glass="regular">
        <CardHeader>
          <div className="mb-2 flex size-11 items-center justify-center rounded-2xl bg-primary/10 text-primary">
            <Fingerprint className="size-5" />
          </div>
          <CardTitle>你的资料，你来定义</CardTitle>
        </CardHeader>
        <CardContent className="space-y-3 text-sm leading-relaxed text-muted-foreground">
          <p>
            组织、部门与职位帮助管理员了解用户构成。这里填写的信息均为自述资料，不代表经过身份验证。
          </p>
          <p>
            联系电话不参与认证。邮箱、角色与安全设置沿用独立的安全流程；管理员内部标签和备注不会提供给第三方应用。
          </p>
          <p>所有字段长度以 UTF-8 字节计算；中文通常占 3 字节。</p>
        </CardContent>
      </Card>
    </div>
  );
}

function Trend({ stats }: { stats: Stats }) {
  const [metric, setMetric] = useState<"active" | "logins" | "new_users">(
    "active",
  );
  const [selected, setSelected] = useState<number | null>(null);
  const [showTable, setShowTable] = useState(false);

  const names = {
    active: "活跃用户",
    logins: "登录次数",
    new_users: "新增用户",
  };
  const max = Math.max(1, ...stats.days.map((day) => day[metric]));
  const height = 150;
  const width = 700;
  const points = stats.days
    .map(
      (day, i) =>
        `${28 + (i * (width - 56)) / Math.max(1, stats.days.length - 1)},${height + 15 - (day[metric] / max) * height}`,
    )
    .join(" ");
  const selectedDay = stats.days[selected ?? stats.days.length - 1];

  return (
    <Card>
      <CardHeader>
        <CardTitle>最近 30 天的使用趋势</CardTitle>
        <CardDescription>
          按 UTC 自然日统计 · 活跃指成功登录或有效心跳
        </CardDescription>
        <CardAction>
          <Activity className="size-5 text-muted-foreground" />
        </CardAction>
      </CardHeader>
      <CardContent className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <Tabs
            value={metric}
            onValueChange={(value) =>
              setMetric(value as "active" | "logins" | "new_users")
            }
          >
            <TabsList glass>
              {(Object.keys(names) as (keyof typeof names)[]).map((key) => (
                <TabsTrigger key={key} value={key}>
                  {names[key]}
                </TabsTrigger>
              ))}
            </TabsList>
          </Tabs>
          <span
            className="text-sm text-muted-foreground"
            aria-live="polite"
          >
            {selectedDay?.date} · {names[metric]}{" "}
            <strong className="font-semibold text-foreground">
              {selectedDay?.[metric] ?? 0}
            </strong>
          </span>
        </div>

        <div className="w-full overflow-x-auto">
          <svg
            className="h-auto w-full min-w-[480px] text-muted-foreground"
            viewBox={`0 0 ${width} 195`}
            role="img"
            aria-label={`最近30天${names[metric]}趋势，最高 ${max}`}
          >
            {[0, 0.5, 1].map((value) => (
              <g key={value}>
                <line
                  x1="28"
                  x2={width - 28}
                  y1={15 + height * value}
                  y2={15 + height * value}
                  stroke="currentColor"
                  strokeOpacity="0.14"
                />
                <text
                  x="1"
                  y={19 + height * value}
                  fill="currentColor"
                  fontSize="11"
                >
                  {Number((max * (1 - value)).toFixed(1))}
                </text>
              </g>
            ))}
            <polygon
              points={`28,165 ${points} ${width - 28},165`}
              fill="var(--primary)"
              fillOpacity="0.1"
            />
            <polyline
              points={points}
              fill="none"
              stroke="var(--primary)"
              strokeWidth="2.5"
              strokeLinejoin="round"
            />
            {stats.days.map((day, index) => (
              <g key={day.date}>
                <circle
                  cx={
                    28 +
                    (index * (width - 56)) / Math.max(1, stats.days.length - 1)
                  }
                  cy={165 - (day[metric] / max) * height}
                  r={selected === index ? 5 : 2.5}
                  fill="var(--primary)"
                />
                <rect
                  x={
                    17 +
                    (index * (width - 56)) / Math.max(1, stats.days.length - 1)
                  }
                  y="10"
                  width="22"
                  height="165"
                  fill="transparent"
                  className="cursor-pointer"
                  onMouseEnter={() => setSelected(index)}
                  onClick={() => setSelected(index)}
                >
                  <title>
                    {day.date}：{names[metric]} {day[metric]}
                  </title>
                </rect>
              </g>
            ))}
            <text x="28" y="188" fill="currentColor" fontSize="11">
              {stats.days[0]?.date.slice(5)}
            </text>
            <text x={width - 60} y="188" fill="currentColor" fontSize="11">
              {stats.days.at(-1)?.date.slice(5)}
            </text>
          </svg>
        </div>

        <Collapsible open={showTable} onOpenChange={setShowTable}>
          <CollapsibleTrigger
            render={
              <Button type="button" variant="ghost" size="sm" className="px-2" />
            }
          >
            <ChevronDown
              className={cn(
                "size-4 transition-transform duration-200",
                showTable && "rotate-180",
              )}
            />
            {showTable ? "收起每日数据表" : "查看每日数据表"}
          </CollapsibleTrigger>
          <CollapsibleContent className="pt-3">
            <div className="max-h-72 overflow-auto rounded-xl border border-border">
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>日期（UTC）</TableHead>
                    <TableHead>活跃用户</TableHead>
                    <TableHead>登录次数</TableHead>
                    <TableHead>新增用户</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {stats.days.map((day) => (
                    <TableRow key={day.date}>
                      <TableCell className="font-mono text-xs">
                        {day.date}
                      </TableCell>
                      <TableCell>{day.active}</TableCell>
                      <TableCell>{day.logins}</TableCell>
                      <TableCell>{day.new_users}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>
          </CollapsibleContent>
        </Collapsible>
      </CardContent>
    </Card>
  );
}

function StatCard({
  label,
  value,
  note,
  icon: Icon,
}: {
  label: string;
  value: number;
  note: string;
  icon: React.ElementType;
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
        <div className="text-2xl font-semibold tracking-tight tabular-nums">
          {value.toLocaleString("zh-CN")}
        </div>
        <p className="text-xs text-muted-foreground">{note}</p>
      </CardContent>
    </Card>
  );
}

function Breakdown({ stats }: { stats: Stats }) {
  const maxActive = Math.max(1, ...stats.apps.map((a) => a.active_users));

  return (
    <div className="grid gap-5 lg:grid-cols-2">
      <Card>
        <CardHeader>
          <CardTitle>应用使用分布</CardTitle>
          <CardAction>
            <span className="text-xs text-muted-foreground">
              最近 30 天 · 前 20 项
            </span>
          </CardAction>
        </CardHeader>
        <CardContent className="space-y-4">
          {stats.apps.length ? (
            stats.apps.map((app) => (
              <div key={app.id} className="space-y-1.5">
                <div className="flex items-baseline justify-between gap-2 text-sm">
                  <span className="font-medium">{app.name}</span>
                  <span className="text-xs text-muted-foreground">
                    {app.active_users} 位活跃用户 · {app.logins} 次登录
                  </span>
                </div>
                <Progress
                  value={Math.round((app.active_users / maxActive) * 100)}
                  aria-label={`${app.name}活跃用户`}
                />
              </div>
            ))
          ) : (
            <p className="py-6 text-center text-sm text-muted-foreground">
              暂无应用活跃记录
            </p>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>用户构成与安全</CardTitle>
          <CardAction>
            <Users className="size-5 text-muted-foreground" />
          </CardAction>
        </CardHeader>
        <CardContent className="divide-y divide-border">
          {stats.roles.map((group) => (
            <div
              key={group.name}
              className="flex items-center justify-between py-2.5 text-sm first:pt-0"
            >
              <span className="text-muted-foreground">
                {roles[group.name] || group.name}
              </span>
              <span className="font-medium tabular-nums">
                {group.count} 人
              </span>
            </div>
          ))}
          <div className="flex items-center justify-between py-2.5 text-sm">
            <span className="text-muted-foreground">已启用两步验证</span>
            <span className="font-medium tabular-nums">
              {stats.summary.tfa_users} / {stats.summary.total_users}
            </span>
          </div>
          <div className="flex items-center justify-between py-2.5 text-sm last:pb-0">
            <span className="text-muted-foreground">停用账户</span>
            <span className="font-medium tabular-nums">
              {stats.summary.disabled_users} 人
            </span>
          </div>
        </CardContent>
      </Card>
    </div>
  );
}

function UserDetail({
  uid,
  api,
  manage,
  version,
}: {
  uid: string;
  api: API;
  manage: (user: Account) => void;
  version: number;
}) {
  const [revision, setRevision] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const state = useResource<Detail>(
    `/api/admin/users/${encodeURIComponent(uid)}`,
    api,
    revision + version,
  );
  const data = state.data;

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center gap-2">
        <RouteLink
          className={buttonVariants({ variant: "outline", size: "sm" })}
          to="users"
        >
          <ArrowLeft className="size-4" />
          返回用户目录
        </RouteLink>
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() => setRevision((v) => v + 1)}
        >
          <RefreshCw className="size-4" />
          刷新详情
        </Button>
      </div>

      <ResourceStatus {...state} />

      {data && (
        <>
          <Card glass="regular">
            <CardContent className="flex flex-wrap items-center gap-4 pt-6">
              <Avatar size="lg">
                <AvatarFallback>
                  {data.user.name.slice(0, 1).toUpperCase()}
                </AvatarFallback>
              </Avatar>
              <div className="min-w-0 flex-1 space-y-1">
                <div className="flex flex-wrap items-center gap-2">
                  <h2 className="text-lg font-semibold">{data.user.name}</h2>
                  <Badge variant="secondary">{roles[data.user.role]}</Badge>
                  <Badge
                    variant={
                      data.user.disabled
                        ? "destructive"
                        : data.analytics.summary.online_users
                          ? "default"
                          : "outline"
                    }
                  >
                    {data.user.disabled
                      ? "已停用"
                      : data.analytics.summary.online_users
                        ? "在线"
                        : "离线"}
                  </Badge>
                </div>
                <p className="text-sm text-muted-foreground">
                  {data.user.email}
                </p>
              </div>
              <Button
                type="button"
                variant="outline"
                onClick={() => manage(data.user)}
              >
                管理权限
              </Button>
            </CardContent>
          </Card>

          <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
            <StatCard
              label="30 天登录"
              value={data.analytics.summary.logins_30d}
              note="包含控制台与第三方应用"
              icon={LogIn}
            />
            <StatCard
              label="30 天活跃天数"
              value={data.analytics.days.filter((d) => d.active > 0).length}
              note="按 UTC 自然日去重"
              icon={Activity}
            />
            <StatCard
              label="最近访问应用"
              value={data.analytics.apps.length}
              note="最近 30 天，最多显示 20 项"
              icon={Building2}
            />
            <StatCard
              label="展示的有效会话"
              value={data.sessions.length}
              note="最多展示 50 条，在线按心跳判断"
              icon={UserRound}
            />
          </div>

          <div className="grid gap-5 lg:grid-cols-2">
            <Card>
              <CardHeader>
                <CardTitle>用户资料</CardTitle>
                <CardAction>
                  <Badge variant="outline">用户自述</Badge>
                </CardAction>
              </CardHeader>
              <CardContent>
                <dl className="divide-y divide-border text-sm">
                  {[
                    ["用户 ID", data.user.id],
                    ["组织 / 公司", data.profile.organization],
                    ["部门", data.profile.department],
                    ["职位", data.profile.job_title],
                    ["地区", data.profile.location],
                    ["电话（未验证）", data.profile.phone],
                    [
                      "语言 / 时区",
                      `${data.profile.locale} · ${data.profile.time_zone}`,
                    ],
                    ["注册时间", date(data.user.created_at)],
                    ["最近活跃", date(data.analytics.summary.last_seen)],
                    ["两步验证", data.user.tfa ? "已启用" : "未启用"],
                    ["个人简介", data.profile.bio],
                  ].map(([key, value]) => (
                    <div
                      key={key}
                      className="grid grid-cols-[7.5rem_minmax(0,1fr)] gap-3 py-2.5 first:pt-0 last:pb-0"
                    >
                      <dt className="text-muted-foreground">{key}</dt>
                      <dd className="break-words text-foreground">
                        {value || "未填写"}
                      </dd>
                    </div>
                  ))}
                </dl>
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>内部标签与备注</CardTitle>
                <CardAction>
                  <Badge variant="secondary">仅管理员</Badge>
                </CardAction>
              </CardHeader>
              <CardContent>
                <form
                  className="space-y-4"
                  key={data.annotations.revision}
                  onSubmit={async (event) => {
                    event.preventDefault();
                    if (busy) return;
                    const form = new FormData(event.currentTarget);
                    setBusy(true);
                    setError("");
                    try {
                      await api(
                        `/api/admin/users/${encodeURIComponent(uid)}/annotations`,
                        "PUT",
                        {
                          tags: String(form.get("tags") || "")
                            .split(/[,，]/)
                            .map((s) => s.trim())
                            .filter(Boolean),
                          notes: form.get("notes"),
                          expected_revision: data.annotations.revision,
                        },
                      );
                      setRevision((v) => v + 1);
                    } catch (err) {
                      setError((err as Error).message);
                    } finally {
                      setBusy(false);
                    }
                  }}
                >
                  {error && (
                    <Alert variant="destructive" role="alert">
                      <AlertCircle className="size-4" />
                      <AlertDescription>{error}</AlertDescription>
                    </Alert>
                  )}
                  <InputField
                    id="user-tags"
                    label="标签"
                    name="tags"
                    value={data.annotations.tags.join("，")}
                    limit={600}
                    hint="逗号分隔，最多 12 个，每个最多 48 字节"
                  />
                  <Field>
                    <FieldLabel htmlFor="user-notes">管理员备注</FieldLabel>
                    <Textarea
                      id="user-notes"
                      name="notes"
                      defaultValue={data.annotations.notes}
                      maxLength={2000}
                      rows={5}
                    />
                  </Field>
                  <p className="text-xs text-muted-foreground">
                    标签用于用户分组，不影响账户权限。请勿填写密码、密钥或不必要的敏感信息。
                  </p>
                  <Button type="submit" disabled={busy}>
                    {busy && <Spinner className="size-4" />}
                    保存标签与备注
                  </Button>
                </form>
              </CardContent>
            </Card>
          </div>

          <Trend stats={data.analytics} />
          <Breakdown stats={data.analytics} />

          <Card>
            <CardHeader>
              <CardTitle>当前登录设备</CardTitle>
              <CardAction>
                <span className="text-xs text-muted-foreground">最多 50 条</span>
              </CardAction>
            </CardHeader>
            <CardContent>
              {data.sessions.length ? (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>应用</TableHead>
                      <TableHead>设备</TableHead>
                      <TableHead>IP</TableHead>
                      <TableHead>最后活跃</TableHead>
                      <TableHead>状态</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {data.sessions.map((session) => (
                      <TableRow key={session.id}>
                        <TableCell className="font-medium">
                          {session.app_name}
                        </TableCell>
                        <TableCell
                          className="max-w-xs truncate text-muted-foreground"
                          title={session.agent}
                        >
                          {session.agent || "未知设备"}
                        </TableCell>
                        <TableCell>
                          <code className="rounded bg-muted px-1.5 py-0.5 text-xs">
                            {session.ip}
                          </code>
                        </TableCell>
                        <TableCell className="text-muted-foreground">
                          {date(session.last_seen)}
                        </TableCell>
                        <TableCell>
                          <Badge
                            variant={session.online ? "default" : "secondary"}
                          >
                            {session.online ? "在线" : "离线"}
                          </Badge>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              ) : (
                <p className="py-6 text-center text-sm text-muted-foreground">
                  暂无有效会话
                </p>
              )}
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>最近操作</CardTitle>
              <CardAction>
                <span className="text-xs text-muted-foreground">最多 50 条</span>
              </CardAction>
            </CardHeader>
            <CardContent>
              {data.audits.length ? (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>事件</TableHead>
                      <TableHead>详情</TableHead>
                      <TableHead>来源 IP</TableHead>
                      <TableHead>时间</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {data.audits.map((audit, index) => (
                      <TableRow key={index}>
                        <TableCell>
                          <span title={audit.action} className="font-medium">
                            {actionLabel[audit.action] || audit.action}
                          </span>
                        </TableCell>
                        <TableCell
                          className="max-w-md truncate text-muted-foreground"
                          title={audit.detail}
                        >
                          {audit.detail || "—"}
                        </TableCell>
                        <TableCell>
                          <code className="rounded bg-muted px-1.5 py-0.5 text-xs">
                            {audit.ip}
                          </code>
                        </TableCell>
                        <TableCell className="text-muted-foreground">
                          {date(audit.created_at)}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              ) : (
                <p className="py-6 text-center text-sm text-muted-foreground">
                  暂无操作记录
                </p>
              )}
            </CardContent>
          </Card>
        </>
      )}
    </div>
  );
}

export function AdminInsights({
  api,
  manage,
  directoryOnly = false,
  selected,
  version = 0,
}: {
  api: API;
  manage: (user: Account) => void;
  directoryOnly?: boolean;
  selected?: string;
  version?: number;
}) {
  const [revision, setRevision] = useState(0);
  const [search, setSearch] = useState("");
  const [query, setQuery] = useState("");
  const [role, setRole] = useState("");
  const [status, setStatus] = useState("");
  const [page, setPage] = useState(1);
  const detailRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setRevision((value) => value + 1);
  }, [version]);

  const stats = useResource<Stats>("/api/admin/analytics", api, revision);
  const directory = useResource<Directory>(
    `/api/admin/directory?${new URLSearchParams({ q: query, role, state: status, page: String(page) })}`,
    api,
    revision,
  );

  useEffect(() => {
    const timer = setTimeout(() => {
      setQuery(search);
      setPage(1);
    }, 250);
    return () => clearTimeout(timer);
  }, [search]);

  useEffect(() => {
    if (selected) detailRef.current?.focus();
  }, [selected]);

  if (selected)
    return (
      <div ref={detailRef} tabIndex={-1} className="outline-none">
        <UserDetail
          key={selected}
          uid={selected}
          api={api}
          manage={manage}
          version={version}
        />
      </div>
    );

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="text-sm text-muted-foreground">
          从整体趋势到个人画像，了解每一次身份连接。
        </p>
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={stats.loading || directory.loading}
          onClick={() => setRevision((v) => v + 1)}
        >
          <RefreshCw
            className={cn(
              "size-3.5",
              (stats.loading || directory.loading) && "animate-spin",
            )}
          />
          刷新数据
        </Button>
      </div>

      <ResourceStatus {...stats} />

      {!directoryOnly && stats.data && (
        <>
          <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
            <StatCard
              label="全部用户"
              value={stats.data.summary.total_users}
              note={`近 30 天新增 ${stats.data.summary.new_users_30d} 人`}
              icon={Users}
            />
            <StatCard
              label="当前在线"
              value={stats.data.summary.online_users}
              note="120 秒内有有效心跳的独立用户"
              icon={Activity}
            />
            <StatCard
              label="今日活跃"
              value={stats.data.summary.active_today}
              note={`近 7 天活跃 ${stats.data.summary.active_7d} 人`}
              icon={UserRound}
            />
            <StatCard
              label="30 天活跃"
              value={stats.data.summary.active_30d}
              note={`近 30 天登录 ${stats.data.summary.logins_30d} 次`}
              icon={LogIn}
            />
          </div>
          <Trend stats={stats.data} />
          <Breakdown stats={stats.data} />
        </>
      )}

      <Card>
        <CardHeader>
          <CardTitle>用户目录</CardTitle>
          <CardDescription>查看个人资料、使用趋势、设备与内部标签</CardDescription>
          <CardAction>
            <Badge variant="secondary">
              {directory.data?.total ?? "—"} 位用户
            </Badge>
          </CardAction>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="grid gap-3 md:grid-cols-[minmax(0,1fr)_11rem_11rem]">
            <InputGroup>
              <InputGroupAddon align="inline-start">
                <Search className="size-4 text-muted-foreground" />
              </InputGroupAddon>
              <InputGroupInput
                aria-label="搜索用户资料"
                placeholder="姓名、邮箱、组织、标签"
                value={search}
                onChange={(event) => setSearch(event.target.value)}
              />
            </InputGroup>
            <NativeSelect
              aria-label="筛选用户角色"
              value={role}
              onChange={(event) => {
                setRole(event.target.value);
                setPage(1);
              }}
            >
              <NativeSelectOption value="">全部角色</NativeSelectOption>
              {Object.entries(roles).map(([value, name]) => (
                <NativeSelectOption key={value} value={value}>
                  {name}
                </NativeSelectOption>
              ))}
            </NativeSelect>
            <NativeSelect
              aria-label="筛选用户状态"
              value={status}
              onChange={(event) => {
                setStatus(event.target.value);
                setPage(1);
              }}
            >
              <NativeSelectOption value="">全部状态</NativeSelectOption>
              <NativeSelectOption value="online">当前在线</NativeSelectOption>
              <NativeSelectOption value="enabled">正常账户</NativeSelectOption>
              <NativeSelectOption value="disabled">已停用</NativeSelectOption>
            </NativeSelect>
          </div>

          <ResourceStatus {...directory} />

          {directory.data && (
            <>
              {directory.data.items.length ? (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>用户</TableHead>
                      <TableHead>组织 / 部门</TableHead>
                      <TableHead>角色</TableHead>
                      <TableHead>标签</TableHead>
                      <TableHead>最近活跃</TableHead>
                      <TableHead>状态</TableHead>
                      <TableHead className="text-right">操作</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {directory.data.items.map((item) => (
                      <TableRow key={item.user.id}>
                        <TableCell>
                          <div className="flex items-center gap-2.5">
                            <Avatar size="sm">
                              <AvatarFallback>
                                {item.user.name.slice(0, 1).toUpperCase()}
                              </AvatarFallback>
                            </Avatar>
                            <div className="min-w-0">
                              <div className="truncate font-medium">
                                {item.user.name}
                              </div>
                              <div className="truncate text-xs text-muted-foreground">
                                {item.user.email}
                              </div>
                            </div>
                          </div>
                        </TableCell>
                        <TableCell>
                          <div>{item.organization || "未填写"}</div>
                          {item.department && (
                            <div className="text-xs text-muted-foreground">
                              {item.department}
                            </div>
                          )}
                        </TableCell>
                        <TableCell>{roles[item.user.role]}</TableCell>
                        <TableCell>
                          {item.tags.length ? (
                            <div className="flex flex-wrap gap-1">
                              {item.tags.map((tag) => (
                                <Badge variant="secondary" key={tag}>
                                  {tag}
                                </Badge>
                              ))}
                            </div>
                          ) : (
                            <span className="text-muted-foreground">—</span>
                          )}
                        </TableCell>
                        <TableCell className="text-muted-foreground">
                          {date(item.last_seen)}
                        </TableCell>
                        <TableCell>
                          <Badge
                            variant={
                              item.user.disabled
                                ? "destructive"
                                : item.online
                                  ? "default"
                                  : "outline"
                            }
                          >
                            {item.user.disabled
                              ? "已停用"
                              : item.online
                                ? "在线"
                                : "离线"}
                          </Badge>
                        </TableCell>
                        <TableCell className="text-right">
                          <RouteLink
                            className={buttonVariants({
                              variant: "ghost",
                              size: "sm",
                            })}
                            to={{ userId: item.user.id }}
                            aria-label={`查看${item.user.name}的用户详情`}
                          >
                            用户详情
                            <ChevronRight className="size-3.5" />
                          </RouteLink>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              ) : (
                <p className="py-8 text-center text-sm text-muted-foreground">
                  没有匹配的用户
                </p>
              )}

              <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border pt-4 text-xs text-muted-foreground">
                <span>
                  共 {directory.data.total} 人 · 第 {page} 页
                </span>
                <div className="flex items-center gap-2">
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={page <= 1}
                    onClick={() => setPage((v) => v - 1)}
                  >
                    <ChevronLeft className="size-3.5" />
                    上一页
                  </Button>
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={
                      page * directory.data.page_size >= directory.data.total
                    }
                    onClick={() => setPage((v) => v + 1)}
                  >
                    下一页
                    <ChevronRight className="size-3.5" />
                  </Button>
                </div>
              </div>
            </>
          )}
        </CardContent>
      </Card>

      <p className="px-1 text-xs leading-relaxed text-muted-foreground">
        统计更新时间：{stats.data ? date(stats.data.generated_at) : "—"}。UTC
        自然日；多设备、多应用按用户去重。心跳表示服务访问，不代表停留时长。旧数据根据保留的登录审计及会话回填，不推测缺失历史。
      </p>
    </div>
  );
}
