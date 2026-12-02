import { create } from "zustand";
import { notify } from "@misty/ui";
import { modelsAPI, type ModelGroup, type ModelView } from "./api";

export interface ModelProgress {
  received: number;
  total: number;
  phase: "downloading" | "unpacking";
}

interface ModelStoreState {
  models: ModelView[] | null;
  error: string | null;
  progress: Record<string, ModelProgress>;
  failures: Record<string, string>;
  load(): Promise<void>;
  install(id: string): Promise<void>;
  remove(id: string): Promise<void>;
  use(group: ModelGroup, id: string | null): Promise<void>;
}

const message = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : typeof error === "string" && error ? error : fallback;

function omit<T>(record: Record<string, T>, key: string): Record<string, T> {
  const next = { ...record };
  delete next[key];
  return next;
}

let listening = false;

export const useModelStore = create<ModelStoreState>((set, get) => {
  const listenOnce = () => {
    if (listening) return;
    listening = true;
    void modelsAPI.onChanged(() => void get().load());
    void modelsAPI.onInstall((event) => {
      if (event.phase === "done") return;
      if (event.phase === "failed") {
        if (event.error)
          set((state) => ({ failures: { ...state.failures, [event.id]: event.error as string } }));
        return;
      }
      set((state) => {
        const before = state.progress[event.id];
        return {
          progress: {
            ...state.progress,
            [event.id]:
              "received" in event && event.phase === undefined
                ? { received: event.received, total: event.total, phase: "downloading" }
                : {
                    received: before?.received ?? 0,
                    total: before?.total ?? 0,
                    phase: "unpacking",
                  },
          },
        };
      });
    });
  };
  return {
    models: null,
    error: null,
    progress: {},
    failures: {},
    async load() {
      listenOnce();
      try {
        const models = await modelsAPI.list();
        set({ models, error: null });
      } catch (error) {
        set({ error: message(error, "Models couldn't load.") });
      }
    },
    async install(id) {
      listenOnce();
      set((state) => ({
        progress: { ...state.progress, [id]: { received: 0, total: 0, phase: "downloading" } },
        failures: omit(state.failures, id),
      }));
      try {
        await modelsAPI.install(id);
        set((state) => ({ progress: omit(state.progress, id) }));
        await get().load();
        const model = get().models?.find((one) => one.id === id);
        notify({ message: `${model?.name ?? "The model"} is ready` });
      } catch (error) {
        set((state) => ({
          progress: omit(state.progress, id),
          failures: { ...state.failures, [id]: message(error, "The model couldn't download.") },
        }));
        await get().load();
      }
    },
    async remove(id) {
      await modelsAPI.remove(id);
      await get().load();
    },
    async use(group, id) {
      await modelsAPI.use(group, id);
      await get().load();
    },
  };
});
