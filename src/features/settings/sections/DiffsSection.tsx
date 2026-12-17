// Adapted from T3 Code's DiffsSettingsPanel at 3230a8a3. MIT © 2026 T3 Tools Inc.
import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { DropdownControl, SwitchControl } from "@/features/settings/SettingsControls";
import { diffDisplayValues } from "@/features/settings/diff_display";
import type { SettingsContentProps } from "@/features/settings/settings_types";

export function DiffsSection({
  document,
  working,
  onSettingChange,
}: Pick<SettingsContentProps, "document" | "working" | "onSettingChange">) {
  const settings = diffDisplayValues(document.diffs);
  return (
    <>
      <SettingsRow
        label="Diff layout"
        description="Show changes stacked or side by side. Auto switches to split view when there’s room."
      >
        <DropdownControl
          disabled={working}
          value={settings.layout}
          options={[
            { value: "auto", label: "Auto" },
            { value: "unified", label: "Stacked" },
            { value: "split", label: "Side by side" },
          ]}
          onValueChange={(value) => onSettingChange("diffs", "layout", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Wrap long lines"
        description="Fit long lines to the review pane. Changes in the diff toolbar also update this setting."
      >
        <SwitchControl
          checked={settings.wrap}
          disabled={working}
          onChange={(value) => onSettingChange("diffs", "wrap", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Hide whitespace changes"
        description="Ignore changes to indentation and trailing spaces in diffs."
      >
        <SwitchControl
          checked={settings.hideWhitespace}
          disabled={working}
          onChange={(value) => onSettingChange("diffs", "ignore_whitespace", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Default diff file state"
        description="Choose how files open in Changes, commits and pull requests. Viewed files stay folded."
      >
        <DropdownControl
          disabled={working}
          value={settings.filesCollapsed ? "collapsed" : "expanded"}
          options={[
            { value: "expanded", label: "Expanded" },
            { value: "collapsed", label: "Collapsed" },
          ]}
          onValueChange={(value) =>
            onSettingChange("diffs", "files_collapsed", value === "collapsed")
          }
        />
      </SettingsRow>
      <SettingsRow
        label="Diff colors"
        description="Use green for additions and red for deletions, or blue and orange."
      >
        <DropdownControl
          disabled={working}
          value={settings.colorScheme}
          options={[
            { value: "red-green", label: "Green and red" },
            { value: "blue-orange", label: "Blue and orange" },
          ]}
          onValueChange={(value) => onSettingChange("diffs", "color_scheme", value)}
        />
      </SettingsRow>
    </>
  );
}
