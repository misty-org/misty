import { useLayoutEffect, useRef, useState } from "react";
import { FileArchive } from "lucide-react";
import { ArtifactSelectionDialog, IconButton, useTouch } from "@misty/ui";
import { formatBytes } from "@/shared/lib/format";
import type { Artifact } from "./artifact_types";
import { artifactTypeLabel } from "./artifact_kinds";
import { downloadLibraryZip, exportScope } from "./library_zip";

export function LibraryZipButton({ space, files }: { space?: string; files: Artifact[] }) {
  const [owner, open] = useState<string>();
  const origin = useRef<HTMLButtonElement>(null);
  const loaded = useRef<Map<string, Artifact> | undefined>(undefined);
  const touch = useTouch();
  const ready = files.filter(
    (file) =>
      !file.id.startsWith("pending_") &&
      !("pinned" in file) &&
      (space ? file.space_id === space : !file.space_id),
  );
  useLayoutEffect(() => {
    loaded.current = new Map(ready.map((f) => [f.id, f]));
    return () => {
      loaded.current = undefined;
    };
  });
  if (touch || !ready.length) return null;
  return (
    <>
      <IconButton ref={origin} label="Download files as ZIP" onClick={() => open(exportScope())}>
        <FileArchive />
      </IconButton>
      {owner && (
        <ArtifactSelectionDialog
          rows={ready.map((file) => ({
            id: file.id,
            name: file.name,
            version: file.current_version,
            size: file.size,
            type: artifactTypeLabel(file),
          }))}
          formatSize={formatBytes}
          onDownload={(rows, signal, progress) =>
            downloadLibraryZip({
              rows,
              signal,
              progress,
              owner,
              space,
              current: () =>
                origin.current?.isConnected && !origin.current.closest("[hidden],[data-tab-kept]")
                  ? loaded.current
                  : undefined,
            })
          }
          onClose={() => open(undefined)}
        />
      )}
    </>
  );
}
