import { notifySuccess, notifyError } from "./notifications";
import { useEffect, useState } from "react";
import { Plus, Save, ShieldCheck, Trash2 } from "lucide-react";
import { Button } from "@asukacc/liquid-sc/button";
import { Input } from "@asukacc/liquid-sc/input";

type Rule = { permission: string; roles: string[] };
type Policy = { revision: number; custom_roles: string[]; rules: Rule[] };
type Props = {
  appID: string;
  api: (path: string, method?: string, data?: unknown) => Promise<any>;
};
const roles = { admin: "管理员", developer: "开发者", user: "普通用户" };

export function ApplicationPermissions(props: Props) {
  const [open, setOpen] = useState(false);
  return (
    <div className="space-y-3">
      <Button
        type="button"
        variant="outline"
        size="sm"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <ShieldCheck />
        业务权限
      </Button>
      {open && <PermissionEditor key={props.appID} {...props} />}
    </div>
  );
}

function PermissionEditor({ appID, api }: Props) {
  const path = `/api/applications/${encodeURIComponent(appID)}/permissions`;
  const [revision, setRevision] = useState<number | null>(null);
  const [rules, setRules] = useState<Rule[]>([]);
  const [customRoles, setCustomRoles] = useState<string[]>([]);
  const [savedRoles, setSavedRoles] = useState<string[]>([]);
  const [newRole, setNewRole] = useState("");
  const [busy, setBusy] = useState(false);
  const [retryNeeded, setRetryNeeded] = useState(false);
  const [reload, setReload] = useState(0);
  useEffect(() => {
    let active = true;
    setRevision(null);
    setRetryNeeded(false);
    api(path)
      .then((policy: Policy) => {
        if (active) {
          setRules(policy.rules);
          setRevision(policy.revision);
          setCustomRoles(policy.custom_roles);
          setSavedRoles(policy.custom_roles);
        }
      })
      .catch((e) => {
        if (active) {
          setRetryNeeded(true);
          notifyError(e.message);
        }
      });
    return () => {
      active = false;
    };
  }, [api, path, reload]);

  function edit(next: Rule[]) {
    setRules(next);
    setRetryNeeded(false);
  }
  function update(index: number, patch: Partial<Rule>) {
    edit(rules.map((rule, i) => (i === index ? { ...rule, ...patch } : rule)));
  }
  return (
    <>
      <form
        className="space-y-3"
        onSubmit={async (event) => {
          event.preventDefault();
          if (revision === null || busy) return;
          setBusy(true);
          setRetryNeeded(false);
          try {
            const policy: Policy = await api(path, "PUT", {
              expected_revision: revision,
              custom_roles: customRoles,
              rules,
            });
            setRevision(policy.revision);
            setSavedRoles(policy.custom_roles);
            setRules(policy.rules);
            notifySuccess("业务权限已保存");
          } catch (e) {
            setRetryNeeded(true);
            notifyError((e as Error).message);
          } finally {
            setBusy(false);
          }
        }}
      >
        {retryNeeded && (
          <div>
            <Button
              type="button"
              size="sm"
              variant="link"
              onClick={() => setReload((n) => n + 1)}
            >
              重新加载已保存规则
            </Button>
          </div>
        )}
        {revision === null && !retryNeeded && <p role="status">正在加载权限…</p>}
        {revision !== null && (
          <fieldset disabled={busy} className="space-y-3">
            <h3 className="font-medium">应用角色</h3>
            <div className="flex gap-2">
              <Input
                aria-label="新角色标识"
                value={newRole}
                placeholder="例如 reviewer"
                onChange={(e) => setNewRole(e.target.value)}
              />
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => {
                  const name = newRole.trim();
                  if (
                    !/^[a-z][a-z0-9._-]{0,63}$/.test(name) ||
                    Object.hasOwn(roles, name) ||
                    customRoles.includes(name) ||
                    customRoles.length >= 64
                  ) {
                    notifyError(
                      "请输入唯一的角色标识，以小写字母开头，最多 64 字符；每个应用最多 64 个自定义角色。",
                    );
                    return;
                  }
                  setCustomRoles([...customRoles, name]);
                  setNewRole("");
                  setRetryNeeded(false);
                }}
              >
                添加角色
              </Button>
            </div>
            {customRoles.map((role) => (
              <div
                key={role}
                className="flex items-center justify-between gap-2"
              >
                <code>{role}</code>
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  aria-label={`删除角色 ${role}`}
                  onClick={() => {
                    setCustomRoles(customRoles.filter((r) => r !== role));
                    edit(
                      rules.map((rule) => ({
                        ...rule,
                        roles: rule.roles.filter((r) => r !== role),
                      })),
                    );
                  }}
                >
                  <Trash2 />
                </Button>
              </div>
            ))}
            {savedRoles.some((r) => !customRoles.includes(r)) && (
              <p className="text-sm">保存后，该角色的用户授权也会撤销。</p>
            )}
            <h3 className="font-medium">权限规则</h3>
            <p className="text-sm text-muted-foreground">
              平台管理员自动拥有本应用已定义的所有权限。勾选其他角色后，其成员可执行对应操作。
            </p>
            {rules.map((rule, index) => (
              <fieldset key={index} className="space-y-2 border-b pb-3">
                <legend className="sr-only">权限规则 {index + 1}</legend>
                <div className="flex items-center gap-2">
                  <Input
                    aria-label="权限标识"
                    placeholder="orders.approve"
                    value={rule.permission}
                    required
                    maxLength={64}
                    pattern="[a-z][a-z0-9._\x2D]*"
                    title="以小写字母开头，可用小写字母、数字、点、下划线和短横线"
                    onChange={(e) =>
                      update(index, { permission: e.target.value })
                    }
                  />
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-label="删除规则"
                    title="删除规则"
                    onClick={() => edit(rules.filter((_, i) => i !== index))}
                  >
                    <Trash2 />
                  </Button>
                </div>
                <div className="flex flex-wrap gap-3">
                  {[
                    ["developer", "所有平台开发者"],
                    ["user", "所有平台普通用户"],
                    ...customRoles.map((r) => [r, r]),
                  ].map(([role, label]) => (
                    <label
                      key={role}
                      className="flex items-center gap-1.5 text-sm"
                    >
                      <input
                        type="checkbox"
                        checked={rule.roles.includes(role)}
                        onChange={(e) =>
                          update(index, {
                            roles: e.target.checked
                              ? [...rule.roles, role]
                              : rule.roles.filter((r) => r !== role),
                          })
                        }
                      />
                      {label}
                    </label>
                  ))}
                </div>
              </fieldset>
            ))}
            <div className="flex flex-wrap gap-2">
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={rules.length >= 128}
                onClick={() => edit([...rules, { permission: "", roles: [] }])}
              >
                <Plus />
                添加权限
              </Button>
              <Button type="submit" size="sm">
                <Save />
                {busy ? "正在保存…" : "保存权限"}
              </Button>
            </div>
          </fieldset>
        )}
      </form>
      {revision !== null && (
        <MemberEditor
          key={revision}
          appID={appID}
          api={api}
          customRoles={savedRoles}
          policyRevision={revision}
          reloadPolicy={() => setReload((n) => n + 1)}
        />
      )}
    </>
  );
}

