import { createPort } from "@/shared/lib/seams";

export const soundPreviews = [
  { id: "message", label: "New message" },
  { id: "agentFinished", label: "Agent finished" },
  { id: "agentNeedsInput", label: "Agent needs input" },
  { id: "join", label: "You joined a call" },
  { id: "leave", label: "You left a call" },
  { id: "personJoined", label: "Someone joined the call" },
  { id: "personLeft", label: "Someone left the call" },
  { id: "mute", label: "Microphone muted" },
  { id: "unmute", label: "Microphone unmuted" },
] as const;

export type PreviewSound = (typeof soundPreviews)[number]["id"];

export const soundPreviewPort =
  createPort<(sound: PreviewSound, signal: AbortSignal) => Promise<void>>("soundPreview");
