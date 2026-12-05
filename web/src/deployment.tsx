import { notifySuccess, notifyError } from "./notifications";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  Check,
  DownloadCloud,
  ExternalLink,
  Info,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
} from "lucide-react";
import { Alert, AlertDescription } from "@asukacc/liquid-sc/alert";
import { Badge } from "@asukacc/liquid-sc/badge";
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
import { Field, FieldLabel } from "@asukacc/liquid-sc/field";
import { Input } from "@asukacc/liquid-sc/input";
import { Spinner } from "@asukacc/liquid-sc/spinner";
import { cn } from "@asukacc/liquid-sc/utils";

type API = (path: string, method?: string, data?: unknown) => Promise<any>;
type Image = {
  version: string;
  id: string;
  schema: number;
  health: string;
  runtime?: string;
};
type Release = { version: string; schema: number; sha256: string; size: number };
type Job = {
  id: string;
  status: string;
  stage: string;
  message: string;
  updated_at: number;
  request: { action: string; version: string };
};
type Status = {
  enabled: boolean;
  connected: boolean;
  repository: string;
  platform: string;
  current: Image | null;
  previous: Image | null;
  managed: boolean;
  pending: boolean;
  locked: boolean;
  rollback_allowed: boolean;
  update_available: boolean;
  release: Release | null;
  job: Job | null;
  message: string;
};
type Action = "update" | "rollback" | "recover";

const names: Record<Action, string> = {
  update: "更新版本",
  rollback: "回退版本",
  recover: "恢复部署",
};
const stages = [
  { key: "queued", name: "接收任务" },
  { key: "download", name: "下载校验" },
  { key: "deploy", name: "备份与切换" },
  { key: "health", name: "健康检查" },
  { key: "done", name: "完成" },
];
const ongoing = (job?: Job | null) =>
  !!job && ["queued", "running"].includes(job.status);

