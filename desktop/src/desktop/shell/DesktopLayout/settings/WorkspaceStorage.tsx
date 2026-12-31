import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { WorkspaceStoragePanel, type WorkspaceStorageRow } from "@misty-ui/desktop";
import { invoke } from "@/native/invoke";
import { hostOf } from "@misty/work/project/remoteFolder";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repositoryRegistry";
import { useSpaceWorkspaces } from "@/desktop/shell/DesktopLayout/build-page/workspaces/catalog";
import { useWorkspaceFolders } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspaceFolder";

type Entry = { id: string; name: string; archived?: boolean; folder: string };
type Result = WorkspaceStorageRow["result"];

export function WorkspaceStorage({
  scope,
  onOpen,
  empty = null,
}: {
  scope: string;
  onOpen(id: string): void;
  empty?: ReactNode;
}) {
  const { items } = useSpaceWorkspaces(scope);
  const folders = useWorkspaceFolders(scope);
  const repositories = useRepositoryRegistry(scope);
  if (!scope) return empty;
  const linked: (Omit<Entry, "folder"> & { folder?: string; hidden?: boolean })[] = [
    ...repositories.map((item) => ({ ...item, folder: item.path })),
    ...items.map((item) => ({
      ...item,
      folder: folders && Object.hasOwn(folders, item.id) ? folders[item.id] : undefined,
    })),
  ];
  const entries: Entry[] = linked.flatMap(({ id, name, archived, folder, hidden }) =>
    folder && !hidden && hostOf(folder) === "local" ? [{ id, name, archived, folder }] : [],
  );
  if (!entries.length) return empty;
  // A revoked or changed binding must drop its result even if the card survives.
  const owner = JSON.stringify([scope, entries.map(({ id, folder }) => [id, folder])]);
  return <Scan key={owner} scope={scope} entries={entries} onOpen={onOpen} />;
}

function Scan({
  scope,
  entries,
  onOpen,
}: {
  scope: string;
  entries: Entry[];
  onOpen(id: string): void;
}) {
  const [rows, setRows] = useState<WorkspaceStorageRow[]>();
  const [progress, setProgress] = useState<{ completed: number; total: number }>();
  const [cancelled, setCancelled] = useState(false);
  const active = useRef<string | undefined>(undefined);
  const stop = () => {
    const requestId = active.current;
    if (!requestId) return;
    active.current = undefined;
    void invoke("project_cancel_workspace_storage", { requestId }).catch(() => undefined);
  };
  useLayoutEffect(() => stop, []);
  const scan = async () => {
    if (active.current) return;
    const folders = Array.from(new Set(entries.map((entry) => entry.folder)));
    const readings = new Map<string, Result>();
    setCancelled(false);
    for (const folder of folders) {
      const requestId = crypto.randomUUID();
      active.current = requestId;
      setProgress({ completed: readings.size, total: folders.length });
      const value = await invoke<Result>("project_workspace_storage", {
        modeScope: scope,
        requestId,
        folder,
      }).catch(() => undefined);
      if (active.current !== requestId) return;
      readings.set(
        folder,
        value &&
          Number.isFinite(value.bytes) &&
          value.bytes >= 0 &&
          Number.isSafeInteger(value.files) &&
          value.files >= 0 &&
          typeof value.partial === "boolean"
          ? value
          : undefined,
      );
    }
    active.current = undefined;
    setProgress(undefined);
    setRows(
      entries.map(({ id, name, archived, folder }) => ({
        id,
        name,
        archived,
        result: readings.get(folder),
      })),
    );
  };
  return (
    <WorkspaceStoragePanel
      count={entries.length}
      rows={rows}
      progress={progress}
      cancelled={cancelled}
      onScan={() => void scan()}
      onCancel={() => {
        stop();
        setCancelled(true);
        setProgress(undefined);
      }}
      onOpen={onOpen}
    />
  );
}
