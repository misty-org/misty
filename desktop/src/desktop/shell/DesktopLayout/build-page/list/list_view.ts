import { accountGlobalKey, createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { CHAT_STATES, type ChatState } from "./chat_state";

export type BuildListView = {
  group: "folder" | "state";
  /** Chats an automation started are left out until the person asks for them. */
  automations: boolean;
  /** The groups by state that are folded away. */
  folded: ChatState[];
};

const start: BuildListView = { group: "folder", automations: false, folded: ["archived"] };

const views = createDeviceSettingMap<BuildListView>({
  scope: "shell.build-list-view.v1",
  keyOf: accountGlobalKey,
  normalize(raw) {
    const view = raw as Partial<BuildListView> | null;
    if (!view || typeof view !== "object") return undefined;
    return {
      group: view.group === "state" ? "state" : "folder",
      automations: view.automations === true,
      folded: Array.isArray(view.folded)
        ? CHAT_STATES.filter((state) => view.folded!.includes(state))
        : start.folded,
    };
  },
});

export const useBuildListView = (scope: string): BuildListView => views.useEntry(scope) ?? start;

export const changeBuildListView = (scope: string, change: Partial<BuildListView>) =>
  views.set(scope, (current = start) => ({ ...current, ...change }));

export const toggleStateGroup = (scope: string, state: ChatState) =>
  views.set(scope, (current = start) => ({
    ...current,
    folded: current.folded.includes(state)
      ? current.folded.filter((item) => item !== state)
      : [...current.folded, state],
  }));

/** The chat that is open stays in the list, whoever started it. */
export const isListed = (thread: BuildThread, view: BuildListView, activeId?: string) =>
  view.automations || thread.origin !== "automation" || thread.id === activeId || !!thread.pinned;
