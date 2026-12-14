import { create } from "zustand";

const STORAGE_KEY = "misty:project-repo-checkouts:v1";

function readInitial(): Record<string, string> {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    if (!parsed || typeof parsed !== "object") return {};
    const out: Record<string, string> = {};
    for (const [key, value] of Object.entries(parsed)) {
      if (typeof value === "string" && value.trim()) out[key] = value.trim();
    }
    return out;
  } catch {
    return {};
  }
}

function writeStorage(next: Record<string, string>) {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    return;
  }
}

interface ProjectRepositoryState {
  byProjectId: Record<string, string>;
  setCheckout(projectId: string, folder: string): void;
  clearCheckout(projectId: string): void;
}

export const useProjectRepositoryStore = create<ProjectRepositoryState>((set) => ({
  byProjectId: typeof window === "undefined" ? {} : readInitial(),
  setCheckout: (projectId, folder) =>
    set((state) => {
      const next = { ...state.byProjectId, [projectId]: folder };
      writeStorage(next);
      return { byProjectId: next };
    }),
  clearCheckout: (projectId) =>
    set((state) => {
      if (!(projectId in state.byProjectId)) return state;
      const next = { ...state.byProjectId };
      delete next[projectId];
      writeStorage(next);
      return { byProjectId: next };
    }),
}));

export function useProjectCheckout(projectId: string | undefined): string | undefined {
  return useProjectRepositoryStore((state) =>
    projectId ? state.byProjectId[projectId] : undefined,
  );
}

export function shortRepoName(url: string | undefined): string {
  if (!url) return "";
  const cleaned = url.trim().replace(/\/+$/, "").replace(/\.git$/i, "");
  const match = cleaned.match(/[:/]([^/:]+\/[^/:]+)$/);
  return match ? match[1] : cleaned;
}
