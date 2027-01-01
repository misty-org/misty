import { fromBase64 } from "@misty/core/text/base64";
import { createDeviceSetting } from "@shared/lib/deviceSetting";

/** Whether dictating into a message also attaches the recording. Off until the person turns it on. */
export const useVoiceNoteSetting = createDeviceSetting<boolean>({
  scope: "agents.voice-note.v1",
  defaults: false,
  normalize: (stored) => stored === true,
});

/** The recording of one dictation as a file for the message box. */
export function voiceNoteFile(wavBase64: string, at = new Date()): File {
  const two = (value: number) => String(value).padStart(2, "0");
  const name = [at.getHours(), at.getMinutes(), at.getSeconds()].map(two).join("-");
  return new File(
    [fromBase64(wavBase64)],
    `voice-note-${name}.wav`,
    { type: "audio/wav" },
  );
}
