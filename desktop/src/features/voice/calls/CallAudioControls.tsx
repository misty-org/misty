import { Headphones, HeadphoneOff, Mic, MicOff } from "lucide-react";
import { CallControl, MenuCheckItem, MenuSeparator } from "@misty-ui/desktop";
import { DeviceChoices } from "./DeviceChoices";
import { useCallAudio } from "@misty/work/calls/callAudio";
import type { LiveCallAudio } from "@misty/work/calls/callStore";

type AudioDevices = Pick<
  LiveCallAudio,
  "noiseReduction" | "setNoiseReduction" | "activeDevice" | "pickDevice"
>;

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
