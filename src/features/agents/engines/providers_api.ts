import { invoke } from "@/native/invoke";

export interface EngineProviderStatus {
  id: string;
  name: string;
  binary: string;
  installed: boolean;
  resolvedPath: string | null;
  installProgram: string | null;
  installArgs: string[];
  supportsSessionImport: boolean;
}

export interface DiscoveredNativeSession {
  engine: string;
  id: string;
  path: string;
  title: string;
  modifiedMs: number;
}

export interface ImportedNativeSession {
  engine: string;
  id: string;
  title: string;
  messages: { role: string; text: string }[];
}

export const engineProvidersAPI = {
  list: () => invoke<EngineProviderStatus[]>("engine_providers_list"),
  install: (providerId: string) => invoke<string>("engine_provider_install", { providerId }),
  discoverSessions: () => invoke<DiscoveredNativeSession[]>("engine_sessions_discover"),
  importSession: (engine: string, path: string) =>
    invoke<ImportedNativeSession>("engine_session_import", { engine, path }),
};
