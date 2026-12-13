import { createPort } from "@/shared/lib/seams";
import type { Room } from "livekit-client";

export type ShareScreenAudio = (
  room: Room,
  onStopped: () => void,
) => Promise<() => Promise<void>>;

export const screenAudioPort = createPort<ShareScreenAudio>("screenAudio");
