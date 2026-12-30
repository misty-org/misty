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
  "office",
  "automations",
  "tasks",
  "chats",
  "library",
  "search",
  "inbox",
  "hub",
];
const defaultRailOrder = [
  "work",
  "bots",
  "office",
  "automations",
  "browser",
  "files",
  "calendar",
  "tasks",
  "chats",
  "library",
  "search",
  "inbox",
  "hub",
];
const railPins = createDeviceSettingMap<string[]>({
  scope: "shell.rail-pins.v11",
  normalize: (raw) =>
    Array.isArray(raw)
      ? [...new Set(raw.filter((id): id is string => typeof id === "string"))]
      : undefined,
});
const railOrder = createDeviceSettingMap<string[]>({
  scope: "shell.rail-order.v1",
  normalize: (raw) =>
    Array.isArray(raw)
      ? [...new Set(raw.filter((id): id is string => typeof id === "string"))]
      : undefined,
});

/** Pages that came after people had arranged their rail. Each shows by itself until they change the rail. */
const addedPages = [{ id: "office", after: "bots" }];
const railOffered = createDeviceSettingMap<string[]>({
  scope: "shell.rail-offered.v1",
  normalize: (raw) =>
    Array.isArray(raw) ? raw.filter((id): id is string => typeof id === "string") : undefined,
});

function withAddedPages(saved: string[], known: readonly string[] = []): string[] {
  const next = [...saved];
  for (const { id, after } of addedPages) {
    if (next.includes(id) || known.includes(id)) continue;
    const at = next.indexOf(after);
    next.splice(at < 0 ? next.length : at + 1, 0, id);
  }
  return next.length === saved.length ? saved : next;
}

export function useRailPins(owner: string) {
  const pins = railPins.useEntry(owner);
  const offered = railOffered.useEntry(owner);
  const order = railOrder.useEntry(owner);
  return {
    pinned: pins ? withAddedPages(pins, offered) : defaultPins,
    setPinned: (next: string[]) => {
      railPins.set(owner, next);
      railOffered.set(
        owner,
        addedPages.map((page) => page.id),
      );
    },
    order: order ? withAddedPages(order) : defaultRailOrder,
    setOrder: (next: string[]) => railOrder.set(owner, next),
    reset: () => {
      railPins.set(owner, defaultPins);
      railOrder.set(owner, defaultRailOrder);
    },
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
    page === "office" ||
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
  if (/^\/spaces\/[^/]+\/tasks(?:\/|$)/.test(path)) return "workbench";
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
