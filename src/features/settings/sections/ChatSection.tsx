// T3's ChatSettingsPanel at 3230a8a3, adapted to Misty's local agent chat.
// MIT © 2026 T3 Tools Inc.
import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { DropdownControl, SwitchControl } from "@/features/settings/SettingsControls";
import { readChatOptions } from "@/features/settings/chat_options";
import type { SettingsContentProps } from "@/features/settings/settings_types";

export function ChatSection({
  document,
  working,
  onSettingChange,
}: Pick<SettingsContentProps, "document" | "working" | "onSettingChange">) {
  const settings = readChatOptions(document.chat);
  const mod = navigator.platform.includes("Mac") ? "⌘" : "Ctrl";
  const alternate =
    settings.sendShortcut === "mod-enter"
      ? mod + "+Shift+Enter"
      : settings.sendShortcut === "mod-enter-multiline"
        ? mod + "+Enter for one line or " + mod + "+Shift+Enter for multiple lines"
        : mod + "+Enter";
  return (
    <>
      <SettingsRow
        label="Fallback compaction model"
        description="Model used locally when compacting thread context without a provider-native summary."
      >
        <DropdownControl
          disabled={working}
          value={settings.compactionModel}
          options={[
            { value: "active_session", label: "Session's active model (default)" },
            { value: "fast_local", label: "Fast lightweight local model" },
          ]}
          onValueChange={(value) => onSettingChange("chat", "compaction_model", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Send shortcut"
        description="Choose how to send a prompt in agent chats on this device. Shift+Enter always adds a new line."
      >
        <DropdownControl
          disabled={working}
          value={settings.sendShortcut}
          options={[
            { value: "enter", label: "Enter" },
            { value: "mod-enter-multiline", label: mod + "+Enter for multiline" },
            { value: "mod-enter", label: mod + "+Enter always" },
          ]}
          onValueChange={(value) => onSettingChange("chat", "send_shortcut", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Follow-up behavior"
        description={`During a local turn, steer the current run or queue the next message. Use ${alternate} to do the opposite once.`}
      >
        <DropdownControl
          disabled={working}
          value={settings.followUpBehavior}
          options={[
            { value: "steer", label: "Steer" },
            { value: "queue", label: "Queue" },
          ]}
          onValueChange={(value) => onSettingChange("chat", "follow_up_behavior", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Show skills in slash menu"
        description="Include agent skills alongside / commands. You can always type $ to find a skill."
      >
        <SwitchControl
          disabled={working}
          checked={settings.showSkillsInSlashMenu}
          onChange={(value) => onSettingChange("chat", "show_skills_in_slash_menu", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Resize image attachments"
        description="Choose the longest edge for new agent images. Original dimensions support up to 16 megapixels. Misty still compresses the copy to 1 MB."
      >
        <DropdownControl
          disabled={working}
          value={settings.imageSize}
          options={[
            { value: "misty", label: "1,600 pixels" },
            { value: "t3", label: "2,000 pixels" },
            { value: "original", label: "Original dimensions" },
          ]}
          onValueChange={(value) => onSettingChange("chat", "image_size", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Open subagents and side chats in"
        description={
          mod + "-click or middle-click a helper or Ask in side chat to open it in the other view."
        }
      >
        <DropdownControl
          disabled={working}
          value={settings.sideThreadOpenTarget}
          options={[
            { value: "panel", label: "Side panel" },
            { value: "main", label: "Main view" },
          ]}
          onValueChange={(value) => onSettingChange("chat", "side_thread_open_target", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Open threads at your last message"
        description="Start at your most recent prompt with the reply below. Saved reading positions and links still take priority."
      >
        <SwitchControl
          disabled={working}
          checked={settings.openThreadsAtLastUserMessage}
          onChange={(value) => onSettingChange("chat", "open_at_last_message", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Tool call visibility"
        description="Choose how much agent activity to show. Zen also folds intermediate updates. Requests for approval, questions and errors stay visible."
      >
        <DropdownControl
          disabled={working}
          value={settings.toolCallVisibility}
          options={[
            { value: "showAll", label: "Show all" },
            { value: "hideSuccessful", label: "Hide successful" },
            { value: "hideAll", label: "Hide all" },
            { value: "zen", label: "Zen" },
          ]}
          onValueChange={(value) => onSettingChange("chat", "tool_call_visibility", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Screen reader announcements"
        description="Announce agent status in the open thread. Optionally read completed replies and tool activity aloud."
      >
        <DropdownControl
          disabled={working}
          value={settings.screenReaderAnnouncements}
          options={[
            { value: "status", label: "Status only" },
            { value: "messages", label: "Status and messages" },
            { value: "everything", label: "Everything" },
          ]}
          onValueChange={(value) => onSettingChange("chat", "screen_reader_announcements", value)}
        />
      </SettingsRow>
    </>
  );
}
