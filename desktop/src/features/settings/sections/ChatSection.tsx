import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { DropdownControl, SwitchControl } from "@/features/settings/SettingsControls";
import { readSideThreadOpenTarget } from "@/features/settings/chatOptions";
import type { SettingsContentProps } from "@/features/settings/settingsTypes";
import { stringSetting } from "@/features/settings/settingsValues";
import { useSensitiveImageBlur } from "@/shared/lib/sensitiveImageFilter";

export function ChatSection({
  document,
  working,
  onSettingChange,
}: Pick<SettingsContentProps, "document" | "working" | "onSettingChange">) {
  const mod = navigator.platform.includes("Mac") ? "⌘" : "Ctrl";
  const blurSensitive = useSensitiveImageBlur((state) => state.value);
  return (
    <>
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
      <SettingsRow
        label="Blur sensitive images"
        description="Screen images locally on this computer and blur sensitive pictures until you press them. Nothing leaves your device."
      >
        <SwitchControl
          checked={blurSensitive}
          disabled={false}
          onChange={(checked) => useSensitiveImageBlur.getState().set(checked)}
        />
      </SettingsRow>
    </>
  );
}
