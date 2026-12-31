import { useEffect } from "react";
import { PaneLoading, ToolSuspense, lazyTool } from "@misty-ui/desktop";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { ArtifactCommentsHost } from "@/features/spaces/comments/ArtifactCommentsHost";
import { OfficePresenceOverlay } from "@/features/spaces/rooms/OfficePresenceOverlay";
import { useOfficeFile } from "@/features/spaces/rooms/useOfficeFile";

const loadSheetsEditor = async () => ({
  default: (await import("@misty-ui/desktop/sheets")).SheetsEditor,
});
const LazySheetsEditor = lazyTool(loadSheetsEditor);

export function SheetsEditorView({ artifact }: { artifact: Artifact }) {
  useEffect(() => {
    void loadSheetsEditor().catch(() => undefined);
  }, []);
  const file = useOfficeFile(artifact, "sheets", "The spreadsheet couldn't open.");

  if (!file.host)
    return (
      <PaneLoading
        label="Opening the spreadsheet"
        what="the spreadsheet"
        error={file.error}
        onRetry={file.retry}
      />
    );
  return (
    <ArtifactCommentsHost artifact={artifact} artifactType="sheet">
      <div
        {...file.frame}
        className="relative flex min-h-0 min-w-0 flex-1 size-full overflow-hidden"
      >
        <OfficePresenceOverlay spaceId={artifact.space_id} peers={file.peers} />
        <ToolSuspense label="Opening the spreadsheet" what="the spreadsheet editor">
          <LazySheetsEditor key={file.editorKey} host={file.host} />
        </ToolSuspense>
      </div>
    </ArtifactCommentsHost>
  );
}
