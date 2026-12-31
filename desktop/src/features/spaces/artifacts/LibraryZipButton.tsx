import { useLayoutEffect, useRef, useState } from "react";
import { FileArchive } from "lucide-react";
import { ArtifactSelectionDialog, IconButton } from "@misty-ui/desktop";
import { formatBytes } from "@/shared/lib/format";
import type { Artifact } from "./artifactTypes";
import { artifactTypeLabel } from "./artifactKinds";
import { downloadLibraryZip, exportScope } from "./libraryZip";

export function useLibraryZipExport({ space, files }: { space: string; files: Artifact[] }) {
  const [owner, setOwner] = useState<string>();
  const origin = useRef<HTMLElement | null>(null);
  const loaded = useRef<Map<string, Artifact> | undefined>(undefined);
  const ready = files.filter((file) => !file.id.startsWith("pending_") && file.space_id === space);
  useLayoutEffect(() => {
    loaded.current = new Map(ready.map((f) => [f.id, f]));
    return () => {
      loaded.current = undefined;
    };
  });
  const dialog = owner ? (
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
      onClose={() => setOwner(undefined)}
    />
  ) : null;
  return {
    ready: ready.length > 0,
    anchorRef: origin,
    open: () => setOwner(exportScope()),
    dialog,
  };
}

export function LibraryZipButton({ space, files }: { space: string; files: Artifact[] }) {
  const zip = useLibraryZipExport({ space, files });
  if (!zip.ready) return null;
  return (
    <>
      <IconButton
        ref={(node) => {
          zip.anchorRef.current = node;
        }}
        label="Download files as ZIP"
        onClick={zip.open}
      >
        <FileArchive />
      </IconButton>
      {zip.dialog}
    </>
  );
}
