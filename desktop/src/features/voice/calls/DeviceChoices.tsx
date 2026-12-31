import { MenuRadioGroup, MenuRadioItem } from "@misty-ui/desktop";
import type { CallDeviceKind } from "@misty/work/calls/callHome";
import { useCallDevices } from "./callDevices";

const systemDefault: Record<CallDeviceKind, string> = {
  audioinput: "System microphone",
  audiooutput: "System speaker",
  videoinput: "System camera",
};

export function DeviceChoices({
  kind,
  value,
  onPick,
}: {
  kind: CallDeviceKind;
  value: string;
  onPick: (deviceId: string) => void;
}) {
  const devices = useCallDevices(kind);
  const picked = devices.some((device) => device.deviceId === value) ? value : "";
  return (
    <>
      <MenuRadioGroup value={picked} onValueChange={onPick}>
        <MenuRadioItem value="" label={systemDefault[kind]} />
        {devices.map((device) => (
          <MenuRadioItem key={device.deviceId} value={device.deviceId} label={device.label} />
        ))}
      </MenuRadioGroup>
    </>
  );
}
