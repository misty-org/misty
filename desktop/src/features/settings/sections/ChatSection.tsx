import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { DropdownControl } from "@/features/settings/SettingsControls";
import { readSideThreadOpenTarget } from "@/features/settings/chat_options";
import type { SettingsContentProps } from "@/features/settings/settings_types";
import { stringSetting } from "@/features/settings/settings_values";

export function ChatSection({
  document,
  working,
  onSettingChange,
}: Pick<SettingsContentProps, "document" | "working" | "onSettingChange">) {
  const mod = navigator.platform.includes("Mac") ? "⌘" : "Ctrl";
  return (
    <SettingsRow
      label="Open subagents in"
      description={mod + "-click or middle-click a helper to open it in the other view."}
    >
      <DropdownControl
        disabled={working}
        value={readSideThreadOpenTarget(
          stringSetting(document, "chat", "side_thread_open_target", "panel"),
        )}
        options={[
          { value: "panel", label: "Side panel" },
          { value: "main", label: "Main view" },
        ]}
        onValueChange={(value) => onSettingChange("chat", "side_thread_open_target", value)}
      />
    </SettingsRow>
  );
}
