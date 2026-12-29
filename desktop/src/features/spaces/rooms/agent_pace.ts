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

/**
 * Extracts an artifact ID from a workspace tab route (e.g. `/spaces/:s/docs/:id`, `/sheets/:id`, `/slides/:id`, `/canvas/:id`, `/whiteboard/:id`).
 */
export function artifactIdFromRoute(route: string | undefined): string | null {
  if (!route) return null;
  const match = /\/spaces\/[^/]+\/(?:docs|sheets|slides|canvas|whiteboard)\/([^/?#]+)/.exec(route);
  return match?.[1] ? decodeURIComponent(match[1]) : null;
}
