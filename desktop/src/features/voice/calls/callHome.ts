import { notify } from "@misty-ui/desktop";
import {
  memberCan,
  onRealtimeMessage,
  onRealtimeOpen,
  prepareMemberCan,
  sendRealtimeMessage,
  spaceRequest,
  useVoicePresence,
} from "@/features/spaces";
import { microphoneSettingsHint } from "@/shared/platform/desktopOs";
import { provideCalls } from "@misty/work/calls/callHome";
import { readVoiceFull, resumeVoice } from "@misty/work/calls/voiceChannels";
import {
  canPickSpeaker,
  savedCallDevice,
  useSavedCallAudio,
  useSavedNoiseReduction,
} from "./callDevices";
import { playCallSound } from "./callSounds";
import { screenAudioPort } from "./screenAudioPort";

const noise = () => import("./noiseReduction");

provideCalls({
  request: spaceRequest,
  send: sendRealtimeMessage,
  presence: useVoicePresence,
  notify,
  play: playCallSound,
  moderates: (spaceId, userId) => memberCan(spaceId, userId, "voice.mute"),
  prepareModerators: (spaceId) => void prepareMemberCan(spaceId).catch(() => undefined),
  audio: useSavedCallAudio,
  noiseReduction: useSavedNoiseReduction,
  device: savedCallDevice,
  canPickSpeaker,
  microphoneHint: microphoneSettingsHint,
  // The webview's own noise suppression stays off, so sound is never filtered twice.
  microphone: () => ({ noiseSuppression: false, echoCancellation: true, autoGainControl: true }),
  filterNoise: async (track, on) => (await noise()).applyNoiseReduction(track, on),
  restNoiseFilter: () => void noise().then((module) => module.suspendNoiseReductionContext()),
  room: { webAudioMix: true },
  screenPickerHasSound: () =>
    typeof navigator !== "undefined" && /Windows|Linux/i.test(navigator.userAgent),
  shareScreenSound: (room, onStopped) => screenAudioPort.maybe()?.(room, onStopped),
});

onRealtimeMessage("voice.full", readVoiceFull);
onRealtimeOpen(resumeVoice);
