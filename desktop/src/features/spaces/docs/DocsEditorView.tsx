import { useCallback, useEffect } from "react";
import { PaneLoading, ToolSuspense, lazyTool, notify } from "@misty-ui/desktop";
import { isPdf } from "@misty/work/files/fileKinds";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { ArtifactCommentsHost } from "@/features/spaces/comments/ArtifactCommentsHost";
import { PdfView } from "@/features/spaces/file/PdfView";
import { OfficePresenceOverlay } from "@/features/spaces/rooms/OfficePresenceOverlay";
import { useOfficeFile } from "@/features/spaces/rooms/useOfficeFile";

const loadDocsEditor = async () => ({
  default: (await import("@misty-ui/desktop/docs")).DocsEditor,
});
const LazyDocsEditor = lazyTool(loadDocsEditor);

export function DocsEditorView({ artifact }: { artifact: Artifact }) {
  useEffect(() => {
    void loadDocsEditor().catch(() => undefined);
  }, []);
  const file = useOfficeFile(artifact, "docs", "The document couldn't open.");
  const readAnchor = useCallback(() => {
    const selected = typeof window !== "undefined" ? window.getSelection()?.toString().trim() : "";
    return selected ? { kind: "text" as const, quote: selected.slice(0, 280) } : null;
  }, []);

  // Decided before there is an editor, so nothing can be saved over it.
  const pdf = file.host !== null && isPdf(file.host.document.bytes);
  useEffect(() => {
    if (pdf) notify({ message: "This file is a PDF, so it can be read here but not edited." });
  }, [pdf]);

  if (!file.host)
    return (
      <PaneLoading
        label="Opening the document"
        what="the document"
        error={file.error}
        onRetry={file.retry}
      />
    );
  if (pdf)
    return (
      <ArtifactCommentsHost artifact={artifact} artifactType="doc">
        <PdfView artifact={artifact} />
      </ArtifactCommentsHost>
    );
  return (
    <ArtifactCommentsHost artifact={artifact} artifactType="doc" readAnchor={readAnchor}>
      <div {...file.frame} className="relative size-full min-h-0 overflow-hidden">
        <OfficePresenceOverlay spaceId={artifact.space_id} peers={file.peers} />
        <ToolSuspense label="Opening the document" what="the document editor">
          <LazyDocsEditor key={file.editorKey} host={file.host} />
        </ToolSuspense>
      </div>
    </ArtifactCommentsHost>
  );
}
