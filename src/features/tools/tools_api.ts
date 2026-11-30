import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";

export interface ToolView {
  id: string;
  name: string;
  maker: string;
  source: string;
  license: string;
  description: string;
  installed: boolean;
  version: string | null;
  latest: string;
  update: boolean;
  installing: boolean;
  size: number;
  path: string | null;
  foundElsewhere: string | null;
}

export interface GitStatus {
  git: boolean;
  gitPath: string | null;
  reachesRepo: boolean;
  gh: boolean;
  ghSignedIn: boolean;
}

export type ToolInstallEvent =
  | { id: string; received: number; total: number; phase?: undefined; error?: undefined }
  | { id: string; phase: "unpacking" | "done" | "failed"; error?: string };

export type GhSignInEvent =
  | { phase: "code"; code: string }
  | { phase: "browser"; url: string; code: string | null }
  | { phase: "done" }
  | { phase: "failed"; error: string };

export const TOOLS_INSTALL_EVENT = "misty://tools-install";
export const TOOLS_CHANGED_EVENT = "misty://tools-changed";
export const GH_SIGN_IN_EVENT = "misty://gh-sign-in";

const quiet: UnlistenFn = () => undefined;

export const toolsApi = {
  list: () => invoke<ToolView[]>("tools_list"),
  install: (id: string) => invoke<string>("tool_install", { id }),
  remove: (id: string) => invoke<void>("tool_remove", { id }),
  path: (id: string) => invoke<string | null>("tool_path", { id }),
  gitStatus: (repo: string) => invoke<GitStatus>("git_status", { repo }),
  ghSignIn: () => invoke<void>("gh_sign_in"),
  installSystemGit: () => invoke<void>("git_install_system"),
  onInstall(handler: (event: ToolInstallEvent) => void): Promise<UnlistenFn> {
    if (!hasTauriInternals()) return Promise.resolve(quiet);
    return listen<ToolInstallEvent>(TOOLS_INSTALL_EVENT, ({ payload }) => handler(payload));
  },
  onChanged(handler: () => void): Promise<UnlistenFn> {
    if (!hasTauriInternals()) return Promise.resolve(quiet);
    return listen(TOOLS_CHANGED_EVENT, () => handler());
  },
  onGhSignIn(handler: (event: GhSignInEvent) => void): Promise<UnlistenFn> {
    if (!hasTauriInternals()) return Promise.resolve(quiet);
    return listen<GhSignInEvent>(GH_SIGN_IN_EVENT, ({ payload }) => handler(payload));
  },
};
