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
  scopedSessionImportVersion?: number;
}

export interface BoundNativeSession {
  threadId: string;
  channelId: string;
  agentId: string;
}

export interface DiscoveredNativeSession {
  engine: string;
  id: string;
  title: string;
  modifiedMs: number;
  bound?: BoundNativeSession;
}

export interface ImportedNativeSession {
  engine: string;
  id: string;
  title: string;
  messages: { role: "user" | "assistant"; text: string }[];
  canResume?: boolean;
}

export interface SessionCheckout {
  account: string;
  profile: string;
  windowId: string;
  spaceId: string;
  folder: string;
  remoteKey: string;
}

function sessionArgs({ account, profile, windowId, spaceId, folder, remoteKey }: SessionCheckout) {
  return { account, profile, windowId, spaceId, folder, remoteKey };
}
export const engineProvidersAPI = {
  list: () => invoke<EngineProviderStatus[]>("engine_providers_list"),
  install: (providerId: string) => invoke<string>("engine_provider_install", { providerId }),
  discoverSessions: (checkout: SessionCheckout, validateOnly = false, projectId?: string) =>
    invoke<{ version: 1; sessions: DiscoveredNativeSession[] }>("engine_sessions_discover", {
      ...sessionArgs(checkout),
      ...(validateOnly ? { validateOnly: true } : projectId ? { projectId } : {}),
    }),
  importSession: (checkout: SessionCheckout, engine: string, id: string) =>
    invoke<ImportedNativeSession>("engine_session_import", {
      ...sessionArgs(checkout),
      engine,
      id,
    }),
  bindSession: (
    checkout: SessionCheckout,
    params: {
      projectId: string;
      engine: string;
      sessionId: string;
      channelId: string;
      agentId: string;
      deviceId: string;
    },
  ) =>
    invoke<BoundNativeSession & { created: boolean }>("thread_workspace_bind_session", {
      request: {
        ...sessionArgs(checkout),
        ...params,
      },
    }),
};
