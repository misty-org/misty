import { accountGlobalKey, createDeviceSettingMap } from "@/shared/lib/deviceSettingMap";
import {
  newThreadTitle,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { CHAT_STATES, type ChatState } from "./chatState";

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

/** A chat nobody has written in, named or tied to anything yet. It is only a tab until its first message. */
export const isEmptyChat = (thread: BuildThread) =>
  !thread.started &&
  thread.title === newThreadTitle &&
  thread.checkoutPath === thread.folderPath &&
  !thread.startedBy &&
  !thread.customTitle &&
  !thread.pinned &&
  !thread.note &&
  !thread.labels?.length &&
  !thread.parentThreadId &&
  !thread.task &&
  !thread.trackerRef;

/** The chat that is open stays in the list, whoever started it, once something was sent in it. */
export const isListed = (thread: BuildThread, view: BuildListView, activeId?: string) =>
  !isEmptyChat(thread) &&
  (view.automations || thread.origin !== "automation" || thread.id === activeId || !!thread.pinned);
