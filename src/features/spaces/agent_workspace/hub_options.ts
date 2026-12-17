import type { HubLayerId } from "./hub_sprites";
import type {
  HubAccessory,
  HubColorTheme,
  HubEyeStyle,
  HubMouthStyle,
  HubShape,
} from "./hub_api";

export const shapeOptions: { value: HubShape; label: string }[] = [
  { value: "cloud", label: "Cloud" },
  { value: "squircle", label: "Squircle" },
  { value: "circle", label: "Orb" },
  { value: "cone", label: "Cone" },
  { value: "blob", label: "Pebble" },
];

export const eyeOptions: { value: HubEyeStyle; label: string }[] = [
  { value: "sparkle", label: "Button" },
  { value: "curious", label: "Round" },
  { value: "wink", label: "Wink" },
  { value: "happy", label: "Happy" },
  { value: "sleepy", label: "Calm" },
  { value: "glasses", label: "Glasses" },
];

export const mouthOptions: { value: HubMouthStyle; label: string }[] = [
  { value: "calm", label: "None" },
  { value: "smile", label: "Smile" },
  { value: "grin", label: "Open smile" },
  { value: "cat", label: "Playful" },
  { value: "surprised", label: "Dot" },
];

export const colorOptions: { value: HubColorTheme; label: string }[] = [
  { value: "blue", label: "Sky" },
  { value: "violet", label: "Violet" },
  { value: "green", label: "Teal" },
  { value: "amber", label: "Marigold" },
  { value: "pink", label: "Berry" },
];

export const accessoryOptions: { value: HubAccessory; label: string }[] = [
  { value: "beret", label: "Beret" },
  { value: "cap", label: "Cap" },
  { value: "bow", label: "Bow" },
  { value: "sprout", label: "Sprout" },
  { value: "headphones", label: "Headphones" },
  { value: "crown", label: "Crown" },
  { value: "halo", label: "Halo" },
  { value: "none", label: "None" },
];

export const sttOptions = [
  { value: "scribe_v2_realtime", label: "ElevenLabs Scribe v2 Realtime" },
];

export const defaultHubSpeechModel = sttOptions[0].value;

export const hubVoiceOptions = [
  { value: "21m00Tcm4TlvDq8ikWAM", label: "Rachel (Calm, neutral)" },
  { value: "EXAVITQu4vr4xnSDxMaL", label: "Sarah (Soft, clear)" },
  { value: "ErXwobaYiN019PkySvjV", label: "Antoni (Warm, steady)" },
  { value: "pNInz6obpgDQGcFmaJgB", label: "Adam (Deep, clear)" },
  { value: "TxGEqnHWrfWFTfGW9XjX", label: "Josh (Direct, energetic)" },
];

export const defaultHubVoiceId = hubVoiceOptions[0].value;

export const skillOptions = [
  { value: "docs", label: "Docs" },
  { value: "sheets", label: "Sheets" },
  { value: "slides", label: "Slides" },
  { value: "research", label: "Research" },
  { value: "channels", label: "Channels" },
  { value: "tasks", label: "Tasks" },
];

export const memoryCategoryOptions = [
  { value: "general", label: "General" },
  { value: "preference", label: "Preference" },
  { value: "decision", label: "Decision" },
  { value: "fact", label: "Fact" },
  { value: "goal", label: "Goal" },
];

export const layerTitles: Record<HubLayerId, string> = {
  character: "Appearance",
  brain: "Brain",
  voice: "Voice",
  memory: "Memory",
  skills: "Skills and context",
};

export function dayLabel(iso: string): string {
  const d = new Date(iso);
  const now = new Date();
  if (d.toDateString() === now.toDateString()) return "Today";
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (d.toDateString() === yesterday.toDateString()) return "Yesterday";
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export const voiceTurnOptions = [
  { value: "0", label: "None" },
  { value: "10", label: "10" },
  { value: "25", label: "25" },
  { value: "50", label: "50" },
  { value: "100", label: "100" },
  { value: "250", label: "250" },
];
