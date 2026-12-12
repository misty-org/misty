import { MenuRadioGroup, MenuRadioItem, MenuSeparator } from "@misty/ui";
import { useCallDevices, type CallDeviceKind } from "./call_devices";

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

export function SpeakerChoices({
  value,
  onPick,
}: {
  value: string;
  onPick: (deviceId: string) => void;
}) {
  const speakers = useCallDevices("audiooutput");
  if (!speakers.length) return null;
  return (
    <>
      <MenuSeparator />
      <DeviceChoices kind="audiooutput" value={value} onPick={onPick} />
    </>
  );
}
