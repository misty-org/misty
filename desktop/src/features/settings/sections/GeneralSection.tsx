import { ChoiceGroup } from "@misty-ui/desktop";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { booleanSetting, SwitchControl } from "@/features/settings/SettingsControls";
import type { SettingsContentProps } from "@/features/settings/settingsTypes";
import { setSidebarSide, useDockingLayoutStore, type TabSide } from "@/shell/dockingLayout";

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
  const side = useDockingLayoutStore((state) => state.initialLayout.tabs);
  return (
    <>
      <SettingsRow label="Reopen last session">
        <SwitchControl
          checked={booleanSetting(props.document, "general", "reopen_last_session", true)}
          disabled={props.working}
          onChange={(value) => props.onSettingChange("general", "reopen_last_session", value)}
        />
      </SettingsRow>
      <SettingsRow label="Sidebar" description="The side of the window the sidebar is on.">
        <ChoiceGroup<TabSide>
          label="Sidebar"
          size="sm"
          value={side}
          onChange={setSidebarSide}
          options={[
            { value: "left", label: "Left" },
            { value: "right", label: "Right" },
          ]}
        />
      </SettingsRow>
    </>
  );
}
