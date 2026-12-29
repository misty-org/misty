import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import {
  desktopPageFromRoute,
  isLibraryPath,
  useProfileWindowStore,
  type DesktopPage,
} from "@/features/app-windows";
import { useAgentAccountId } from "@/features/agents";

export const modeLabels = { workbench: "Build", humans: "Social" };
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

const defaultPins = [
  "work",
  "bots",
  "automations",
  "tasks",
  "chats",
  "library",
  "browser",
  "files",
  "calendar",
];
/** The page that joined the rail with the two groups. */
const groupPins = ["calendar"];
/** The pages that came back after it. */
const newPins = ["browser", "files"];
/** The pages that left Build and a Bot's settings for a place of their own. */
const botPins = ["bots", "automations"];
const pinSetting = (scope: string) =>
  createDeviceSettingMap<string[]>({
    scope,
    normalize: (raw) =>
      Array.isArray(raw)
        ? [...new Set(raw.filter((id): id is string => typeof id === "string"))]
        : undefined,
  });
const railPins = pinSetting("shell.rail-pins.v10");
const pinsBeforeBots = pinSetting("shell.rail-pins.v9");
const pinsBeforeBrowser = pinSetting("shell.rail-pins.v8");
const pinsBeforeGroups = pinSetting("shell.rail-pins.v7");
const oldestPins = pinSetting("shell.rail-pins.v6");

export function useRailPins(owner: string) {
  const current = railPins.useEntry(owner);
  const beforeBots = pinsBeforeBots.useEntry(owner);
  const beforeBrowser = pinsBeforeBrowser.useEntry(owner);
  const beforeGroups = pinsBeforeGroups.useEntry(owner);
  const oldest = oldestPins.useEntry(owner);
  const ungrouped = beforeGroups ?? oldest;
  const older = beforeBrowser ?? (ungrouped ? [...ungrouped, ...groupPins] : undefined);
  const known = beforeBots ?? (older ? [...older, ...newPins] : undefined);
  return {
    // The rail keeps its own order, so what a person had pinned only gains the new pages.
    pinned: current ?? (known ? [...new Set([...known, ...botPins])] : defaultPins),
    setPinned: (next: string[]) => railPins.set(owner, next),
  };
}

export function globalPagePath(page: DesktopPage) {
  if (page === "workbench") return "/build";
  if (page === "agent-tasks") return "/tasks";
  return `/${page}`;
}

export function dedicatedMode(route: string): ShellMode | null {
  const page = desktopPageFromRoute(route);
  if (
    page === "workbench" ||
    page === "bots" ||
    page === "automations" ||
    page === "skills" ||
    page === "agent-tasks" ||
    page === "calendar" ||
    page === "hub" ||
    page === "browser" ||
    page === "files" ||
    page === "mobile"
  )
    return "workbench";
  const [path = "", rawQuery = ""] = route.split(/[?#]/);
  if (
    path === "/chats" ||
    path.startsWith("/chats/") ||
    path === "/library" ||
    path.startsWith("/library/") ||
    isLibraryPath(path) ||
    /^\/spaces\/[^/]+\/(?:social|chat|voice)(?:\/|$)/.test(path)
  )
    return "humans";
  if (/^\/spaces\/[^/]+\/(?:hub|agents|ai|tasks)(?:\/|$)/.test(path)) return "workbench";
  const query = new URLSearchParams(rawQuery);
  if (query.get("work") === "1" || query.has("thread")) return "workbench";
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
