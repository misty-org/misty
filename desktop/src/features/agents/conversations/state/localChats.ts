import { invoke } from "@tauri-apps/api/core";
import { hasTauriInternals } from "@/shared/platform/tauri";

type Kind =
  | "conversation"
  | "folder"
  | "collaboration"
  | "notebook"
  | "run"
  | "agent"
  | "attachment"
  | "artifact"
  | "composer";

async function remove(account: string, kind: Kind, id: string): Promise<void> {
  if (!hasTauriInternals() || !account) return;
  await invoke("agent_chats_delete", { account, kind, id });
}

export const localDocuments = {
  available: () => hasTauriInternals(),
  list: (account: string, kind: Kind) => invoke<string[]>("agent_chats_list", { account, kind }),
  get: (account: string, kind: Kind, id: string) =>
    invoke<string | null>("agent_chats_get", { account, kind, id }),
  swap: (account: string, kind: Kind, id: string, expected: string | null, document: string) =>
    invoke<boolean>("agent_chats_swap", { account, kind, id, expected, document }),
  remove: (account: string, kind: Kind, id: string) => remove(account, kind, id),
};
