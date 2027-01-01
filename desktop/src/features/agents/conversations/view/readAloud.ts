import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { notify } from "@misty-ui/desktop";
import { create } from "zustand";
import { invoke } from "@api/native/invoke";
import { createDeviceSetting } from "@shared/lib/deviceSetting";
import { hasTauriInternals } from "@shared/platform/tauri";

export interface ReadAloudPrefs {
  /** Preferred voice name (empty means the device's default on-device voice). */
  voice: string;
  /** Speaking rate multiplier (0.6 to 2.0, default 1.0). */
  rate: number;
}

interface NativeReadAloudStatus {
  available: boolean;
  engine: string;
}

interface NativeReadAloudStatePayload {
  speaking: boolean;
  messageId: string;
  error?: string;
}

type ActiveBackend = "native" | "web" | null;

interface ReadAloudState {
  probed: boolean;
  nativeAvailable: boolean;
  webAvailable: boolean;
  available: boolean;
  speakingMessageId: string | null;
  speakingConversationId: string | null;
  backend: ActiveBackend;
}

const DEFAULT_PREFS: ReadAloudPrefs = { voice: "", rate: 1.0 };

function normalizePrefs(raw: unknown): ReadAloudPrefs {
  if (!raw || typeof raw !== "object") return { ...DEFAULT_PREFS };
  const record = raw as Record<string, unknown>;
  const voice = typeof record.voice === "string" ? record.voice.trim().slice(0, 80) : "";
  const rateRaw = typeof record.rate === "number" && Number.isFinite(record.rate) ? record.rate : 1;
  return { voice, rate: Math.min(2.0, Math.max(0.6, rateRaw)) };
}

const savedReadAloudPrefs = createDeviceSetting<ReadAloudPrefs>({
  scope: "read-aloud-prefs.v1",
  defaults: DEFAULT_PREFS,
  normalize: normalizePrefs,
});

export function getReadAloudPrefs(): ReadAloudPrefs {
  return savedReadAloudPrefs.getState().value;
}

export function setReadAloudPrefs(patch: Partial<ReadAloudPrefs>): void {
  savedReadAloudPrefs.getState().set((current) => normalizePrefs({ ...current, ...patch }));
}

export const useReadAloudStore = create<ReadAloudState>(() => ({
  probed: false,
  nativeAvailable: false,
  webAvailable: false,
  available: false,
  speakingMessageId: null,
  speakingConversationId: null,
  backend: null,
}));

const WEB_CHUNK_MAX_CHARS = 220;
let playbackGeneration = 0;
let probeStarted = false;
let nativeUnlisten: UnlistenFn | null = null;
let unloadWired = false;

function hasSpeechSynthesis(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.speechSynthesis !== "undefined" &&
    typeof window.SpeechSynthesisUtterance !== "undefined"
  );
}

/** Returns only voices installed locally on this device (never remote cloud voices). */
export function localWebVoices(): SpeechSynthesisVoice[] {
  if (!hasSpeechSynthesis()) return [];
  try {
    return window.speechSynthesis
      .getVoices()
      .filter((voice) => voice && voice.localService !== false);
  } catch {
    return [];
  }
}

function updateAvailability(
  partial: Partial<Pick<ReadAloudState, "nativeAvailable" | "webAvailable">>,
) {
  useReadAloudStore.setState((state) => {
    const nativeAvailable = partial.nativeAvailable ?? state.nativeAvailable;
    const webAvailable = partial.webAvailable ?? state.webAvailable;
    return {
      probed: true,
      nativeAvailable,
      webAvailable,
      available: nativeAvailable || webAvailable,
    };
  });
}

function wireUnloadAndNativeEvents() {
  if (!unloadWired && typeof window !== "undefined") {
    unloadWired = true;
    window.addEventListener("beforeunload", () => {
      void stopReadAloud();
    });
  }
  if (!nativeUnlisten && hasTauriInternals()) {
    void listen<NativeReadAloudStatePayload>("misty://read-aloud-state", (event) => {
      const payload = event.payload;
      const state = useReadAloudStore.getState();
      if (state.backend !== "native" && !payload.speaking) return;
      if (payload.speaking) {
        useReadAloudStore.setState({
          speakingMessageId: payload.messageId || state.speakingMessageId,
          backend: "native",
        });
      } else {
        if (state.backend === "native") {
          useReadAloudStore.setState({
            speakingMessageId: null,
            speakingConversationId: null,
            backend: null,
          });
        }
        if (payload.error) {
          notify({ tone: "error", message: payload.error });
        }
      }
    })
      .then((unlisten) => {
        nativeUnlisten = unlisten;
      })
      .catch(() => undefined);
  }
}

