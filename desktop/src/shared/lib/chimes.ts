import type { NotificationSeverity } from "@misty/work/notices/phone_notices";

/** 11 distinct Web Audio synthesized chimes. */
export const CHIME_IDS = [
  "chime",
  "bell",
  "marimba",
  "glass",
  "pluck",
  "ping",
  "chord",
  "drop",
  "pulse",
  "spark",
  "soft_knock",
] as const;

export type ChimeId = (typeof CHIME_IDS)[number];
export type SoundId = ChimeId;
export type SoundChoice = ChimeId | "none";

export const CHIME_OPTIONS: ReadonlyArray<{ value: SoundChoice; label: string }> = [
  { value: "chime", label: "Chime" },
  { value: "bell", label: "Bell" },
  { value: "marimba", label: "Marimba" },
  { value: "glass", label: "Glass" },
  { value: "pluck", label: "Pluck" },
  { value: "ping", label: "Ping" },
  { value: "chord", label: "Chord" },
  { value: "drop", label: "Drop" },
  { value: "pulse", label: "Pulse" },
  { value: "spark", label: "Spark" },
  { value: "soft_knock", label: "Soft knock" },
  { value: "none", label: "None" },
];

export const DEFAULT_SEVERITY_SOUNDS: Record<NotificationSeverity, SoundChoice> = {
  needs_action: "chime",
  failure: "chime",
  done: "spark",
  info: "spark",
};

const VALID_SOUNDS = new Set<string>([...CHIME_IDS, "none"]);

export function isSoundChoice(value: unknown): value is SoundChoice {
  return typeof value === "string" && VALID_SOUNDS.has(value);
}

let sharedContext: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === "undefined") return null;
  const Ctor =
    window.AudioContext ??
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!Ctor) return null;
  try {
    if (!sharedContext || sharedContext.state === "closed") {
      sharedContext = new Ctor();
    }
    return sharedContext;
  } catch {
    return null;
  }
}

interface ToneSpec {
  freq: number;
  endFreq?: number;
  delay: number;
  duration: number;
  type: OscillatorType;
  gain: number;
  attack?: number;
  filterHz?: number;
}

const CHIME_RECIPES: Record<ChimeId, readonly ToneSpec[]> = {
  // Warm ascending fifth chime (C5 -> G5 with soft harmonic overtone)
  chime: [
    { freq: 523.25, delay: 0, duration: 0.34, type: "sine", gain: 0.45 },
    { freq: 1046.5, delay: 0, duration: 0.22, type: "sine", gain: 0.14 },
    { freq: 783.99, delay: 0.11, duration: 0.42, type: "sine", gain: 0.5 },
    { freq: 1567.98, delay: 0.11, duration: 0.28, type: "sine", gain: 0.12 },
  ],
  // Bright metallic bell with gentle inharmonic partials
  bell: [
    { freq: 880, delay: 0, duration: 0.55, type: "sine", gain: 0.45 },
    { freq: 1760, delay: 0, duration: 0.36, type: "sine", gain: 0.22 },
    { freq: 2428, delay: 0, duration: 0.24, type: "sine", gain: 0.1 },
    { freq: 3520, delay: 0.005, duration: 0.14, type: "triangle", gain: 0.06 },
  ],
  // Woody mallet two-note cadence (F5 -> A5)
  marimba: [
    { freq: 698.46, delay: 0, duration: 0.16, type: "triangle", gain: 0.55, filterHz: 1800 },
    { freq: 2793.83, delay: 0, duration: 0.04, type: "sine", gain: 0.15 },
    { freq: 880, delay: 0.12, duration: 0.22, type: "triangle", gain: 0.55, filterHz: 2000 },
    { freq: 3520, delay: 0.12, duration: 0.04, type: "sine", gain: 0.12 },
  ],
  // Crystalline high glass ping (E6 + B6)
  glass: [
    { freq: 1318.51, delay: 0, duration: 0.48, type: "sine", gain: 0.36 },
    { freq: 1975.53, delay: 0.03, duration: 0.44, type: "sine", gain: 0.24 },
    { freq: 2637.02, delay: 0.05, duration: 0.3, type: "sine", gain: 0.1 },
  ],
  // Gentle acoustic string pluck (D5 -> A5)
  pluck: [
    { freq: 587.33, delay: 0, duration: 0.22, type: "sawtooth", gain: 0.3, filterHz: 1400 },
    { freq: 880, delay: 0.09, duration: 0.28, type: "triangle", gain: 0.42, filterHz: 1800 },
  ],
  // Clean sonar-like soft sine ping with octave halo
  ping: [
    { freq: 987.77, delay: 0, duration: 0.38, type: "sine", gain: 0.48 },
    { freq: 1975.53, delay: 0, duration: 0.18, type: "sine", gain: 0.12 },
  ],
  // Lush major-9th arpeggiated warm chord shimmer (C5-E5-G5-D6)
  chord: [
    { freq: 523.25, delay: 0, duration: 0.48, type: "sine", gain: 0.32 },
    { freq: 659.25, delay: 0.045, duration: 0.46, type: "sine", gain: 0.28 },
    { freq: 783.99, delay: 0.09, duration: 0.44, type: "sine", gain: 0.26 },
    { freq: 1174.66, delay: 0.135, duration: 0.42, type: "sine", gain: 0.18 },
  ],
  // Playful upward pitch-swept water droplet pop
  drop: [
    { freq: 420, endFreq: 980, delay: 0, duration: 0.14, type: "sine", gain: 0.5, attack: 0.004 },
    {
      freq: 980,
      endFreq: 1240,
      delay: 0.09,
      duration: 0.12,
      type: "sine",
      gain: 0.28,
      attack: 0.004,
    },
  ],
  // Distinct two-beat low-mid alert pulse (clear for failures without harshness)
  pulse: [
    {
      freq: 392,
      endFreq: 349.23,
      delay: 0,
      duration: 0.17,
      type: "triangle",
      gain: 0.5,
      filterHz: 1200,
    },
    {
      freq: 329.63,
      endFreq: 293.66,
      delay: 0.19,
      duration: 0.26,
      type: "triangle",
      gain: 0.5,
      filterHz: 1100,
    },
  ],
  // Crisp three-note rising celebratory sparkle (G5 -> B5 -> D6)
  spark: [
    { freq: 783.99, delay: 0, duration: 0.16, type: "sine", gain: 0.38 },
    { freq: 987.77, delay: 0.08, duration: 0.18, type: "sine", gain: 0.4 },
    { freq: 1174.66, delay: 0.16, duration: 0.34, type: "sine", gain: 0.44 },
    { freq: 2349.32, delay: 0.16, duration: 0.2, type: "sine", gain: 0.1 },
  ],
  // Subtle muted wooden double-tap (unobtrusive for info notices)
  soft_knock: [
    {
      freq: 260,
      endFreq: 165,
      delay: 0,
      duration: 0.075,
      type: "triangle",
      gain: 0.45,
      attack: 0.003,
      filterHz: 700,
    },
    {
      freq: 310,
      endFreq: 195,
      delay: 0.095,
      duration: 0.085,
      type: "triangle",
      gain: 0.38,
      attack: 0.003,
      filterHz: 750,
    },
  ],
};

