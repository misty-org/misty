import { agentDraftRoute } from "@/shared/lib/agent_draft_route";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import {
  desktopPageFromRoute,
  useProfileWindowStore,
  type DesktopPage,
} from "@/features/app-windows";
import { useAgentAccountId } from "@/features/agents";

export const modeLabels = { workbench: "Work", humans: "Chats" };
export type ShellMode = keyof typeof modeLabels;

export function navigationKey(
  account: string,
  profile: string,
  windowId: string,
  spaceId: string | null,
) {
  return JSON.stringify([account, profile, windowId, spaceId]);
}

export function globalScopeKey(account: string, profile: string, windowId: string) {
  return navigationKey(account, profile, windowId, "global");
}

export function useNavigationOwner() {
  const account = useAgentAccountId();
  const { profile, windowId } = useProfileWindowStore();
  return { account, profile: profile.id, windowId };
}

export const defaultPins = ["work", "browser", "tasks", "hub", "chats", "library"];
export const railPins = createDeviceSettingMap<string[]>({
  scope: "shell.rail-pins.v4",
  normalize: (raw) =>
    Array.isArray(raw)
      ? [...new Set(raw.filter((id): id is string => typeof id === "string"))]
      : undefined,
});

export type SocialSection = "chats" | "library";
export const lastSocialSection = createDeviceSettingMap<SocialSection>({
  scope: "shell.space-social-section.v1",
  normalize: (raw) => (raw === "chats" || raw === "library" ? raw : undefined),
});

export function socialSectionKey(account: string, profile: string, spaceId: string | null) {
  return JSON.stringify([account, profile, spaceId ?? "default"]);
}

export function globalPagePath(page: DesktopPage) {
  if (page === "workbench") return "/work";
  if (page === "agent-tasks") return "/tasks";
  return `/${page}`;
}

export function localPagePath(spaceId: string | null, page: DesktopPage) {
  return spaceId ? `/spaces/${encodeURIComponent(spaceId)}/${page}` : globalPagePath(page);
}

export function isLibraryRoute(route: string): boolean {
  const path = route.split(/[?#]/)[0]!;
  return (
    path === "/library" ||
    /^\/spaces\/[^/]+\/(?:artifacts|docs|slides|sheets|canvas|whiteboard)(?:\/|$)/.test(path)
  );
}

export function isChatRoute(route: string): boolean {
  const [path = "", rawQuery = ""] = route.split(/[?#]/);
  const query = new URLSearchParams(rawQuery);
  if (query.get("work") === "1" || query.has("thread")) return false;
  return (
    path === "/chats" ||
    path.startsWith("/chats/") ||
    /^\/spaces\/[^/]+\/(?:social|chat|voice)(?:\/|$)/.test(path)
  );
}

export function dedicatedMode(route: string): ShellMode | null {
  if (agentDraftRoute(route)) return "workbench";
  const page = desktopPageFromRoute(route);
  if (
    page === "workbench" ||
    page === "agent-threads" ||
    page === "plugins" ||
    page === "skills" ||
    page === "automations" ||
    page === "agent-tasks" ||
    page === "hub" ||
    page === "browser" ||
    page === "mobile"
  )
    return "workbench";
  const [path = "", rawQuery = ""] = route.split(/[?#]/);
  const query = new URLSearchParams(rawQuery);
  if (query.get("work") === "1" || query.has("thread")) return "workbench";
  if (
    path === "/chats" ||
    path.startsWith("/chats/") ||
    path === "/library" ||
    /^\/spaces\/[^/]+\/(?:social|chat|voice|artifacts|docs|slides|sheets|canvas|whiteboard)(?:\/|$)/.test(
      path,
    )
  )
    return "humans";
  if (/^\/spaces\/[^/]+\/(?:hub|agents|ai|tasks)(?:\/|$)/.test(path)) return "workbench";
  return null;
}

export const statusBarHidden = createDeviceSettingMap<boolean>({
  scope: "shell.hidden-status-bar.v1",
  normalize: (value) => (typeof value === "boolean" ? value : undefined),
});

export function useStatusBarVisibility() {
  const { account, profile } = useNavigationOwner();
  const owner = JSON.stringify([account, profile]);
  const hidden = statusBarHidden.useEntry(owner) ?? false;
  return {
    visible: !hidden,
    setVisible: (visible: boolean) => statusBarHidden.set(owner, !visible),
  };
}
