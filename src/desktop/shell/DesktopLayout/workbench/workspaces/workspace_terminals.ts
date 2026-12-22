import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { sessionKey } from "./workspace_sessions";

/** A terminal open in a workspace's Toolkit. */
export interface WorkspaceShell {
  id: string;
  title: string;
  folder: string;
}

interface Shells {
  items: WorkspaceShell[];
  active?: string;
}

const none: WorkspaceShell[] = [];

const saved = createDeviceSettingMap<Shells>({
  scope: "shell.workspace-terminals.v1",
  normalize(raw) {
    const items = (raw as Partial<Shells> | null)?.items;
    if (!Array.isArray(items)) return;
    const kept = items.filter(
      (item): item is WorkspaceShell =>
        !!item &&
        typeof item.id === "string" &&
        !!item.id &&
        typeof item.title === "string" &&
        typeof item.folder === "string",
    );
    const active = (raw as Partial<Shells>).active;
    return { items: kept, active: typeof active === "string" ? active : undefined };
  },
});

export function useWorkspaceShells(scope: string, workspace: string) {
  const entry = saved.useEntry(sessionKey(scope, workspace));
  const items = entry?.items ?? none;
  return { items, active: items.find((item) => item.id === entry?.active) ?? items.at(-1) };
}

export async function readWorkspaceShells(scope: string, workspace: string) {
  await saved.ready();
  return saved.get(sessionKey(scope, workspace))?.items ?? none;
}

export function showWorkspaceShell(scope: string, workspace: string, shell: WorkspaceShell) {
  saved.set(sessionKey(scope, workspace), (before) => {
    const items = before?.items ?? none;
    return {
      items: items.some((item) => item.id === shell.id) ? items : [...items, shell],
      active: shell.id,
    };
  });
}

export function selectWorkspaceShell(scope: string, workspace: string, id: string) {
  saved.set(sessionKey(scope, workspace), (before) => ({
    items: before?.items ?? none,
    active: id,
  }));
}

/** Takes it out of the Toolkit. The terminal itself keeps running. */
export function dropWorkspaceShell(scope: string, workspace: string, id: string) {
  saved.set(sessionKey(scope, workspace), (before) => ({
    items: (before?.items ?? none).filter((item) => item.id !== id),
    active: before?.active === id ? undefined : before?.active,
  }));
}
