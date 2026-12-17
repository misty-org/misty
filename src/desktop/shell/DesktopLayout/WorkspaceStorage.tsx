// Adapted from Orca workspace-space-scan-control and WorkspaceSpaceCompactPanel.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { WorkspaceStoragePanel, type WorkspaceStorageRow } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { useWorkspaceCatalog } from "./workbench/workspaces/catalog";
import { useWorkspaceFolders } from "./workbench/workspaces/workspace_folder";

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
  const { items } = useWorkspaceCatalog(scope);
  const folders = useWorkspaceFolders(scope);
  if (!folders || !scope) return empty;
  const entries: Entry[] = items.flatMap(({ id, name, archived }) => {
    const folder = Object.hasOwn(folders, id) ? folders[id] : undefined;
    return folder ? [{ id, name, archived, folder }] : [];
  });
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