/**
 * Lazily discovers on-device speech availability (local Web Speech voices and/or native OS speech
 * engine via Tauri). Safe to call repeatedly.
 */
export function ensureReadAloudProbed(): void {
  if (probeStarted) return;
  probeStarted = true;
  wireUnloadAndNativeEvents();

  if (hasSpeechSynthesis()) {
    const checkWeb = () => {
      const voices = localWebVoices();
      const webAvailable = voices.length > 0;
      const prev = useReadAloudStore.getState();
      updateAvailability({ webAvailable });
      // Stop active web playback if the voice became unavailable.
      if (!webAvailable && prev.backend === "web" && prev.speakingMessageId) {
        void stopReadAloud();
      }
    };
    checkWeb();
    try {
      window.speechSynthesis.addEventListener?.("voiceschanged", checkWeb);
    } catch {
      // Some webviews expose only onvoiceschanged.
      window.speechSynthesis.onvoiceschanged = checkWeb;
    }
  } else {
    updateAvailability({ webAvailable: false });
  }

  if (hasTauriInternals()) {
    void invoke<NativeReadAloudStatus>("read_aloud_status")
      .then((status) => {
        updateAvailability({ nativeAvailable: Boolean(status?.available) });
      })
      .catch(() => {
        updateAvailability({ nativeAvailable: false });
      });
  }
}

/**
 * Converts a Markdown assistant reply into natural spoken plain text:
 * - Skips fenced code blocks, Mermaid/diagram blocks, and raw HTML/SVG blocks
 * - Strips headings, list bullets, table borders, emphasis markers, and raw URLs
 * - Keeps link labels and short inline code identifiers so sentences read smoothly
 */
export function markdownToSpokenText(markdown: string): string {
  if (!markdown) return "";
  let text = markdown.replace(/\r\n?/g, "\n");

  // Drop fenced code blocks (including ```mermaid, ```diff, ~~~ blocks).
  text = text.replace(/^[ \t]*(`{3,}|~{3,})[^\n]*\n[\s\S]*?^[ \t]*\1[ \t]*$/gm, "\n");
  // Drop unclosed trailing fenced blocks just in case.
  text = text.replace(/^[ \t]*(`{3,}|~{3,})[^\n]*\n[\s\S]*$/gm, "\n");

  // Drop SVG and script/style HTML blocks.
  text = text.replace(/<(svg|style|script)\b[\s\S]*?<\/\1>/gi, "\n");
  // Strip remaining HTML tags.
  text = text.replace(/<\/?[a-zA-Z][^>\n]*>/g, " ");

  // Images: keep meaningful alt text, drop URL.
  text = text.replace(/!\[([^\]]*)\]\([^)]*\)/g, (_, alt: string) => alt.trim());
  // Markdown links: keep visible label, drop URL.
  text = text.replace(/\[([^\]]+)\]\([^)]*\)/g, "$1");
  // Reference-style links: [label][ref] -> label.
  text = text.replace(/\[([^\]]+)\]\[[^\]]*\]/g, "$1");
  // Drop reference link definitions.
  text = text.replace(/^[ \t]*\[[^\]]+\]:[ \t]+\S+.*$/gm, "");
  // Drop bare HTTP/HTTPS/file URLs so long links aren't spelled out character by character.
  text = text.replace(/\b(?:https?|file):\/\/[^\s<>)\]]+/gi, "");

  // Drop Markdown table alignment rows and replace cell pipes with natural pauses.
  text = text.replace(
    /^[ \t]*\|?(?:[ \t]*:?-{3,}:?[ \t]*\|)+[ \t]*:?-{3,}:?[ \t]*\|?[ \t]*$/gm,
    "",
  );
  text = text.replace(/^[ \t]*\|(.+)\|[ \t]*$/gm, (_, row: string) =>
    row
      .split("|")
      .map((cell) => cell.trim())
      .filter(Boolean)
      .join(", "),
  );

  // Strip horizontal rules.
  text = text.replace(/^[ \t]*(?:[-*_][ \t]*){3,}$/gm, "\n");
  // Strip headings, blockquotes, task checkboxes, and list markers.
  text = text.replace(/^[ \t]*#{1,6}[ \t]+/gm, "");
  text = text.replace(/^[ \t]*>+[ \t]?/gm, "");
  text = text.replace(/^[ \t]*(?:[-*+]|\d+[.)])[ \t]+(?:\[[ xX]\][ \t]+)?/gm, "");

  // Unwrap inline code spans while keeping short readable tokens.
  text = text.replace(/`([^`\n]+)`/g, "$1");
  // Strip bold, italic, and strikethrough markers.
  text = text.replace(/(\*\*|__)(.*?)\1/g, "$2");
  text = text.replace(/~~(.*?)~~/g, "$1");
  text = text.replace(/(?<!\w)[*_]([^*\n_]+)[*_](?!\w)/g, "$1");

  // Unescape simple backslash escapes.
  text = text.replace(/\\([\\`*_{}[\]()#+\-.!])/g, "$1");

  // Normalize blank lines into clean paragraph pauses and collapse extra spaces.
  return text
    .split(/\n+/)
    .map((line) => line.replace(/\s+/g, " ").trim())
    .filter(Boolean)
    .join(". ")
    .replace(/([.!?])\.\s*/g, "$1 ")
    .replace(/\s+/g, " ")
    .trim();
}

