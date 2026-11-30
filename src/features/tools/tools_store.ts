import { create } from "zustand";
import { notify } from "@misty/ui";
import { toolsApi, type ToolView } from "./tools_api";

export interface ToolProgress {
  received: number;
  total: number;
  phase: "downloading" | "unpacking";
}

interface ToolStoreState {
  tools: ToolView[] | null;
  error: string | null;
  progress: Record<string, ToolProgress>;
  failures: Record<string, string>;
  load(): Promise<void>;
  install(id: string): Promise<boolean>;
  remove(id: string): Promise<void>;
}

const message = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : typeof error === "string" && error ? error : fallback;

function omit<T>(record: Record<string, T>, key: string): Record<string, T> {
  const next = { ...record };
  delete next[key];
  return next;
}

let listening = false;

export const useToolStore = create<ToolStoreState>((set, get) => {
  const listenOnce = () => {
    if (listening) return;
    listening = true;
    void toolsApi.onChanged(() => void get().load());
    void toolsApi.onInstall((event) => {
      if (event.phase === "done" || event.phase === "failed") return;
      const downloaded =
        "received" in event ? { received: event.received, total: event.total } : null;
      set((state) => {
        const before = state.progress[event.id];
        const next: ToolProgress = downloaded
          ? { ...downloaded, phase: "downloading" }
          : { received: before?.received ?? 0, total: before?.total ?? 0, phase: "unpacking" };
        return { progress: { ...state.progress, [event.id]: next } };
      });
    });
  };
  return {
    tools: null,
    error: null,
    progress: {},
    failures: {},
    async load() {
      listenOnce();
      try {
        set({ tools: await toolsApi.list(), error: null });
      } catch (error) {
        set({ error: message(error, "Tools couldn't load.") });
      }
    },
    async install(id) {
      listenOnce();
      set((state) => ({
        progress: { ...state.progress, [id]: { received: 0, total: 0, phase: "downloading" } },
        failures: omit(state.failures, id),
      }));
      try {
        await toolsApi.install(id);
        set((state) => ({ progress: omit(state.progress, id) }));
        await get().load();
        const tool = get().tools?.find((one) => one.id === id);
        notify({ message: `${tool?.name ?? "The tool"} is ready` });
        return true;
      } catch (error) {
        set((state) => ({
          progress: omit(state.progress, id),
          failures: { ...state.failures, [id]: message(error, "The tool couldn't download.") },
        }));
        await get().load();
        return false;
      }
    },
    async remove(id) {
      await toolsApi.remove(id);
      await get().load();
    },
  };
});
