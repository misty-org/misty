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

const defaultPins = ["work", "tasks", "calendar", "memory", "hub", "chats", "library"];
const pinSetting = (scope: string) =>
  createDeviceSettingMap<string[]>({
    scope,
    normalize: (raw) =>
      Array.isArray(raw)
        ? [...new Set(raw.filter((id): id is string => typeof id === "string"))]
        : undefined,
  });
const railPins = pinSetting("shell.rail-pins.v7");
const pinsBeforeCalendarAndMemory = pinSetting("shell.rail-pins.v6");

function withCalendarAndMemory(saved: readonly string[]): string[] {
  const without = saved.filter((id) => id !== "calendar" && id !== "memory");
  const tasksIndex = without.indexOf("tasks");
  if (tasksIndex >= 0) {
    return [
      ...without.slice(0, tasksIndex + 1),
      "calendar",
      "memory",
      ...without.slice(tasksIndex + 1),
    ];
  }
  return [...without, "calendar", "memory"];
}

export function useRailPins(owner: string) {
  const current = railPins.useEntry(owner);
  const beforeCalendarAndMemory = pinsBeforeCalendarAndMemory.useEntry(owner);
  return {
    pinned:
      current ??
      (beforeCalendarAndMemory ? withCalendarAndMemory(beforeCalendarAndMemory) : defaultPins),
    setPinned: (next: string[]) => railPins.set(owner, next),
  };
}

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

export function isLibraryRoute(route: string): boolean {
  const path = route.split(/[?#]/)[0]!;
  return /^\/spaces\/[^/]+\/(?:artifacts|docs|slides|sheets|canvas|whiteboard)(?:\/|$)/.test(path);
}

export function dedicatedMode(route: string): ShellMode | null {
  const page = desktopPageFromRoute(route);
  if (
    page === "workbench" ||
    page === "skills" ||
    page === "agent-tasks" ||
    page === "calendar" ||
    page === "memory" ||
    page === "hub" ||
    page === "mobile"
  )
    return "workbench";
  const [path = "", rawQuery = ""] = route.split(/[?#]/);
  const query = new URLSearchParams(rawQuery);
  if (query.get("work") === "1" || query.has("thread")) return "workbench";
  if (
    path === "/chats" ||
    path.startsWith("/chats/") ||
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