function splitForWebSpeech(text: string): string[] {
  const chunks: string[] = [];
  let current = "";
  const sentences = text.split(/(?<=[.!?])\s+/);
  for (const sentence of sentences) {
    if (!sentence.trim()) continue;
    if (sentence.length > WEB_CHUNK_MAX_CHARS) {
      if (current) {
        chunks.push(current);
        current = "";
      }
      const words = sentence.split(/\s+/);
      let piece = "";
      for (const word of words) {
        const next = piece ? `${piece} ${word}` : word;
        if (next.length > WEB_CHUNK_MAX_CHARS && piece) {
          chunks.push(piece);
          piece = word;
        } else {
          piece = next;
        }
      }
      if (piece) chunks.push(piece);
      continue;
    }
    const candidate = current ? `${current} ${sentence}` : sentence;
    if (candidate.length > WEB_CHUNK_MAX_CHARS && current) {
      chunks.push(current);
      current = sentence;
    } else {
      current = candidate;
    }
  }
  if (current) chunks.push(current);
  return chunks;
}

function pickLocalVoice(preferredName: string): SpeechSynthesisVoice | undefined {
  const voices = localWebVoices();
  if (!voices.length) return undefined;
  if (preferredName) {
    const exact = voices.find((v) => v.name === preferredName);
    if (exact) return exact;
  }
  const lang = (typeof navigator !== "undefined" && navigator.language) || "en";
  const prefix = lang.split("-")[0]?.toLowerCase() ?? "en";
  return (
    voices.find((v) => v.default && v.lang.toLowerCase().startsWith(prefix)) ??
    voices.find((v) => v.lang.toLowerCase() === lang.toLowerCase()) ??
    voices.find((v) => v.lang.toLowerCase().startsWith(prefix)) ??
    voices.find((v) => v.default) ??
    voices[0]
  );
}

