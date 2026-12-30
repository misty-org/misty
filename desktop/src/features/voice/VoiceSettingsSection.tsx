import {
  canPickSpeaker,
  useCallDevices,
  useSavedCamera,
  useSavedNoiseReduction,
} from "./calls/call_devices";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { DropdownControl, SwitchControl } from "@/features/settings/SettingsControls";
import { useSavedInputDevice, useSavedSpeaker } from "@/shared/lib/audio_devices";

const SYSTEM_DEFAULT = "__system_default__";

const toSelectValue = (deviceId: string, devices: { deviceId: string }[]) =>
  deviceId && devices.some((device) => device.deviceId === deviceId) ? deviceId : SYSTEM_DEFAULT;

const fromSelectValue = (value: string) => (value === SYSTEM_DEFAULT ? "" : value);

export function VoiceAudioSection() {
  const microphones = useCallDevices("audioinput");
  const speakers = useCallDevices("audiooutput");
  const micId = useSavedInputDevice((state) => state.value);
  const speakerId = useSavedSpeaker((state) => state.value);
  const noiseReduction = useSavedNoiseReduction((state) => state.value);
  const speakerSupported = canPickSpeaker();

  const micOptions = [
    { value: SYSTEM_DEFAULT, label: "System default" },
    ...microphones.map((device) => ({ value: device.deviceId, label: device.label })),
  ];
  const speakerOptions = [
    { value: SYSTEM_DEFAULT, label: "System default" },
    ...speakers.map((device) => ({ value: device.deviceId, label: device.label })),
  ];

  return (
    <>
      <Row label="Microphone" description="Input device used in voice channels.">
        <DropdownControl
          value={toSelectValue(micId, microphones)}
          options={micOptions}
          disabled={false}
          onValueChange={(value) => useSavedInputDevice.getState().set(fromSelectValue(value))}
        />
      </Row>
      {speakerSupported ? (
        <Row label="Speaker" description="Output device used for voice calls.">
          <DropdownControl
            value={toSelectValue(speakerId, speakers)}
            options={speakerOptions}
            disabled={false}
            onValueChange={(value) => useSavedSpeaker.getState().set(fromSelectValue(value))}
          />
        </Row>
      ) : null}
      <Row
        label="Noise reduction"
        description="Filter background noise from your microphone during calls."
      >
        <SwitchControl
          checked={noiseReduction}
          disabled={false}
          onChange={(next) => useSavedNoiseReduction.getState().set(next)}
        />
      </Row>
    </>
  );
}

export function VoiceVideoSection() {
  const cameras = useCallDevices("videoinput");
  const cameraId = useSavedCamera((state) => state.value);
  const cameraOptions = [
    { value: SYSTEM_DEFAULT, label: "System default" },
    ...cameras.map((device) => ({ value: device.deviceId, label: device.label })),
  ];

  return (
    <Row label="Camera" description="Video input used when sharing your camera in voice channels.">
      <DropdownControl
        value={toSelectValue(cameraId, cameras)}
        options={cameraOptions}
        disabled={false}
        onValueChange={(value) => useSavedCamera.getState().set(fromSelectValue(value))}
      />
    </Row>
  );
}
