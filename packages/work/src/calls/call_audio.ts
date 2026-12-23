import { callHome } from "./call_home";
import { useCallStore, type LiveCallAudio } from "./call_store";

/** Someone's own sound: the call's while they are in one, else what the next call starts with. */
export function useCallAudio(): LiveCallAudio {
  const { audio, device, noiseReduction } = callHome();
  const live = useCallStore((state) => state.audio);
  const saved = audio((state) => state.value);
  const reduces = noiseReduction((state) => state.value);
  const microphone = device.audioinput((state) => state.value);
  const speaker = device.audiooutput((state) => state.value);
  if (live) return live;
  return {
    micOn: !saved.muted,
    deafened: saved.deafened,
    noiseReduction: reduces,
    toggleMic: () => audio.getState().set((now) => ({ ...now, muted: !now.muted })),
    toggleDeafen: () => audio.getState().set((now) => ({ ...now, deafened: !now.deafened })),
    setNoiseReduction: (on) => noiseReduction.getState().set(on),
    activeDevice: (kind) => (kind === "audioinput" ? microphone : speaker),
    pickDevice: (kind, deviceId) => device[kind].getState().set(deviceId),
  };
}
