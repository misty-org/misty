import { DesktopSettingsRow as SettingsRow } from "@/features/settings";
import { booleanSetting, SwitchControl } from "@/features/settings/SettingsControls";
import type { SettingsContentProps } from "@/features/settings/settings_types";

function toggle(props: SettingsContentProps, section: string, key: string, fallback: boolean) {
  return {
    checked: booleanSetting(props.document, section, key, fallback),
    disabled: props.working,
    onChange: (value: boolean) => props.onSettingChange(section, key, value),
  };
}

export function LinkPreviewsRow(props: SettingsContentProps) {
  return (
    <SettingsRow label="Link previews" description="Cards under links in chats and replies.">
      <SwitchControl {...toggle(props, "general", "browser_link_previews", true)} />
    </SettingsRow>
  );
}
