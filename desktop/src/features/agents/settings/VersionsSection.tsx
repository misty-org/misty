import { notify } from "@misty/ui";
import { disk } from "@/features/files";
import { DesktopSettingsRow as Row, type SettingsContentProps } from "@/features/settings";
import { DropdownControl } from "@/features/settings/SettingsControls";
import { createDeviceSetting } from "@/shared/lib/device_setting";

const GB = 1024 * 1024 * 1024;
const versionChoices = [
  { value: "1", label: "1 GB" },
  { value: "5", label: "5 GB" },
  { value: "10", label: "10 GB" },
  { value: "25", label: "25 GB" },
  { value: "none", label: "No limit" },
];

const useSavedVersionsChoice = createDeviceSetting<string>({
  scope: "files-versions-choice",
  defaults: "10",
  normalize: (stored) =>
    typeof stored === "string" && versionChoices.some((item) => item.value === stored)
      ? stored
      : "10",
});

export function VersionsSection(props: SettingsContentProps) {
  const chosen = useSavedVersionsChoice((state) => state.value);
  return (
    <Row
      label="Keep earlier versions up to"
      description="When an agent changes a file in a folder you gave it, Misty keeps what it replaced. The oldest go first once they pass this."
    >
      <DropdownControl
        value={chosen}
        options={versionChoices}
        disabled={props.working}
        onValueChange={(value) => {
          const bytes = value === "none" ? null : Number(value) * GB;
          disk
            .setVersionsLimit(bytes)
            .then(() => useSavedVersionsChoice.getState().set(value))
            .catch(() =>
              notify({ message: "The size couldn't be changed. Try again.", tone: "error" }),
            );
        }}
      />
    </Row>
  );
}
