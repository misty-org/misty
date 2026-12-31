import { useWorkspaceStore } from "@/features/app-windows/tabs/useWorkspaceStore";
import { partialWorkspaceStore } from "@/features/app-windows/tabs/workspaceStorePersistence";
import { browserWorkspaceStoreVersion } from "./workspaceRecoveryStorage";

export type TemporaryWorkspace = {
  accountId: string;
  baseline: ReturnType<typeof partialWorkspaceStore>;
  unregister: () => void;
};

export const captureWorkspace = () =>
  JSON.stringify({
    version: browserWorkspaceStoreVersion,
    state: partialWorkspaceStore(useWorkspaceStore.getState()),
  });