export function Deployment({ api, tfa }: { api: API; tfa: boolean }) {
  const [status, setStatus] = useState<Status | null>(null);
  const [disconnected, setDisconnected] = useState(false);
  const [checking, setChecking] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [action, setAction] = useState<Action | null>(null);
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");
  const [allowMigration, setAllowMigration] = useState(false);
  const [accepted, setAccepted] = useState<Job | null>(null);
  const intent = useRef<{
    key: string;
    current: string;
    previous: string;
    release: Release | null;
  } | null>(null);
  const confirmRef = useRef<HTMLHeadingElement>(null);
  const mounted = useRef(true);
  const polling = useRef(false);
  const sessionExpired = useRef(false);

  const refresh = useCallback(async () => {
    if (polling.current) return;
    polling.current = true;
    try {
      const next: Status = await api("/api/admin/deployment");
      if (
        next.previous?.runtime !== "rust" ||
        next.previous.schema !== next.current?.schema
      ) {
        next.previous = null;
        next.rollback_allowed = false;
      }
      if (mounted.current) {
        sessionExpired.current = false;
        setStatus(next);
        setDisconnected(next.enabled && !next.connected);
      }
    } catch (e) {
      if (mounted.current) {
        setDisconnected(true);
        if ((e as { status?: number }).status === 401 && !sessionExpired.current) {
          sessionExpired.current = true;
          notifyError("登录已失效，请刷新页面后重新登录。");
        }
      }
    } finally {
      polling.current = false;
    }
  }, [api]);

  useEffect(() => {
    mounted.current = true;
    void refresh();
    const timer = window.setInterval(() => void refresh(), 4000);
    return () => {
      mounted.current = false;
      window.clearInterval(timer);
    };
  }, [refresh]);

  useEffect(() => {
    if (action) confirmRef.current?.focus();
  }, [action]);

  const job = status?.job || accepted;
  const busy = submitting || ongoing(job) || !!status?.locked;
  const migration =
    !!action &&
    action === "update" &&
    !!intent.current?.release &&
    !!status?.current &&
    intent.current.release.schema > status.current.schema;

  const open = (next: Action) => {
    if (!status?.current) return;
    intent.current = {
      key: crypto.randomUUID(),
      current: status.current.id,
      previous: status.previous?.id || "",
      release: status.release,
    };
    setPassword("");
    setCode("");
    setAllowMigration(false);
    setAction(next);
  };

  const check = async () => {
    setChecking(true);
    try {
      const release: Release = await api("/api/admin/deployment", "POST", { action: "check" });
      if (mounted.current) notifySuccess(`检查完成，最新正式版本为 ${release.version}`);
      await refresh();
    } catch (e) {
      if (mounted.current) notifyError((e as Error).message);
    } finally {
      if (mounted.current) setChecking(false);
    }
  };

  return (
    <div className="flex flex-col gap-5">
      {disconnected && (
        <Alert role="status">
          <AlertTriangle className="size-4" />
          <AlertDescription>
            暂时无法连接服务或部署代理，正在自动重连。更新期间网页可能短暂中断；请先确认任务状态，再决定是否重试。
          </AlertDescription>
        </Alert>
      )}
      {!status && !disconnected && (
        <div
          className="flex items-center gap-2.5 py-10 text-sm text-muted-foreground"
          role="status"
        >
          <Spinner className="size-4" />
          正在读取部署状态…
        </div>
      )}
      {status && (
        <>
          <Card glass="regular" className="auth-hero-surface">
            <CardContent className="flex flex-col gap-4 pt-6 sm:flex-row sm:items-center">
              <div className="flex size-12 shrink-0 items-center justify-center rounded-2xl bg-primary/10 text-primary">
                <DownloadCloud className="size-6" />
              </div>
              <div className="min-w-0 flex-1 space-y-1">
                <div className="text-[11px] font-semibold tracking-wider text-primary uppercase">
                  SYSTEM UPDATES
                </div>
                <h2 className="text-lg font-semibold tracking-tight">
                  让身份服务保持最新
                </h2>
                <p className="text-sm text-muted-foreground">
                  检查正式发布版本，在这里完成更新与兼容回退。
                </p>
              </div>
              <Button
                disabled={!status.connected || checking || busy}
                onClick={() => void check()}
              >
                <RefreshCw
                  className={cn("size-4", checking && "animate-spin")}
                />
                {checking ? "正在检查" : "检查新版本"}
              </Button>
            </CardContent>
          </Card>

          {!status.enabled ? (
            <Card>
              <CardHeader>
                <CardTitle>当前部署尚未接入更新服务</CardTitle>
              </CardHeader>
              <CardContent className="space-y-2 text-sm text-muted-foreground">
                <p>
                  标准 Docker
                  安装已默认启动部署代理。旧版部署需在服务器使用完整新安装包升级一次，升级后即可在网页完成后续更新。
                </p>
                <p>
                  迁移方式见安装包中的{" "}
                  <code className="rounded bg-muted px-1.5 py-0.5 text-xs text-foreground">
                    docs/web-updates.md
                  </code>
                  。直接运行的开发环境不启动服务器部署代理。
                </p>
              </CardContent>
            </Card>
          ) : (
            <>
              {status.message && (
                <Alert role="status">
                  <Info className="size-4" />
                  <AlertDescription>{status.message}</AlertDescription>
                </Alert>
              )}
              <div className="grid gap-4 md:grid-cols-2">
                <Card>
                  <CardHeader>
                    <CardDescription>当前运行版本</CardDescription>
                    <CardTitle className="text-2xl font-semibold tracking-tight">
                      {status.current?.version || "无法读取"}
                    </CardTitle>
                    <CardAction>
                      <Badge
                        variant={
                          status.current?.health === "healthy"
                            ? "default"
                            : "secondary"
                        }
                      >
                        {status.current?.health === "healthy"
                          ? "服务健康"
                          : status.current?.health === "stopped"
                            ? "已停止"
                            : "等待健康确认"}
                      </Badge>
                    </CardAction>
                  </CardHeader>
                  <CardFooter className="text-xs text-muted-foreground">
                    数据库结构 {status.current?.schema ?? "—"} ·{" "}
                    {status.platform || "—"}
                  </CardFooter>
                </Card>

                <Card>
                  <CardHeader>
                    <CardDescription>最新正式发布</CardDescription>
                    <CardTitle className="text-2xl font-semibold tracking-tight">
                      {status.release?.version || "尚未检查"}
                    </CardTitle>
                  </CardHeader>
                  <CardContent className="space-y-2">
                    <p className="text-sm text-muted-foreground">
                      {status.release
                        ? status.release.version === status.current?.version
                          ? "已在使用当前发布版本"
                          : status.update_available
                            ? "有新版本可用"
                            : "当前版本、结构或运行状态不满足更新条件"
                        : "点击检查，获取适用于此服务器的版本"}
                    </p>
                    {status.release && (
                      <p className="text-xs text-muted-foreground">
                        {(status.release.size / 1024 / 1024).toFixed(1)} MB ·
                        数据库结构 {status.release.schema}
                      </p>
                    )}
                  </CardContent>
                  <CardFooter>
                    <Button
                      disabled={!status.update_available || busy || disconnected}
                      onClick={() => open("update")}
                    >
                      <DownloadCloud className="size-4" />
                      准备更新
                    </Button>
                  </CardFooter>
                </Card>
              </div>

              {job && (
                <Card aria-live="polite">
                  <CardHeader>
                    <CardTitle>最近部署任务</CardTitle>
                    <CardDescription>
                      {names[job.request.action as Action] ||
                        job.request.action}
                      {job.request.version ? ` · ${job.request.version}` : ""}
                    </CardDescription>
                    <CardAction>
                      <Badge
                        variant={
                          job.status === "succeeded"
                            ? "default"
                            : ["failed", "interrupted"].includes(job.status)
                              ? "destructive"
                              : "secondary"
                        }
                      >
                        {({
                          queued: "等待执行",
                          running: "进行中",
                          succeeded: "已完成",
                          failed: "未完成",
                          interrupted: "已中断",
                        } as Record<string, string>)[job.status] || job.status}
                      </Badge>
                    </CardAction>
                  </CardHeader>
                  <CardContent className="space-y-4">
                    <ol className="grid gap-2 sm:grid-cols-5">
                      {stages.map((step, index) => {
                        const current =
                          job.stage === "preflight"
                            ? 0
                            : stages.findIndex((s) => s.key === job.stage);
                        const done =
                          job.status === "succeeded" || current > index;
                        const active = current === index && ongoing(job);
                        return (
                          <li
                            key={step.key}
                            className={cn(
                              "flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium",
                              done
                                ? "border-primary/30 bg-primary/10 text-primary"
                                : active
                                  ? "border-primary bg-accent text-foreground"
                                  : "border-border bg-muted/40 text-muted-foreground",
                            )}
                          >
                            <span
                              className={cn(
                                "flex size-5 shrink-0 items-center justify-center rounded-full text-[11px]",
                                done
                                  ? "bg-primary text-primary-foreground"
                                  : active
                                    ? "bg-primary/20 text-primary"
                                    : "bg-muted text-muted-foreground",
                              )}
                            >
                              {done ? <Check className="size-3" /> : index + 1}
                            </span>
                            <span>{step.name}</span>
                          </li>
                        );
                      })}
                    </ol>
                    <p className="text-sm">{job.message}</p>
                    <p className="text-xs text-muted-foreground">
                      任务 {job.id} ·{" "}
                      {new Date(job.updated_at * 1000).toLocaleString("zh-CN")}
                    </p>
                  </CardContent>
                </Card>
              )}

              <Card>
                <CardContent className="flex flex-col gap-4 pt-6 md:flex-row md:items-center">
                  <div className="min-w-0 flex-1 space-y-1.5">
                    <h2 className="text-base font-semibold">兼容回退与恢复</h2>
                    <p className="text-sm text-muted-foreground">
                      {status.previous
                        ? `上一版本：${status.previous.version}，数据库结构 ${status.previous.schema}。`
                        : "还没有上一版本记录。"}
                      回退保留当前数据库，仅切换兼容镜像。跨结构升级后无法回退旧结构。
                    </p>
                    {!status.managed && (
                      <p className="text-sm text-muted-foreground">
                        当前部署可检查正式版本。网页更新和回退需先通过宿主机工具完成托管安装。
                      </p>
                    )}
                    {status.pending && (
                      <p className="text-sm text-destructive">
                        存在中断记录。恢复将按结构保护规则选择镜像；若发布锁仍存在，请先由服务器管理员核实运行进程。
                      </p>
                    )}
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <Button
                      variant="outline"
                      disabled={!status.rollback_allowed || busy || disconnected}
                      onClick={() => open("rollback")}
                    >
                      <RotateCcw className="size-4" />
                      回退上一版本
                    </Button>
                    <Button
                      variant="outline"
                      disabled={!status.pending || busy || disconnected}
                      onClick={() => open("recover")}
                    >
                      <ShieldCheck className="size-4" />
                      恢复中断部署
                    </Button>
                  </div>
                </CardContent>
              </Card>

              {action && (
                <Card glass="thick">
                  <CardHeader>
                    <CardTitle>
                      <h2 ref={confirmRef} tabIndex={-1} className="outline-none">
                        确认{names[action]}
                      </h2>
                    </CardTitle>
                    <CardDescription>
                      {action === "update"
                        ? `将更新到 ${intent.current?.release?.version}，执行前会停服备份。`
                        : action === "rollback"
                          ? `将切换到 ${status.previous?.version}，保留当前数据。`
                          : "按已有恢复记录重新启动兼容镜像，不覆盖数据库。"}
                      请再次验证管理员身份。
                    </CardDescription>
                  </CardHeader>
                  <CardContent>
                    <form
                      className="space-y-4"
                      onSubmit={async (event) => {
                        event.preventDefault();
                        const current = intent.current;
                        if (!current || submitting) return;
                        setSubmitting(true);
                        try {
                          const nextAccepted: Job = await api(
                            "/api/admin/deployment",
                            "POST",
                            {
                              action,
                              version:
                                action === "update"
                                  ? current.release?.version
                                  : "",
                              sha256:
                                action === "update"
                                  ? current.release?.sha256
                                  : "",
                              expected_image: current.current,
                              target_image:
                                action === "rollback" ? current.previous : "",
                              idempotency_key: current.key,
                              allow_schema_upgrade: allowMigration,
                              password,
                              code,
                            },
                          );
                          if (mounted.current) {
                            notifySuccess("部署任务已提交");
                            setAccepted(nextAccepted);
                            setAction(null);
                            await refresh();
                          }
                        } catch (e) {
                          if (mounted.current) notifyError((e as Error).message);
                        } finally {
                          if (mounted.current) {
                            setPassword("");
                            setCode("");
                            setSubmitting(false);
                          }
                        }
                      }}
                    >
                      <Field>
                        <FieldLabel htmlFor="deploy-password">
                          管理员密码
                        </FieldLabel>
                        <Input
                          id="deploy-password"
                          type="password"
                          autoComplete="current-password"
                          required
                          value={password}
                          onChange={(e) => setPassword(e.target.value)}
                          maxLength={72}
                        />
                      </Field>
                      {tfa && (
                        <Field>
                          <FieldLabel htmlFor="deploy-code">
                            两步验证码或备用码
                          </FieldLabel>
                          <Input
                            id="deploy-code"
                            autoComplete="one-time-code"
                            required
                            maxLength={20}
                            value={code}
                            onChange={(e) => setCode(e.target.value)}
                          />
                        </Field>
                      )}
                      {migration && (
                        <label className="flex cursor-pointer items-start gap-2.5 rounded-xl border border-border bg-muted/40 p-3 text-sm">
                          <Checkbox
                            required
                            checked={allowMigration}
                            onCheckedChange={(checked) =>
                              setAllowMigration(checked === true)
                            }
                            className="mt-0.5"
                          />
                          <span>
                            我确认此次升级会迁移数据库，升级后不能回退旧结构镜像。
                          </span>
                        </label>
                      )}
                      <div className="flex flex-wrap gap-2">
                        <Button
                          type="submit"
                          disabled={
                            submitting ||
                            busy ||
                            disconnected ||
                            (migration && !allowMigration)
                          }
                        >
                          {submitting && <Spinner className="size-4" />}
                          确认{names[action]}
                        </Button>
                        <Button
                          type="button"
                          variant="outline"
                          disabled={submitting}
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
                  </CardContent>
                </Card>
              )}

              <div className="flex flex-wrap items-center justify-between gap-2 px-1 text-xs text-muted-foreground">
                <span>更新源：{status.repository}</span>
                <div className="flex items-center gap-2">
                  {/^[a-zA-Z0-9_.-]+\/[a-zA-Z0-9_.-]+$/.test(
                    status.repository,
                  ) && (
                    <a
                      className={buttonVariants({
                        variant: "ghost",
                        size: "sm",
                      })}
                      href={`https://github.com/${status.repository}/releases`}
                      target="_blank"
                      rel="noreferrer"
                    >
                      查看发布记录
                      <ExternalLink className="size-3.5" />
                    </a>
                  )}
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    disabled={submitting}
                    onClick={() => void refresh()}
                  >
                    刷新部署状态
                  </Button>
                </div>
              </div>
            </>
          )}
        </>
      )}
    </div>
  );
}
