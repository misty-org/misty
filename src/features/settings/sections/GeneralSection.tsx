import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { booleanSetting, SwitchControl } from "@/features/settings/SettingsControls";
import type { SettingsContentProps } from "@/features/settings/settings_types";

export function LaunchOnLoginRow(props: SettingsContentProps) {
  const unsupported = props.launchOnLogin?.supported === false;
  return (
    <SettingsRow
      label="Launch on login"
      muted={unsupported}
      description={
        unsupported
          ? "Unavailable on this platform."
          : "Start Misty when you sign in to this device."
      }
    >
      <SwitchControl
        checked={booleanSetting(props.document, "general", "launch_on_login", false)}
        disabled={props.working || unsupported}
        onChange={(value) => props.onSettingChange("general", "launch_on_login", value)}
      />
    </SettingsRow>
  );
}

export function ReopenSessionRows(props: SettingsContentProps) {
  return (
    <>
      <SettingsRow label="Reopen last session">
        <SwitchControl
          checked={booleanSetting(props.document, "general", "reopen_last_session", true)}
          disabled={props.working}
          onChange={(value) => props.onSettingChange("general", "reopen_last_session", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Start with a local draft"
        description="Open a blank draft only you can see in the current Space. Workbench opens first and keeps your other tabs."
      >
        <SwitchControl
          checked={booleanSetting(props.document, "general", "open_private_draft", false)}
          disabled={props.working}
          onChange={(value) => props.onSettingChange("general", "open_private_draft", value)}
        />
      </SettingsRow>
    </>
  );
}
