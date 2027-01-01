import { createPort } from "@shared/lib/seams";

interface VoiceActivity {
  useActiveVoiceChannel(): { spaceId: string; channelId: string } | undefined;
  useCallSpeaking(): string[];
}

/** Voice sits above Spaces, so the sidebar reads the current call through this port. */
export const voiceActivity = createPort<VoiceActivity>("Voice activity");
