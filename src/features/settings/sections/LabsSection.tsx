// T3 Code LabsSettingsPanel at 3230a8a3, MIT © 2026 T3 Tools Inc.
import { Button } from "@misty/ui";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { SwitchControl } from "@/features/settings/SettingsControls";
import { readLabOptions } from "@/features/settings/lab_options";
import { openSettings } from "@/features/settings/open_settings";
import type { SettingsContentProps } from "@/features/settings/settings_types";

export function LabsSection({
  document,
  working,
  onSettingChange,
}: Pick<SettingsContentProps, "document" | "working" | "onSettingChange">) {
  const { accepted, folders, twoLines } = readLabOptions(document.labs);
  return (
    <>
      <SettingsRow
        label="Try experimental features"
        description="Labs features may change or disappear. Turn this on to choose experiments on this device. Turning it off pauses them and keeps your choices."
      >
        <SwitchControl
          checked={accepted}
          disabled={working}
          onChange={(value) => onSettingChange("labs", "accepted", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Group threads by project"
        muted={!accepted}
        description="In Agent threads, group active threads into project folders in shared Spaces. Pinned threads, named groups and other sections keep their places."
      >
        <SwitchControl
          checked={folders}
          disabled={working || !accepted}
          onChange={(value) => onSettingChange("labs", "project_folders", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Two-line folder rows"
        muted={!accepted || !folders}
        indent
        description="Show the thread title first, then the agent and channel underneath."
      >
        <SwitchControl
          checked={twoLines}
          disabled={working || !accepted || !folders}
          onChange={(value) => onSettingChange("labs", "two_line_rows", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Named groups and Working"
        description="Manage the sections you use to organize threads."
      >
        <Button
          variant="secondary"
          onClick={() => openSettings("threads", "Thread groups")}
          disabled={working}
        >
          Thread settings
        </Button>
      </SettingsRow>
    </>
  );
}
