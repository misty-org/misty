import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";

export type ModelGroup = "text" | "picture" | "captions" | "voice";

export interface ModelView {
  id: string;
  group: ModelGroup;
  name: string;
  maker: string;
  source: string;
  license: string;
  description: string;
  languages: string[];
  diskMb: number;
  memoryMb: number;
  installed: boolean;
  inUse: boolean;
}

export type ModelInstallEvent =
  | { id: string; received: number; total: number; phase?: undefined; error?: undefined }
  | { id: string; phase: "unpacking" | "done" | "failed"; error?: string };

export const MODELS_INSTALL_EVENT = "misty://models-install";
export const MODELS_CHANGED_EVENT = "misty://models-changed";

const quiet: UnlistenFn = () => undefined;

export const modelsAPI = {
  list: () => invoke<ModelView[]>("models_list"),
  install: (id: string) => invoke<void>("models_install", { id }),
  remove: (id: string) => invoke<void>("models_remove", { id }),
  use: (group: ModelGroup, id: string | null) => invoke<void>("models_use", { group, id }),
  onInstall(handler: (event: ModelInstallEvent) => void): Promise<UnlistenFn> {
    if (!hasTauriInternals()) return Promise.resolve(quiet);
    return listen<ModelInstallEvent>(MODELS_INSTALL_EVENT, ({ payload }) => handler(payload));
  },
  onChanged(handler: () => void): Promise<UnlistenFn> {
    if (!hasTauriInternals()) return Promise.resolve(quiet);
    return listen(MODELS_CHANGED_EVENT, () => handler());
  },
};
