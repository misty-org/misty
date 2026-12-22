// T3 Code ClientSettings at 3230a8a3. MIT © 2026 T3 Tools Inc.
// Only presentation and interaction defaults live on this device.
import { useMemo } from "react";
import type { ComposerSendShortcut, FollowUpBehavior } from "@misty/ui";
import { useDevicePreferences } from "./device-preferences/store";

export type ToolCallVisibility = "showAll" | "hideSuccessful" | "hideAll" | "zen";
export type ScreenReaderAnnouncements = "status" | "messages" | "everything";
export type SideThreadOpenTarget = "panel" | "main";
interface ChatOptions {
  workLayout: "chat";
  compactionModel: "active_session" | "fast_local";
  sendShortcut: ComposerSendShortcut;
  followUpBehavior: FollowUpBehavior;
  showSkillsInSlashMenu: boolean;
  imageSize: "misty" | "t3" | "original";
  sideThreadOpenTarget: SideThreadOpenTarget;
  openThreadsAtLastUserMessage: boolean;
  toolCallVisibility: ToolCallVisibility;
  screenReaderAnnouncements: ScreenReaderAnnouncements;
}
export function readChatOptions(raw: unknown): ChatOptions {
  const value = (raw ?? {}) as Record<string, unknown>;
  const shortcut = value.send_shortcut;
  const tools = value.tool_call_visibility;
  const announcements = value.screen_reader_announcements;
  return {
    workLayout: "chat",
    compactionModel: value.compaction_model === "fast_local" ? "fast_local" : "active_session",
    sendShortcut:
      shortcut === "mod-enter" || shortcut === "mod-enter-multiline" ? shortcut : "enter",
    followUpBehavior: value.follow_up_behavior === "queue" ? "queue" : "steer",
    showSkillsInSlashMenu: value.show_skills_in_slash_menu === true,
    imageSize:
      value.image_size === "t3" || value.image_size === "original" ? value.image_size : "misty",
    sideThreadOpenTarget: value.side_thread_open_target === "main" ? "main" : "panel",
    openThreadsAtLastUserMessage: value.open_at_last_message === true,
    toolCallVisibility:
      tools === "hideSuccessful" || tools === "hideAll" || tools === "zen" ? tools : "showAll",
    screenReaderAnnouncements:
      announcements === "messages" || announcements === "everything" ? announcements : "status",
  };
}

const fields = [
  "work_layout",
  "compaction_model",
  "send_shortcut",
  "follow_up_behavior",
  "show_skills_in_slash_menu",
  "image_size",
  "side_thread_open_target",
  "open_at_last_message",
  "tool_call_visibility",
  "screen_reader_announcements",
] as const;
const readValues = (store: ReturnType<typeof useDevicePreferences.getState>) =>
  store.ready ? store.state?.values : undefined;
function fromDevice(values: ReturnType<typeof readValues>) {
  return readChatOptions(
    Object.fromEntries(fields.map((key) => [key, values?.["app.chat." + key]])),
  );
}
export function chatOptions() {
  return fromDevice(readValues(useDevicePreferences.getState()));
}
export function useChatOptions() {
  const values = useDevicePreferences(readValues);
  return useMemo(() => fromDevice(values), [values]);
}
