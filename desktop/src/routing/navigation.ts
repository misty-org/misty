import type { AppTab } from "@/shell";
import { routes } from "@/shell";

const deepLinkPrefixes = [
  routes.invite,
  routes.spaces,
  routes.build,
  routes.tasks,
  routes.chats,
  routes.library,
  routes.bots,
  routes.office,
  routes.automations,
  routes.calendar,
  routes.hub,
  routes.settings,
  routes.signIn,
  routes.register,
];

export function desktopRouteIdFromPath(pathname: string): AppTab {
  if (pathname.startsWith(routes.spaces)) return "spaces";
  if (pathname.startsWith(routes.settings)) return "settings";
  return "agents";
}

export function isDeepLinkRouteAllowed(route: string): boolean {
  return deepLinkPrefixes.some((prefix) => route === prefix || route.startsWith(`${prefix}/`));
}

export function resolveAuthDeepLinkRoute(): string {
  return routes.build;
}
