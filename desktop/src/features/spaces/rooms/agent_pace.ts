import { create } from "zustand";
import type { AvatarTone } from "@misty/ui";
import { personTone } from "@/shared/lib/person_tone";

export type AgentPaceMode = "human" | "fast";

export interface ActiveAgentWork {
  agentId: string;
  name: string;
  tone: AvatarTone;
  detail: string;
  target?: {
    kind: "docs" | "sheets" | "slides" | "page" | "whiteboard";
    cell?: string;
    slide?: number;
    caret?: { page: number; x: number; y: number; h: number } | null;
  };
  startedAt: number;
}

const STORAGE_KEY = "misty.agent_pace_mode";

function readInitialMode(): AgentPaceMode {
  try {
    return window.localStorage.getItem(STORAGE_KEY) === "fast" ? "fast" : "human";
  } catch {
    return "human";
  }
}

const fastListeners = new Set<() => void>();

interface AgentPaceState {
  mode: AgentPaceMode;
  activeByArtifact: Record<string, ActiveAgentWork[]>;
  setMode(mode: AgentPaceMode): void;
  toggleMode(): void;
  beginWork(
    artifactId: string,
    work: Omit<ActiveAgentWork, "tone" | "startedAt"> & { tone?: AvatarTone },
  ): void;
  updateWork(
    artifactId: string,
    agentId: string,
    patch: Partial<Pick<ActiveAgentWork, "detail" | "target">>,
  ): void;
  endWork(artifactId: string, agentId: string): void;
}

export const useAgentPaceStore = create<AgentPaceState>((set, get) => ({
  mode: readInitialMode(),
  activeByArtifact: {},
  setMode(mode) {
    try {
      window.localStorage.setItem(STORAGE_KEY, mode);
    } catch {
      // ignore storage errors
    }
    set({ mode });
    if (mode === "fast") {
      for (const wake of fastListeners) wake();
    }
  },
  toggleMode() {
    get().setMode(get().mode === "human" ? "fast" : "human");
  },
  beginWork(artifactId, work) {
    const entry: ActiveAgentWork = {
      ...work,
      tone: work.tone ?? personTone(work.agentId),
      startedAt: Date.now(),
    };
    set((state) => {
      const existing = (state.activeByArtifact[artifactId] ?? []).filter(
        (w) => w.agentId !== work.agentId,
      );
      return {
        activeByArtifact: {
          ...state.activeByArtifact,
          [artifactId]: [...existing, entry],
        },
      };
    });
  },
  updateWork(artifactId, agentId, patch) {
    set((state) => {
      const list = state.activeByArtifact[artifactId];
      if (!list?.length) return state;
      return {
        activeByArtifact: {
          ...state.activeByArtifact,
          [artifactId]: list.map((w) => (w.agentId === agentId ? { ...w, ...patch } : w)),
        },
      };
    });
  },
  endWork(artifactId, agentId) {
    set((state) => {
      const list = (state.activeByArtifact[artifactId] ?? []).filter((w) => w.agentId !== agentId);
      const next = { ...state.activeByArtifact };
      if (list.length) next[artifactId] = list;
      else delete next[artifactId];
      return { activeByArtifact: next };
    });
  },
}));

export function isFastForward(): boolean {
  return useAgentPaceStore.getState().mode === "fast";
}

/**
 * Sleeps for `ms` in human-pace mode, or resolves immediately if Fast Forward is on.
 * If the user toggles Fast Forward while sleeping, resolves immediately mid-flight.
 */
export function paceWait(ms: number): Promise<void> {
  if (ms <= 0 || isFastForward()) return Promise.resolve();
  return new Promise((resolve) => {
    let settled = false;
    const finish = () => {
      if (settled) return;
      settled = true;
      window.clearTimeout(timer);
      fastListeners.delete(finish);
      resolve();
    };
    const timer = window.setTimeout(finish, ms);
    fastListeners.add(finish);
  });
}

export interface TextChunk {
  text: string;
  pauseMs: number;
}

/**
 * Splits text into natural word/phrase chunks for human-like streaming in docs and pages.
 * Dynamically scales chunk size so total animation stays under `maxTotalMs` (default 2.4s).
 */
export function paceTextChunks(text: string, maxTotalMs = 2400): TextChunk[] {
  if (!text) return [];
  if (isFastForward()) return [{ text, pauseMs: 0 }];
  // Split preserving whitespace so concatenation reproduces `text` verbatim.
  const tokens = text.match(/\S+\s*|\s+/g) ?? [text];
  const baseStepMs = 55;
  const maxSteps = Math.max(1, Math.floor(maxTotalMs / baseStepMs));
  const groupSize = Math.max(1, Math.ceil(tokens.length / maxSteps));
  const chunks: TextChunk[] = [];
  for (let i = 0; i < tokens.length; i += groupSize) {
    const piece = tokens.slice(i, i + groupSize).join("");
    const endsSentence = /[.!?\n]\s*$/.test(piece);
    const endsClause = /[,;:]\s*$/.test(piece);
    const jitter = ((i * 17) % 19) - 9; // deterministic subtle variation (-9..+9ms)
    const pauseMs = Math.max(20, (endsSentence ? 120 : endsClause ? 80 : baseStepMs) + jitter);
    chunks.push({ text: piece, pauseMs });
  }
  return chunks;
}

/**
 * Extracts an artifact ID from a workspace tab route (e.g. `/spaces/:s/docs/:id`, `/sheets/:id`, `/slides/:id`, `/canvas/:id`, `/whiteboard/:id`).
 */
export function artifactIdFromRoute(route: string | undefined): string | null {
  if (!route) return null;
  const match = /\/spaces\/[^/]+\/(?:docs|sheets|slides|canvas|whiteboard)\/([^/?#]+)/.exec(route);
  return match?.[1] ? decodeURIComponent(match[1]) : null;
}
