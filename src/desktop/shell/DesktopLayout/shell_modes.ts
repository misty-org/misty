import { agentDraftRoute } from "@/shared/lib/agent_draft_route";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import {
  desktopPageFromRoute,
  useProfileWindowStore,
  type DesktopPage,
} from "@/features/app-windows";
import { useAgentAccountId } from "@/features/agents";

// Keep the persisted key when changing the name people see in the shell.
export const modeLabels = { workbench: "Studio", terminal: "Shell", humans: "Chat" };
export type ShellMode = keyof typeof modeLabels;
export function isMode(value: unknown): value is ShellMode {
  return value === "terminal" || value === "workbench" || value === "humans";
}

export function navigationKey(
  account: string,
  profile: string,
  windowId: string,
  spaceId: string | null,
) {
  return JSON.stringify([account, profile, windowId, spaceId]);
}

export function useNavigationOwner() {
  const account = useAgentAccountId();
  const { profile, windowId } = useProfileWindowStore();
  return { account, profile: profile.id, windowId };
}

interface ModeChoice {
  mode: ShellMode;
  previous?: ShellMode;
  views: Partial<Record<ShellMode, string>>;
}

export function readModeChoice(raw: unknown): ModeChoice | undefined {
  const value = raw as Partial<ModeChoice> | null;
  if (!isMode(value?.mode)) return undefined;
  const views: ModeChoice["views"] = {};
  for (const key of Object.keys(modeLabels)) {
    if (!isMode(key)) continue;
    const id = value.views?.[key];
    if (typeof id === "string" && id.length <= 160) views[key] = id;
  }
  return { mode: value.mode, previous: isMode(value.previous) ? value.previous : undefined, views };
}

export const modeChoices = createDeviceSettingMap<ModeChoice>({
  scope: "shell.space-modes.v1",
  normalize: readModeChoice,
});

export const defaultPins = ["studio", "chats", "shell", "projects", "library", "activity"];
export const railPins = createDeviceSettingMap<string[]>({
  scope: "shell.rail-pins.v1",
  normalize: (raw) =>
    Array.isArray(raw)
      ? [...new Set(raw.filter((id): id is string => typeof id === "string"))]
      : undefined,
});

export function localPagePath(spaceId: string | null, page: DesktopPage) {
  return spaceId ? `/spaces/${encodeURIComponent(spaceId)}/${page}` : `/home/${page}`;
}

export function dedicatedMode(route: string): ShellMode | null {
  if (agentDraftRoute(route)) return "workbench";
  const page = desktopPageFromRoute(route);
  if (page === "agent-threads") return "workbench";
  if (page === "plugins" || page === "skills" || page === "automations" || page === "agent-tasks")
    return "workbench";
  if (page === "terminal" || page === "workbench") return page;
  const path = route.split(/[?#]/)[0]!;
  if (/^\/spaces\/[^/]+\/social\/misty$/.test(path) && new URLSearchParams(route.split("?")[1]).get("team")==="1") return "humans";
  if (/^\/(?:home\/agents|spaces\/[^/]+\/(?:hub|agents|ai))(?:\/|$)/.test(path)) return "workbench";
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
