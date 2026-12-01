import { useSyncExternalStore, type ComponentProps } from "react";

const paths = {
  login: "/",
  forgot: "/forgot-password",
  reset: "/reset-password",
  appeal: "/account-appeal",
  completion: "/oauth/complete",
  overview: "/overview",
  sessions: "/sessions",
  security: "/security",
  profile: "/profile",
  applications: "/applications",
  keys: "/keys",
  analytics: "/admin/analytics",
  users: "/admin/users",
  oauth: "/admin/oauth",
  mail: "/admin/mail",
  appeals: "/admin/appeals",
  deployment: "/admin/deployment",
  audit: "/audit",
  docs: "/docs",
} as const;

type Route = keyof typeof paths;
type AuthPage = "login" | "forgot" | "reset" | "appeal" | "completion";
export type Page = Exclude<Route, AuthPage>;
const byPath = new Map<string, Route>(Object.entries(paths).map(([key, path]) => [path, key as Route]));

export function userIdForPath(path: string) {
  return /^\/admin\/users\/([\w-]{22})$/.exec(path)?.[1];
}

export function pageForPath(path: string) {
  return byPath.get(path) ?? (userIdForPath(path) ? "users" : undefined);
}

type Target = Route | { userId: string };
function pathFor(target: Target) {
  return typeof target === "string" ? paths[target] : paths.users + "/" + encodeURIComponent(target.userId);
}

export function navigate(target: Target, replace = false, returnTo?: string) {
  const path = pathFor(target);
  if (!replace && location.pathname === path) return;
  const state = returnTo ? { returnTo } : null;
  if (replace) history.replaceState(state, "", path);
  else history.pushState(state, "", path);
  window.dispatchEvent(new CustomEvent("routechange", { detail: { replace } }));
}

function subscribe(change: () => void) {
  window.addEventListener("popstate", change);
  window.addEventListener("routechange", change);
  return () => {
    window.removeEventListener("popstate", change);
    window.removeEventListener("routechange", change);
  };
}

export function usePath() {
  return useSyncExternalStore(subscribe, () => location.pathname);
}

export function RouteLink({ to, onClick, ...props }: ComponentProps<"a"> & { to: Target }) {
  return <a {...props} href={pathFor(to)} onClick={event => {
    onClick?.(event);
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey ||
        event.shiftKey || event.altKey || props.target === "_blank") return;
    event.preventDefault();
    navigate(to);
  }} />;
}