type Person = { id: string; name: string; email: string };
type Grants = {
  roles: string[];
  revision: number;
  policy_revision: number;
  platform_role: string;
  permissions: string[];
};

function MemberEditor({
  appID,
  api,
  customRoles,
  policyRevision,
  reloadPolicy,
}: Props & {
  customRoles: string[];
  policyRevision: number;
  reloadPolicy: () => void;
}) {
  const [query, setQuery] = useState("");
  const [people, setPeople] = useState<Person[]>([]);
  const [page, setPage] = useState(1);
  const [more, setMore] = useState(false);
  const [person, setPerson] = useState<Person | null>(null);
  const [grants, setGrants] = useState<Grants | null>(null);
  const [selected, setSelected] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [retryNeeded, setRetryNeeded] = useState(false);
  const path = person
    ? `/api/applications/${appID}/members/${encodeURIComponent(person.id)}/roles`
    : "";
  useEffect(() => {
    let active = true;
    if (person) return;
    const searching = Boolean(query.trim());
    const timer = setTimeout(() => {
      const url = searching
        ? "/api/admin/directory?q=" +
          encodeURIComponent(query.trim()) +
          "&page=" +
          page
        : `/api/applications/${appID}/members?page=${page}`;
      api(url)
        .then((result) => {
          if (active) {
            setPeople(
              searching
                ? result.items.map((row: { user: Person }) => row.user)
                : result.items,
            );
            setMore(searching ? page * 25 < result.total : result.has_more);
            setMessage(
              result.items.length
                ? ""
                : searching
                  ? "未找到匹配的用户"
                  : "暂无已分配自定义角色的用户。搜索账户以添加授权。",
            );
          }
        })
        .catch((e) => {
          if (active) {
            setRetryNeeded(true);
            notifyError(e.message);
          }
        });
    }, 200);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [api, appID, query, person, page]);
  useEffect(() => {
    let active = true;
    if (path)
      api(path)
        .then((data: Grants) => {
          if (active) {
            setGrants(data);
            setSelected(data.roles);
          }
        })
        .catch((e) => {
          if (active) {
            setRetryNeeded(true);
            notifyError(e.message);
          }
        });
    return () => {
      active = false;
    };
  }, [api, path]);
  return (
    <fieldset disabled={busy} className="mt-4 space-y-2 border-t pt-3">
      <legend className="font-medium">用户角色授权</legend>
      <Input
        aria-label="搜索授权用户"
        placeholder="按姓名或邮箱搜索用户"
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setPage(1);
          setMore(false);
          setPeople([]);
          setPerson(null);
          setGrants(null);
          setRetryNeeded(false);
          setMessage("");
        }}
      />
      {people.map((p) => (
        <Button
          key={p.id}
          type="button"
          size="sm"
          variant="outline"
          onClick={() => {
            setPerson(p);
            setPeople([]);
            setMessage("");
            setRetryNeeded(false);
          }}
        >
          {p.name} · {p.email}
        </Button>
      ))}
      {!person && (page > 1 || more) && (
        <div className="flex gap-2">
          <Button
            size="sm"
            variant="ghost"
            disabled={page <= 1}
            onClick={() => setPage(page - 1)}
          >
            上一页
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={!more}
            onClick={() => setPage(page + 1)}
          >
            下一页
          </Button>
        </div>
      )}
      {person && (
        <div className="text-sm">
          {person.name} · {person.email}
          <Button
            size="sm"
            variant="link"
            onClick={() => {
              setQuery("");
              setPerson(null);
              setGrants(null);
              setPage(1);
              setMessage("");
              setRetryNeeded(false);
            }}
          >
            返回授权用户列表
          </Button>
        </div>
      )}
      {person && !grants && !retryNeeded && <p role="status">正在加载用户授权…</p>}
      {grants && (
        <>
          <p className="text-sm">
            平台角色：{roles[grants.platform_role as keyof typeof roles]}
            。当前有效权限：{grants.permissions.join("、") || "无"}
          </p>
          {customRoles.map((role) => (
            <label
              key={role}
              className="mr-3 inline-flex items-center gap-1 text-sm"
            >
              <input
                type="checkbox"
                checked={selected.includes(role)}
                onChange={(e) => {
                  setSelected(
                    e.target.checked
                      ? [...selected, role]
                      : selected.filter((r) => r !== role),
                  );
                  setMessage("");
                }}
              />
              {role}
            </label>
          ))}
          {grants.policy_revision !== policyRevision ? (
            <Button type="button" size="sm" onClick={reloadPolicy}>
              重新加载权限规则
            </Button>
          ) : (
            <Button
              type="button"
              size="sm"
              onClick={async () => {
                setBusy(true);
                setRetryNeeded(false);
                setMessage("");
                try {
                  const result: Grants = await api(path, "PUT", {
                    expected_revision: grants.revision,
                    policy_revision: policyRevision,
                    roles: selected,
                  });
                  setGrants(result);
                  setSelected(result.roles);
                  notifySuccess("用户角色已保存");
                } catch (e) {
                  setRetryNeeded(true);
                  notifyError((e as Error).message);
                } finally {
                  setBusy(false);
                }
              }}
            >
              保存用户角色
            </Button>
          )}
        </>
      )}
      {retryNeeded && (
        <div>
          <Button size="sm" variant="link" onClick={reloadPolicy}>
            重新加载
          </Button>
        </div>
      )}
      {message && <p role="status">{message}</p>}
    </fieldset>
  );
}
