// T3 Code SnapShotSettings.tsx at 3230a8a3, MIT © 2026 T3 Tools Inc.
// The opt-in only exposes the picker. It never starts a capture or requests OS access.
import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { SnapShotAccess } from "@misty/ui";
import { computerUseAPI } from "@/native/ipc/computer_use";
import { ChoiceControl, SwitchControl } from "@/features/settings/SettingsControls";
import { playSnapShotSound } from "@/features/settings/snap_shot_sound";
import { desktopSnapShotsAvailable } from "@/features/settings/snap_shot";
import type { SettingsContentProps } from "@/features/settings/settings_types";

export function SnapShotSection({
  document,
  working,
  onSettingChange,
}: Pick<SettingsContentProps, "document" | "working" | "onSettingChange">) {
  const supported = desktopSnapShotsAvailable();
  const enabled = (document["snap-shot"] as { enabled?: unknown } | undefined)?.enabled === true;
  const sound = (document["snap-shot"] as { sound?: string } | undefined)?.sound ?? "soft-pop";
  const modifier =
    (document["snap-shot"] as { modifier?: string } | undefined)?.modifier ?? "shift";
  return (
    <>
      <SettingsRow
        label="Window snapshots"
        description={
          supported
            ? "In a private Claude Code or Codex chat on this Mac, use Add to choose a window. Preview the image before attaching it to your draft. This picker only captures on request and skips text extraction. Region capture and Desktop Copilot have separate controls."
            : "Window snapshots require the macOS desktop app."
        }
      >
        <SwitchControl
          disabled={working || !supported}
          checked={supported && enabled}
          onChange={(value) => onSettingChange("snap-shot", "enabled", value)}
        />
      </SettingsRow>
      {enabled && supported && (
        <>
          <SettingsRow
            label="Screen Recording"
            description="Check whether Misty can capture a window. Checking access won’t capture anything or ask for Accessibility access."
          >
            <SnapShotAccess
              disabled={working}
              check={async () => (await computerUseAPI.permissions()).screenRecording === true}
              request={() => computerUseAPI.openSettings("screenRecording")}
            />
          </SettingsRow>
          <SettingsRow
            label="Snapshot sound"
            description="Choose a sound to hear when window capture starts."
          >
            <ChoiceControl
              value={sound}
              disabled={working}
              options={[
                { value: "off", label: "Off" },
                { value: "soft-pop", label: "Soft pop" },
                { value: "camera-shutter", label: "Click" },
              ]}
              onValueChange={(value) => {
                if (value === "soft-pop" || value === "camera-shutter") playSnapShotSound(value);
                onSettingChange("snap-shot", "sound", value);
              }}
            />
          </SettingsRow>
          <SettingsRow
            label="Snapshot shortcut"
            description="In a private draft, press both keys together to choose a window. You’ll review the image before attaching it."
          >
            <ChoiceControl
              value={modifier}
              disabled={working}
              options={[
                { value: "shift", label: "Both Shift keys" },
                { value: "command", label: "Both Command keys" },
                { value: "option", label: "Both Option keys" },
                { value: "control", label: "Both Control keys" },
                { value: "off", label: "Off" },
              ]}
              onValueChange={(value) => onSettingChange("snap-shot", "modifier", value)}
            />
          </SettingsRow>
        </>
      )}
    </>
  );
}
