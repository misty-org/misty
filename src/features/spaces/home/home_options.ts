import type { CoreLayerId } from "./HomePlanetSvg";
import type {
  CoreAccessory,
  CoreColorTheme,
  CoreEyeStyle,
  CoreMouthStyle,
  CoreShape,
} from "./home_api";

export const shapeOptions: { value: CoreShape; label: string }[] = [
  { value: "cloud", label: "Cloud" },
  { value: "squircle", label: "Squircle" },
  { value: "circle", label: "Orb" },
  { value: "cone", label: "Cone" },
  { value: "blob", label: "Pebble" },
];

export const eyeOptions: { value: CoreEyeStyle; label: string }[] = [
  { value: "sparkle", label: "Button" },
  { value: "curious", label: "Round" },
  { value: "wink", label: "Wink" },
  { value: "happy", label: "Happy" },
  { value: "sleepy", label: "Calm" },
  { value: "glasses", label: "Glasses" },
];

export const mouthOptions: { value: CoreMouthStyle; label: string }[] = [
  { value: "calm", label: "None" },
  { value: "smile", label: "Smile" },
  { value: "grin", label: "Open smile" },
  { value: "cat", label: "Playful" },
  { value: "surprised", label: "Dot" },
];

export const colorOptions: { value: CoreColorTheme; label: string }[] = [
  { value: "blue", label: "Sky" },
  { value: "violet", label: "Violet" },
  { value: "green", label: "Teal" },
  { value: "amber", label: "Marigold" },
  { value: "pink", label: "Berry" },
];

export const accessoryOptions: { value: CoreAccessory; label: string }[] = [
  { value: "beret", label: "Beret" },
  { value: "cap", label: "Cap" },
  { value: "bow", label: "Bow" },
  { value: "sprout", label: "Sprout" },
  { value: "headphones", label: "Headphones" },
  { value: "crown", label: "Crown" },
  { value: "halo", label: "Halo" },
  { value: "none", label: "None" },
];

export interface CoreModelOption {
  value: string;
  label: string;
  free: boolean;
}

export const llmOptions: CoreModelOption[] = [
  { value: "openrouter/free", label: "OpenRouter: Free (Auto)", free: true },
  { value: "openai/gpt-4o", label: "OpenRouter: GPT-4o", free: false },
  { value: "openai/gpt-4.1", label: "OpenRouter: GPT-4.1", free: false },
  { value: "anthropic/claude-sonnet-4", label: "OpenRouter: Claude Sonnet 4", free: false },
  { value: "google/gemini-2.5-flash", label: "OpenRouter: Gemini 2.5 Flash", free: false },
  { value: "google/gemini-2.5-pro", label: "OpenRouter: Gemini 2.5 Pro", free: false },
  { value: "x-ai/grok-3", label: "OpenRouter: Grok 3", free: false },
];

export function isFreeModel(model: string): boolean {
  return (
    llmOptions.some((option) => option.value === model && option.free) ||
    model === "openrouter/free" ||
    model.endsWith(":free")
  );
}

export function modelOptionsFor(freeOnly: boolean, current: string): CoreModelOption[] {
  if (!freeOnly) return llmOptions;
  const free = llmOptions.filter((option) => option.free);
  if (isFreeModel(current) && !free.some((option) => option.value === current)) {
    return [...free, { value: current, label: current, free: true }];
  }
  return free;
}

export const defaultCoreModel = llmOptions[0].value;

export const sttOptions = [
  { value: "scribe_v2_realtime", label: "ElevenLabs Scribe v2 Realtime" },
];

export const defaultCoreSpeechModel = sttOptions[0].value;

export const coreVoiceOptions = [
  { value: "21m00Tcm4TlvDq8ikWAM", label: "Rachel (Calm, neutral)" },
  { value: "EXAVITQu4vr4xnSDxMaL", label: "Sarah (Soft, clear)" },
  { value: "ErXwobaYiN019PkySvjV", label: "Antoni (Warm, steady)" },
  { value: "pNInz6obpgDQGcFmaJgB", label: "Adam (Deep, clear)" },
  { value: "TxGEqnHWrfWFTfGW9XjX", label: "Josh (Direct, energetic)" },
];

export const defaultCoreVoiceId = coreVoiceOptions[0].value;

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

export const layerTitles: Record<CoreLayerId, string> = {
  core: "Appearance",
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