function speakWithWebSpeech(
  messageId: string,
  conversationId: string | undefined,
  spokenText: string,
  gen: number,
): boolean {
  const voice = pickLocalVoice(getReadAloudPrefs().voice);
  if (!hasSpeechSynthesis() || !voice) return false;

  const chunks = splitForWebSpeech(spokenText);
  if (!chunks.length) return false;

  const { rate } = getReadAloudPrefs();
  try {
    window.speechSynthesis.cancel();
  } catch {
    return false;
  }

  useReadAloudStore.setState({
    speakingMessageId: messageId,
    speakingConversationId: conversationId ?? null,
    backend: "web",
  });

  const playNext = (index: number) => {
    if (playbackGeneration !== gen) return;
    if (index >= chunks.length) {
      if (playbackGeneration === gen) {
        useReadAloudStore.setState({
          speakingMessageId: null,
          speakingConversationId: null,
          backend: null,
        });
      }
      return;
    }
    const utterance = new SpeechSynthesisUtterance(chunks[index]!);
    utterance.voice = voice;
    utterance.lang = voice.lang;
    utterance.rate = rate;
    utterance.onend = () => playNext(index + 1);
    utterance.onerror = (event) => {
      if (playbackGeneration !== gen) return;
      const err = (event as SpeechSynthesisErrorEvent | undefined)?.error;
      useReadAloudStore.setState({
        speakingMessageId: null,
        speakingConversationId: null,
        backend: null,
      });
      if (err && err !== "canceled" && err !== "interrupted") {
        notify({ tone: "error", message: `Couldn’t read reply aloud (${err}).` });
      }
    };
    window.speechSynthesis.speak(utterance);
  };

  playNext(0);
  return true;
}

/** Immediately stops any active read-aloud playback across both native and Web Speech backends. */
export async function stopReadAloud(): Promise<void> {
  playbackGeneration += 1;
  const previous = useReadAloudStore.getState();
  useReadAloudStore.setState({
    speakingMessageId: null,
    speakingConversationId: null,
    backend: null,
  });
  if (hasSpeechSynthesis()) {
    try {
      window.speechSynthesis.cancel();
    } catch {
      // Ignore WebView speechSynthesis cancel errors.
    }
  }
  if (previous.backend === "native" && hasTauriInternals()) {
    await invoke<void>("read_aloud_stop").catch(() => undefined);
  }
}

/** Stops playback if the active reply belongs to `conversationId`. */
export function stopReadAloudForConversation(conversationId: string | undefined): void {
  if (!conversationId) return;
  const state = useReadAloudStore.getState();
  if (state.speakingMessageId && state.speakingConversationId === conversationId) {
    void stopReadAloud();
  }
}

/**
 * Toggles on-device read-aloud playback for a completed assistant reply.
 * Only one reply plays at a time; starting another automatically stops the previous one.
 */
export async function toggleReadAloud(input: {
  messageId: string;
  conversationId?: string;
  text: string;
}): Promise<void> {
  ensureReadAloudProbed();
  const current = useReadAloudStore.getState();
  if (current.speakingMessageId === input.messageId) {
    await stopReadAloud();
    return;
  }

  await stopReadAloud();
  const spoken = markdownToSpokenText(input.text);
  if (!spoken) {
    notify({ message: "Nothing to read aloud in this reply." });
    return;
  }

  const gen = ++playbackGeneration;
  const prefs = getReadAloudPrefs();
  const latest = useReadAloudStore.getState();

  // Prefer the native OS on-device speech engine in desktop CEF where Web Speech voices can be flaky.
  if (latest.nativeAvailable && hasTauriInternals()) {
    useReadAloudStore.setState({
      speakingMessageId: input.messageId,
      speakingConversationId: input.conversationId ?? null,
      backend: "native",
    });
    try {
      await invoke<void>("read_aloud_speak", {
        messageId: input.messageId,
        text: spoken,
        voice: prefs.voice || null,
        rate: prefs.rate,
      });
      return;
    } catch (cause) {
      if (playbackGeneration !== gen) return;
      useReadAloudStore.setState({
        speakingMessageId: null,
        speakingConversationId: null,
        backend: null,
      });
      // Fall back to local Web Speech if available before reporting an error.
      if (speakWithWebSpeech(input.messageId, input.conversationId, spoken, gen)) {
        return;
      }
      const detail =
        cause instanceof Error ? cause.message : typeof cause === "string" ? cause : "";
      notify({
        tone: "error",
        message: detail || "No on-device voice is available to read this reply aloud.",
      });
      return;
    }
  }

  if (speakWithWebSpeech(input.messageId, input.conversationId, spoken, gen)) {
    return;
  }

  notify({
    tone: "error",
    message: "No on-device voice is available on this computer.",
  });
}

export function useReadAloudAvailable(): boolean {
  return useReadAloudStore((state) => state.available);
}

export function useIsReadingMessage(messageId: string): boolean {
  return useReadAloudStore((state) => state.speakingMessageId === messageId);
}
