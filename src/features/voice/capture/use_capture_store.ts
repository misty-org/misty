import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { create } from "zustand";
import { LocalTranscriber } from "@/features/voice/local_transcriber";
import type { Channel as LiveChannel } from "@/features/voice/transcript/segment";
import {
  captureAPI,
  type VoiceNoteMode,
  type VoiceSourceKind,
  type VoiceTurn,
} from "./capture_api";
import { savedTurns } from "./transcript_turns";

interface CaptureSource {
  kind: Exclude<VoiceSourceKind, "tab">;
  title: string;
  url?: string;
  pids?: number[];
  mic: boolean;
}

type Phase = "idle" | "starting" | "live" | "saving" | "done" | "working";

interface CaptureStore {
  phase: Phase;
  title: string;
  source?: CaptureSource;
  muted: boolean;
  turns: VoiceTurn[];
  speakers: Record<string, string>;
  notes: string;
  transcriptId?: string;
  noteId?: string;
  noteSpaceId?: string;
  notice?: string;
  start(source: CaptureSource, language: string): Promise<void>;
  toggleMute(): Promise<void>;
  stop(): Promise<void>;
  rename(speaker: string, name: string): void;
  setNotes(notes: string): void;
  makeNote(mode: VoiceNoteMode): Promise<void>;
  show(transcript: {
    id: string;
    title: string;
    turns: VoiceTurn[];
    speakers: Record<string, string>;
  }): void;
  close(): void;
}

interface Running {
  live: LocalTranscriber;
  sessions: Set<number>;
  native: boolean;
  startedAt: number;
  language: string;
  unlisten: Promise<UnlistenFn>[];
}

let running: Running | undefined;

const message = (error: unknown, fallback: string) =>
  error instanceof Error && error.message ? error.message : fallback;

async function release(current: Running) {
  await Promise.allSettled([current.native ? invoke("voice_capture_stop") : undefined]);
  for (const remove of current.unlisten) void remove.then((fn) => fn());
}

export const useCaptureStore = create<CaptureStore>((set, get) => ({
  phase: "idle",
  title: "",
  muted: false,
  turns: [],
  speakers: {},
  notes: "",

  async start(source, language) {
    if (get().phase === "starting" || get().phase === "live") return;
    set({
      phase: "starting",
      title: source.title,
      source,
      muted: false,
      turns: [],
      speakers: {},
      notes: "",
      transcriptId: undefined,
      noteId: undefined,
      noteSpaceId: undefined,
      notice: undefined,
    });
    const channels: LiveChannel[] =
      source.kind === "mic" ? ["mic"] : source.mic ? ["mic", "system"] : ["system"];
    const live = new LocalTranscriber({
      onChange: (transcript) => set({ turns: savedTurns(transcript.turns()) }),
      onNotice: (notice) => set({ notice }),
    });
    const current: Running = {
      live,
      sessions: new Set(),
      native: false,
      startedAt: Date.now(),
      language,
      unlisten: [],
    };
    running = current;
    current.unlisten.push(
      listen<{ session: number; channel: LiveChannel; pcm: string }>(
        "misty://capture-audio",
        ({ payload }) => {
          if (current.sessions.has(payload.session)) live.pushBase64(payload.channel, payload.pcm);
        },
      ),
      listen<{ session: number; error?: string; notice?: string }>(
        "misty://capture-state",
        ({ payload }) => {
          const notice = payload.error || payload.notice;
          if (current.sessions.has(payload.session) && notice) set({ notice });
        },
      ),
    );
    try {
      const hearsOther = source.kind === "system" || source.kind === "app";
      if (source.mic || source.kind === "mic" || hearsOther) {
        current.native = true;
        const session = await invoke<number>("voice_capture_start", {
          request: {
            mic: source.mic || source.kind === "mic",
            system: source.kind === "system",
            pids: source.pids ?? [],
          },
        });
        current.sessions.add(session);
      }
      await live.connect({ channels });
      if (running === current) set({ phase: "live" });
    } catch (error) {
      await release(current);
      live.close();
      if (running === current) running = undefined;
      set({ phase: "idle", notice: message(error, "Listening couldn't start.") });
    }
  },

  async toggleMute() {
    const muted = !get().muted;
    if (!running?.native || !get().source?.mic) return;
    try {
      await invoke("voice_capture_mute", { muted });
      set({ muted });
    } catch {
      set({ notice: muted ? "Couldn't mute the microphone." : "Couldn't unmute the microphone." });
    }
  },

  async stop() {
    const current = running;
    if (!current || get().phase !== "live") return;
    running = undefined;
    set({ phase: "saving" });
    try {
      await release(current);
      await current.live.finish();
    } catch {
      set({ phase: "idle", notice: "Couldn't finish the recording. Try again." });
      return;
    }
    const turns = savedTurns(current.live.transcript.turns());
    const { source, title, speakers } = get();
    if (!turns.length || !source) {
      set({ phase: "idle", turns: [], notice: "Nothing was heard." });
      return;
    }
    try {
      const saved = await captureAPI.save({
        title,
        language: current.language === "auto" ? "" : current.language,
        turns,
        speakers,
        source: { kind: source.kind, url: source.url, title: source.title },
        duration_ms: Date.now() - current.startedAt,
      });
      set({ phase: "done", turns, transcriptId: saved.id });
    } catch (error) {
      set({ phase: "done", turns, notice: message(error, "The transcript couldn't be saved.") });
    }
  },

  rename(speaker, name) {
    const speakers = { ...get().speakers };
    if (name.trim() && name.trim() !== speaker) speakers[speaker] = name.trim().slice(0, 80);
    else delete speakers[speaker];
    set({ speakers });
    const id = get().transcriptId;
    if (id)
      void captureAPI
        .renameSpeakers(id, speakers)
        .catch(() => set({ notice: "The name couldn't be saved." }));
  },

  setNotes: (notes) => set({ notes }),

  async makeNote(mode) {
    const { transcriptId, notes, noteId } = get();
    if (!transcriptId || get().phase === "working") return;
    set({ phase: "working", notice: undefined });
    try {
      const result = await captureAPI.notes(transcriptId, {
        mode,
        user_notes: notes || undefined,
        note_id: noteId,
      });
      set({
        phase: "done",
        noteId: result.note_id,
        noteSpaceId: result.space_id || get().noteSpaceId,
        title: result.title,
      });
    } catch (error) {
      set({ phase: "done", notice: message(error, "The note couldn't be made.") });
    }
  },

  show(transcript) {
    set({
      phase: "done",
      title: transcript.title,
      source: undefined,
      turns: transcript.turns,
      speakers: transcript.speakers,
      notes: "",
      transcriptId: transcript.id,
      noteId: undefined,
      noteSpaceId: undefined,
      notice: undefined,
      muted: false,
    });
  },

  close() {
    const current = running;
    running = undefined;
    if (current) {
      void release(current);
      current.live.close();
    }
    set({
      phase: "idle",
      turns: [],
      notes: "",
      transcriptId: undefined,
      noteId: undefined,
      notice: undefined,
    });
  },
}));
