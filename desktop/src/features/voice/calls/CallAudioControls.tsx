import { Headphones, HeadphoneOff, Mic, MicOff } from "lucide-react";
import { CallControl, MenuCheckItem, MenuSeparator } from "@misty/ui";
import { DeviceChoices } from "./DeviceChoices";
import {
  rememberSpeaker,
  useSavedCallAudio,
  savedCallDevice,
  useSavedNoiseReduction,
  useSavedSpeaker,
} from "./call_devices";
import { useSavedInputDevice } from "@/features/voice/input_device";
import { useCallStore, type LiveCallAudio } from "./call_store";

type AudioDevices = Pick<
  LiveCallAudio,
  "noiseReduction" | "setNoiseReduction" | "activeDevice" | "pickDevice"
>;

export function useCallAudio(): LiveCallAudio {
  const live = useCallStore((state) => state.audio);
  const saved = useSavedCallAudio((state) => state.value);
  const noiseReduction = useSavedNoiseReduction((state) => state.value);
  const microphone = useSavedInputDevice((state) => state.value);
  const speaker = useSavedSpeaker((state) => state.value);
  if (live) return live;
  return {
    micOn: !saved.muted,
    deafened: saved.deafened,
    noiseReduction,
    toggleMic: () =>
      useSavedCallAudio.getState().set((current) => ({ ...current, muted: !current.muted })),
    toggleDeafen: () =>
      useSavedCallAudio.getState().set((current) => ({ ...current, deafened: !current.deafened })),
    setNoiseReduction: (on: boolean) => useSavedNoiseReduction.getState().set(on),
    activeDevice: (kind: "audioinput" | "audiooutput") =>
      kind === "audioinput" ? microphone : speaker,
    pickDevice: (kind: "audioinput" | "audiooutput", deviceId: string) => {
      if (kind === "audiooutput") void rememberSpeaker(deviceId);
      else savedCallDevice.audioinput.getState().set(deviceId);
    },
  };
}

export function MicrophoneMenu({ audio }: { audio: AudioDevices }) {
  return (
    <>
      <DeviceChoices
        kind="audioinput"
        value={audio.activeDevice("audioinput")}
        onPick={(deviceId) => audio.pickDevice("audioinput", deviceId)}
      />
      <MenuSeparator />
      <MenuCheckItem
        label="Noise reduction"
        checked={audio.noiseReduction}
        onCheckedChange={audio.setNoiseReduction}
      />
    </>
  );
}

export function SpeakerMenu({ audio }: { audio: AudioDevices }) {
  return (
    <>
      <DeviceChoices
        kind="audiooutput"
        value={audio.activeDevice("audiooutput")}
        onPick={(deviceId) => audio.pickDevice("audiooutput", deviceId)}
      />
    </>
  );
}

export function CallAudioControls({
  quiet,
  reverse,
  menuSide,
  joined,
}: {
  quiet?: boolean;
  reverse?: boolean;
  menuSide?: "top" | "bottom";
  joined?: boolean;
}) {
  const audio = useCallAudio();
  const mute = (
    <CallControl
      label={audio.micOn ? "Mute" : "Unmute"}
      off={!audio.micOn}
      quiet={quiet}
      menuSide={menuSide}
      joined={joined}
      onClick={audio.toggleMic}
      menuLabel="Microphone settings"
      menu={<MicrophoneMenu audio={audio} />}
    >
      {audio.micOn ? <Mic /> : <MicOff />}
    </CallControl>
  );
  const deafen = (
    <CallControl
      label={audio.deafened ? "Undeafen" : "Deafen"}
      off={audio.deafened}
      quiet={quiet}
      menuSide={menuSide}
      joined={joined}
      onClick={audio.toggleDeafen}
      menuLabel="Sound settings"
      menu={<SpeakerMenu audio={audio} />}
    >
      {audio.deafened ? <HeadphoneOff /> : <Headphones />}
    </CallControl>
  );
  return reverse ? (
    <>
      {deafen}
      {mute}
    </>
  ) : (
    <>
      {mute}
      {deafen}
    </>
  );
}
