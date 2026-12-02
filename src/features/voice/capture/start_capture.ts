import { useSettingsStore } from "@/features/settings";
import { voiceSettings } from "@/features/voice/voice_settings";
import { recognizeAudio } from "@/features/voice/speech";
import { useCaptureStore } from "./use_capture_store";

function settings() {
  return voiceSettings(useSettingsStore.getState().settings?.document);
}

function withMic() {
  return settings().captureSources.startsWith("mic");
}

export function captureMicrophone(title = "Voice note") {
  return useCaptureStore.getState().start({ kind: "mic", title, mic: true }, settings().language);
}

export function captureSystemAudio(title = "System audio") {
  return useCaptureStore
    .getState()
    .start({ kind: "system", title, mic: withMic() }, settings().language);
}

export async function transcribeAudioFile(file: File, title = file.name) {
  const store = useCaptureStore.getState();
  store.show({ id: "", title, turns: [], speakers: {} });
  useCaptureStore.setState({ phase: "working" });
  try {
    const text = (await recognizeAudio(file)).trim();
    store.show({
      id: "",
      title,
      turns: text ? [{ speaker: "1", start: 0, end: 0, text }] : [],
      speakers: {},
    });
  } catch (error) {
    useCaptureStore.setState({
      phase: "idle",
      notice:
        error instanceof Error && error.message
          ? error.message
          : "That file couldn't be transcribed.",
    });
  }
}
