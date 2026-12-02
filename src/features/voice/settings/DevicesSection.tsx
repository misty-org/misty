import { DesktopSettingsRow as SettingsRow } from "@/features/settings";
import { DropdownControl } from "@/features/settings/SettingsControls";
import type { SettingsContentProps } from "@/features/settings/settings_types";
import { useSavedInputDevice, useInputDevices } from "@/features/voice/input_device";

export function MicrophoneRow(props: SettingsContentProps) {
  const chosen = useSavedInputDevice((state) => state.value);
  const { devices } = useInputDevices();
  const options = [
    { value: "", label: "System default" },
    ...devices.map((device) => ({ value: device.deviceId, label: device.label })),
  ];
  return (
    <SettingsRow label="Microphone">
      <DropdownControl
        value={options.some((item) => item.value === chosen) ? chosen : ""}
        options={options}
        disabled={props.working}
        onValueChange={(value) => useSavedInputDevice.getState().set(value)}
      />
    </SettingsRow>
  );
}
