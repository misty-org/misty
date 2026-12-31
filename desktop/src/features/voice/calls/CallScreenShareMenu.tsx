import { MenuCheckItem, MenuRadioGroup, MenuRadioItem, MenuSeparator } from "@misty-ui/desktop";
import type { ScreenSharePreset } from "@misty/work/calls/callTypes";
import { DeviceChoices } from "./DeviceChoices";
import { useSavedCameraBackground, type CameraBackgroundPref } from "./callDevices";

export function CallCameraMenu({
  activeDevice,
  onPickDevice,
  bgPref,
}: {
  activeDevice: string;
  onPickDevice: (deviceId: string) => void;
  bgPref: CameraBackgroundPref;
}) {
  return (
    <>
      <DeviceChoices kind="videoinput" value={activeDevice} onPick={onPickDevice} />
      <MenuSeparator />
      <MenuRadioGroup
        value={bgPref.mode}
        onValueChange={(mode) =>
          useSavedCameraBackground
            .getState()
            .set({ ...bgPref, mode: mode as CameraBackgroundPref["mode"] })
        }
      >
        <MenuRadioItem value="none" label="No background effect" />
        <MenuRadioItem value="blur" label="Blur background" />
        <MenuRadioItem value="studio" label="Studio dark backdrop" />
        <MenuRadioItem value="warm" label="Warm backdrop" />
      </MenuRadioGroup>
    </>
  );
}

export function CallScreenShareMenu({
  preset,
  onChange,
}: {
  preset: Required<ScreenSharePreset>;
  onChange: (
    updater: (current: Required<ScreenSharePreset>) => Required<ScreenSharePreset>,
  ) => void;
}) {
  return (
    <>
      <MenuRadioGroup
        value={preset.resolution}
        onValueChange={(value) =>
          onChange((current) => ({
            ...current,
            resolution: value as Required<ScreenSharePreset>["resolution"],
          }))
        }
      >
        <MenuRadioItem value="720p" label="720p" />
        <MenuRadioItem value="1080p" label="1080p" />
        <MenuRadioItem value="1440p" label="1440p" />
      </MenuRadioGroup>
      <MenuSeparator />
      <MenuRadioGroup
        value={String(preset.fps)}
        onValueChange={(value) =>
          onChange((current) => ({
            ...current,
            fps: Number(value) as Required<ScreenSharePreset>["fps"],
          }))
        }
      >
        <MenuRadioItem value="15" label="15 fps" />
        <MenuRadioItem value="30" label="30 fps" />
        <MenuRadioItem value="60" label="60 fps" />
      </MenuRadioGroup>
      <MenuSeparator />
      <MenuCheckItem
        label="Share audio"
        checked={preset.audio}
        onCheckedChange={(checked) => onChange((current) => ({ ...current, audio: checked }))}
      />
    </>
  );
}
