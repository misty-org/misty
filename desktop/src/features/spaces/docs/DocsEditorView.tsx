import { useEffect } from "react";
import { PaneLoading, ToolSuspense, lazyTool } from "@misty/ui";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { OfficePresenceOverlay } from "@/features/spaces/rooms/OfficePresenceOverlay";
import { useOfficeFile } from "@/features/spaces/rooms/use_office_file";

const loadDocsEditor = async () => ({ default: (await import("@misty/ui/docs")).DocsEditor });
const LazyDocsEditor = lazyTool(loadDocsEditor);

export function DocsEditorView({ artifact }: { artifact: Artifact }) {
  useEffect(() => {
    void loadDocsEditor().catch(() => undefined);
  }, []);
  const file = useOfficeFile(artifact, "docs", "The document couldn't open.");

  if (!file.host)
    return (
      <PaneLoading
        label="Opening the document"
        what="the document"
        error={file.error}
        onRetry={file.retry}
      />
    );
  return (
    <div {...file.frame} className="relative size-full min-h-0 overflow-hidden">
      <OfficePresenceOverlay
        spaceId={artifact.space_id}
        artifactId={artifact.id}
        peers={file.peers}
      />
      <ToolSuspense label="Opening the document" what="the document editor">
        <LazyDocsEditor key={file.editorKey} host={file.host} />
      </ToolSuspense>
    </div>
  );
}
