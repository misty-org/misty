import { create } from "zustand";
import type { ArtifactFindOptions } from "./artifact_text_replace";

interface ArtifactTextFindState {
  key: string;
  replace: boolean;
  seed: string;
  request: number;
  open(spaceId: string, artifactId: string, replace?: boolean, seed?: string): void;
  close(spaceId?: string, artifactId?: string): void;
}

export const artifactTextFindKey = (spaceId: string, artifactId: string) =>
  `${spaceId}:${artifactId}`;

export const useArtifactTextFindStore = create<ArtifactTextFindState>((set) => ({
  key: "",
  replace: false,
  seed: "",
  request: 0,
  open: (spaceId, artifactId, replace = false, seed = "") =>
    set((state) => ({
      key: artifactTextFindKey(spaceId, artifactId),
      replace,
      seed,
      request: state.request + 1,
    })),
  close: (spaceId, artifactId) =>
    set((state) => {
      if (spaceId && artifactId && state.key !== artifactTextFindKey(spaceId, artifactId)) {
        return state;
      }
      return { key: "", replace: false, seed: "" };
    }),
}));

export function openArtifactTextFind(
  spaceId: string,
  artifactId: string,
  replace = false,
  seed = "",
) {
  useArtifactTextFindStore.getState().open(spaceId, artifactId, replace, seed);
}

/** Per-artifact find/replace session kept across version-bump remounts. */
export interface ArtifactTextSession {
  query: string;
  replacement: string;
  replacing: boolean;
  options: ArtifactFindOptions;
  current: number;
  nextOffset: number | null;
  focusField: "find" | "replace" | null;
  undoStack: string[];
  redoStack: string[];
  ownVersions: Set<number>;
  saveChain: Promise<void>;
  latestText?: string;
}

const sessions = new Map<string, ArtifactTextSession>();
const MAX_SESSIONS = 32;

export function getArtifactTextSession(spaceId: string, artifactId: string): ArtifactTextSession {
  const key = artifactTextFindKey(spaceId, artifactId);
  let session = sessions.get(key);
  if (!session) {
    session = {
      query: "",
      replacement: "",
      replacing: false,
      options: { caseSensitive: false, wholeWord: false, regexp: false },
      current: 0,
      nextOffset: null,
      focusField: null,
      undoStack: [],
      redoStack: [],
      ownVersions: new Set<number>(),
      saveChain: Promise.resolve(),
    };
    sessions.set(key, session);
    if (sessions.size > MAX_SESSIONS) {
      const oldest = sessions.keys().next().value;
      if (oldest) sessions.delete(oldest);
    }
  }
  return session;
}

/** Keeps our own just-saved version text in memory so version bumps don't flash a reload. */
const ownSavedText = new Map<string, { version: number; text: string }>();
const MAX_OWN_SAVED = 32;

export function rememberOwnArtifactText(
  spaceId: string,
  artifactId: string,
  version: number,
  text: string,
) {
  const key = artifactTextFindKey(spaceId, artifactId);
  ownSavedText.delete(key);
  ownSavedText.set(key, { version, text });
  if (ownSavedText.size > MAX_OWN_SAVED) {
    const oldest = ownSavedText.keys().next().value;
    if (oldest) ownSavedText.delete(oldest);
  }
}

export function readOwnArtifactText(
  spaceId: string,
  artifactId: string,
  version: number,
): string | undefined {
  const entry = ownSavedText.get(artifactTextFindKey(spaceId, artifactId));
  return entry && entry.version === version ? entry.text : undefined;
}