export interface PlayChimeOptions {
  /** Gain multiplier in [0, 1]. Defaults to 0.35. */
  volume?: number;
  /** Optional abort signal to stop playback early. */
  signal?: AbortSignal;
}

/**
 * Synthesizes and plays one of the 11 notification chimes using Web Audio API.
 * Safe in headless/test environments and when AudioContext is suspended; never throws.
 */
export async function playChime(id: SoundChoice, options: PlayChimeOptions = {}): Promise<void> {
  if (id === "none" || options.signal?.aborted) return;
  const recipe = CHIME_RECIPES[id];
  if (!recipe) return;

  const ctx = getAudioContext();
  if (!ctx) return;

  try {
    if (ctx.state === "suspended") {
      await ctx.resume().catch(() => undefined);
    }
    if (ctx.state !== "running" || options.signal?.aborted) return;

    const volume = Math.min(1, Math.max(0, options.volume ?? 0.35));
    if (volume <= 0) return;

    const now = ctx.currentTime + 0.01;
    const master = ctx.createGain();
    master.gain.setValueAtTime(volume, now);
    master.connect(ctx.destination);

    const activeOscillators: OscillatorNode[] = [];
    let totalSeconds = 0;

    for (const tone of recipe) {
      const start = now + tone.delay;
      const attack = Math.min(tone.attack ?? 0.008, tone.duration * 0.4);
      const end = start + tone.duration;
      totalSeconds = Math.max(totalSeconds, tone.delay + tone.duration);

      const osc = ctx.createOscillator();
      osc.type = tone.type;
      osc.frequency.setValueAtTime(tone.freq, start);
      if (tone.endFreq !== undefined) {
        osc.frequency.exponentialRampToValueAtTime(Math.max(20, tone.endFreq), end);
      }

      const env = ctx.createGain();
      env.gain.setValueAtTime(0.0001, start);
      env.gain.linearRampToValueAtTime(Math.max(0.0002, tone.gain), start + attack);
      env.gain.exponentialRampToValueAtTime(0.0001, end);

      if (tone.filterHz) {
        const filter = ctx.createBiquadFilter();
        filter.type = "lowpass";
        filter.frequency.setValueAtTime(tone.filterHz, start);
        osc.connect(filter);
        filter.connect(env);
      } else {
        osc.connect(env);
      }

      env.connect(master);
      osc.start(start);
      osc.stop(end + 0.02);
      activeOscillators.push(osc);
    }

    await new Promise<void>((resolve) => {
      let finished = false;
      const cleanup = () => {
        if (finished) return;
        finished = true;
        options.signal?.removeEventListener("abort", onAbort);
        window.clearTimeout(timer);
        try {
          master.disconnect();
        } catch {}
        resolve();
      };
      const onAbort = () => {
        try {
          const stopAt = ctx.currentTime + 0.015;
          master.gain.cancelScheduledValues(ctx.currentTime);
          master.gain.linearRampToValueAtTime(0.0001, stopAt);
          for (const osc of activeOscillators) {
            try {
              osc.stop(stopAt + 0.005);
            } catch {}
          }
        } catch {}
        cleanup();
      };
      const timer = window.setTimeout(cleanup, Math.ceil((totalSeconds + 0.05) * 1000));
      options.signal?.addEventListener("abort", onAbort, { once: true });
    });
  } catch {
    // Never propagate Web Audio failures into notification or settings paths.
  }
}
