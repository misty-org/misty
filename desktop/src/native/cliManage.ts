import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { invoke } from "./invoke";

export type EnvEntryMode = "set" | "unset";

export interface EnvEntryView {
  name: string;
  mode: EnvEntryMode;
  /** Plaintext value for non-secret entries; null for secret or unset entries. */
  value: string | null;
  isSecret: boolean;
  hasValue: boolean;
}

export interface EnvEntryInput {
  name: string;
  mode: EnvEntryMode;
  /** For secret entries, omit or pass null to preserve the existing keychain value. */
  value?: string | null;
  isSecret?: boolean;
}

export interface InstalledCliVersion {
  version: string;
  binaryPath: string;
  active: boolean;
  installedAtMs: number;
}

export interface CliManageInfo {
  engine: string;
  managedSupported: boolean;
  packageName: string | null;
  binaryName: string;
  managedBinaryPath: string | null;
  systemBinaryPath: string | null;
  customBinaryPath: string | null;
  binarySource: "managed" | "system" | "custom" | string;
  selectedVersion: string;
  activeVersion: string | null;
  installedVersions: InstalledCliVersion[];
  autoUpdate: boolean;
  extraArgs: string[];
  envVars: EnvEntryView[];
  modelListTimeoutSecs: number | null;
  sharedModelListTimeoutSecs: number;
  effectiveModelListTimeoutSecs: number;
  installNote: string | null;
}

export interface AvailableCliVersions {
  engine: string;
  packageName: string;
  latest: string | null;
  versions: string[];
  installed: string[];
}

export interface CliInstallResult {
  engine: string;
  version: string;
  binaryPath: string;
  reportedVersion: string | null;
  info: CliManageInfo;
}

export interface ProviderLaunchConfigPatch {
  binarySource?: "managed" | "system" | "custom";
  autoUpdate?: boolean;
  extraArgs?: string[];
  envVars?: EnvEntryInput[];
  modelListTimeoutSecs?: number | null;
  sharedModelListTimeoutSecs?: number;
}

export interface CliManageProgressEvent {
  engine: string;
  phase: "resolving" | "installing" | "verifying" | "done" | "error";
  version: string | null;
  message: string;
  percent: number;
}

const PROGRESS_EVENT = "engine-cli://manage-progress";
export const CLI_MANAGE_CHANGED_EVENT = "misty:cli-manage-changed";

export function notifyCliManageChanged() {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new Event(CLI_MANAGE_CHANGED_EVENT));
  }
}

export const cliManageAPI = {
  info: (engine: string) => invoke<CliManageInfo>("engine_cli_manage_info", { engine }),
  availableVersions: (engine: string) =>
    invoke<AvailableCliVersions>("engine_cli_available_versions", { engine }),
  install: (engine: string, version?: string | null) =>
    invoke<CliInstallResult>("engine_cli_install", {
      engine,
      version: version ?? null,
    }),
  selectVersion: (engine: string, version: string) =>
    invoke<CliManageInfo>("engine_cli_select_version", { engine, version }),
  deleteVersion: (engine: string, version: string) =>
    invoke<CliManageInfo>("engine_cli_delete_version", { engine, version }),
  saveLaunchConfig: (engine: string, patch: ProviderLaunchConfigPatch) =>
    invoke<CliManageInfo>("engine_cli_launch_config_save", { engine, patch }),
};

export async function listenCliManageProgress(
  engine: string,
  onProgress: (event: CliManageProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!hasTauriInternals()) return () => {};
  const webview = getCurrentWebview();
  return webview.listen<CliManageProgressEvent>(PROGRESS_EVENT, ({ payload }) => {
    if (payload.engine === engine) onProgress(payload);
  });
}
