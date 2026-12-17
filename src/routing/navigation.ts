import { libraryShareId } from "@/shared/lib/library_share_route";
import { agentDraftRoute } from "@/shared/lib/agent_draft_route";
import type { AppTab } from "@/shell";
import { routes } from "@/shell";

const deepLinkPrefixes = [
  routes.invite,
  routes.agents,
  routes.spaces,
  routes.settings,
  routes.signIn,
  routes.register,
];

export function desktopRouteIdFromPath(pathname: string): AppTab {
  if (pathname.startsWith(routes.agents)) return "agents";
  if (pathname.startsWith(routes.spaces)) return "spaces";
  if (pathname.startsWith(routes.settings)) return "settings";
  return "agents";
}

export function isDeepLinkRouteAllowed(route: string): boolean {
  if (agentDraftRoute(route)?.id || libraryShareId(route)) return true;
  return deepLinkPrefixes.some((prefix) => route === prefix || route.startsWith(`${prefix}/`));
}

export function resolveAuthDeepLinkRoute(): string {
  return routes.agents;
}
