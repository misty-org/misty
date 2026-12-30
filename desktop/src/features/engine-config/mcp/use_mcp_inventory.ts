import { useCallback, useEffect, useRef, useState } from "react";
import { useCachedResource } from "@/api/cache/cached_resource";
import { mcpAPI, McpHubError } from "./api";
import type {
  McpConfigEntry,
  McpDeleteRequest,
  McpInventory,
  McpManagedListResponse,
  McpManagedServer,
  McpSaveRequest,
  McpSetToolEnabledRequest,
  McpToolsListResult,
} from "./types";

export const mcpInventoryKey = (workspacePath: string | null) =>
  `engine-config/mcp:${workspacePath ?? ""}`;

export const mcpManagedKey = "engine-config/mcp-managed";

interface McpInventoryStore {
  inventory: McpInventory | null;
  managedServers: McpManagedServer[];
  disabledToolsByServer: Record<string, string[]>;
  loading: boolean;
  error: McpHubError | string | null;
  reload: () => Promise<void>;
  setEnabled: (entry: McpConfigEntry, enabled: boolean) => Promise<void>;
  setManagedEnabled: (server: McpManagedServer, enabled: boolean) => Promise<void>;
  saveServer: (request: McpSaveRequest) => Promise<McpManagedServer | null>;
  deleteServer: (request: McpDeleteRequest) => Promise<void>;
  probeTools: (entryId: string, planFingerprint?: string) => Promise<McpToolsListResult>;
  setToolEnabled: (request: McpSetToolEnabledRequest) => Promise<string[]>;
  pendingId: string | null;
}

const asHubError = (error: unknown): McpHubError | string =>
  error instanceof McpHubError ? error : String(error);

const emptyManaged: McpManagedListResponse = {
  servers: [],
  disabledToolsByServer: {},
};

export function useMcpInventory(workspacePath: string | null): McpInventoryStore {
  const resource = useCachedResource<McpInventory | null>(mcpInventoryKey(workspacePath), () =>
    mcpAPI.inventory(workspacePath),
  );
  const managedResource = useCachedResource<McpManagedListResponse>(mcpManagedKey, () =>
    mcpAPI.managedList().catch(() => emptyManaged),
  );
  const [writeError, setWriteError] = useState<McpHubError | string | null>(null);
  const [pendingId, setPendingId] = useState<string | null>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const { reload: reloadResource } = resource;
  const { reload: reloadManaged } = managedResource;

  const reload = useCallback(async () => {
    setWriteError(null);
    await Promise.all([reloadResource(), reloadManaged()]);
  }, [reloadManaged, reloadResource]);

  const runPending = useCallback(
    async <T>(id: string, apply: () => Promise<T>): Promise<T> => {
      setPendingId(id);
      setWriteError(null);
      try {
        const result = await apply();
        await Promise.all([reloadResource(), reloadManaged()]);
        return result;
      } catch (error) {
        if (mounted.current) setWriteError(asHubError(error));
        throw error;
      } finally {
        if (mounted.current) setPendingId(null);
      }
    },
    [reloadManaged, reloadResource],
  );

  const setEnabled = useCallback(
    (entry: McpConfigEntry, enabled: boolean) =>
      runPending(entry.id, () => mcpAPI.setEnabled(entry, enabled, workspacePath)).then(
        () => undefined,
      ),
    [runPending, workspacePath],
  );

  const setManagedEnabled = useCallback(
    (server: McpManagedServer, enabled: boolean) =>
      runPending(server.entryId, () => mcpAPI.setManagedEnabled(server.id, enabled)).then(
        () => undefined,
      ),
    [runPending],
  );

  const saveServer = useCallback(
    (request: McpSaveRequest) => runPending(request.entryId ?? "new", () => mcpAPI.save(request)),
    [runPending],
  );

  const deleteServer = useCallback(
    (request: McpDeleteRequest) =>
      runPending(request.entryId, () => mcpAPI.deleteServer(request)).then(() => undefined),
    [runPending],
  );

  const probeTools = useCallback(
    async (entryId: string, planFingerprint?: string): Promise<McpToolsListResult> => {
      return mcpAPI.toolsList(entryId, workspacePath, planFingerprint);
    },
    [workspacePath],
  );

  const setToolEnabled = useCallback(
    async (request: McpSetToolEnabledRequest): Promise<string[]> => {
      const remaining = await mcpAPI.setToolEnabled(request);
      await reloadManaged();
      return remaining;
    },
    [reloadManaged],
  );

  const loadError = resource.error ? asHubError(resource.error) : null;
  const managedData = managedResource.data ?? emptyManaged;
  return {
    inventory: resource.data ?? null,
    managedServers: managedData.servers,
    disabledToolsByServer: managedData.disabledToolsByServer,
    loading: resource.loading,
    error: writeError ?? loadError,
    reload,
    setEnabled,
    setManagedEnabled,
    saveServer,
    deleteServer,
    probeTools,
    setToolEnabled,
    pendingId,
  };
}
