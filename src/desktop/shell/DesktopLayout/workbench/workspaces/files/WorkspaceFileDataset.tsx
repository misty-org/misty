// Adapted from Orca csv/preview/CsvPagedViewer.tsx and grid/columns/
// csv-column-width-preferences.ts. MIT, Copyright (c) 2026 Lovecast Inc.
import { useEffect, useMemo, useRef, useState } from "react";
import {
  WorkspaceDataset,
  Text,
  notify,
  normalizeDatasetWidths,
  type DatasetWidths,
  type WorkspaceDatasetProps,
} from "@misty/ui";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { openSystemExternalLink } from "@/shared/platform/open_external_link";
import {
  digest,
  scopeKeys,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_recovery";
import type { EditorOwner } from "./workspace_drafts";
import { canPageDataset, readDatasetRange, type WorkspaceFile } from "./workspace_files";

const preferences = createDeviceSettingMap<DatasetWidths>({
  scope: "shell.dataset-widths.v1",
  limit: 48,
  normalize: normalizeDatasetWidths,
});

// Store numeric widths only, scoped to this profile, Space, workspace, checkout
// and relative path. Never store paths, content, links, filters or selections.
async function resolveKey(owner: EditorOwner, path: string) {
  const keys = await scopeKeys(owner);
  if (keys) return digest(JSON.stringify([keys.workspace, path]));
}

function useWidths(owner: EditorOwner, path: string) {
  const [key, setKey] = useState<string>();
  const pending = useRef<DatasetWidths>({});
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => {
    let gone = false;
    void resolveKey(owner, path)
      .then((key) => {
        if (!gone) setKey(key);
      })
      .catch(() => undefined);
    return () => {
      gone = true;
    };
  }, [owner, path]);
  const flush = useMemo(
    () => () => {
      window.clearTimeout(timer.current);
      const changed = pending.current;
      if (!key || !Object.keys(changed).length) return;
      pending.current = {};
      preferences.set(key, (saved) => normalizeDatasetWidths({ ...saved, ...changed }));
    },
    [key],
  );
  useEffect(() => {
    flush();
    return flush;
  }, [flush]);
  const onPersistWidths: NonNullable<WorkspaceDatasetProps["onPersistWidths"]> = (
    delimiter,
    columns,
  ) => {
    pending.current[delimiter] = columns;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, 180);
  };
  return { savedWidths: preferences.useEntry(key), onPersistWidths };
}

// FilePreview mounts this once per owner and path. A revoked/superseded host
// snapshot cannot be used to read pages, including a cached page on scroll.
export function WorkspaceFileDataset({
  owner,
  file,
  ...props
}: WorkspaceDatasetProps & { owner: EditorOwner; file: WorkspaceFile }) {
  const { path, active, table, source } = props;
  const widths = useWidths(owner, path);
  const paged = useMemo(() => {
    if (!canPageDataset(path, file) || !file.rangeRevision) return;
    return {
      size: file.size,
      revision: file.rangeRevision,
      read: (offset: number, length: number) => readDatasetRange(owner, path, file, offset, length),
    };
  }, [owner, path, file]);
  const truncatedNotice = file.truncated && (!paged || !table) && (
    <Text wrap size="meta" tone="muted" className="border-b px-3 py-2">
      Source shows the first 1 MiB read-only. Table editing requires the full file.
    </Text>
  );
  return (
    <>
      {truncatedNotice}
      {file.truncated && !paged ? (
        source
      ) : (
        <WorkspaceDataset
          {...props}
          {...widths}
          paged={paged}
          onOpenUrl={
            active
              ? (url) => {
                  void openSystemExternalLink(url).catch(() =>
                    notify({ tone: "error", message: "Couldn’t open this link." }),
                  );
                }
              : undefined
          }
        />
      )}
    </>
  );
}
