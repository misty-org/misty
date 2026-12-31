import { useEffect } from "react";
import { PaneLoading, ToolSuspense, lazyTool } from "@misty-ui/desktop";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { ArtifactCommentsHost } from "@/features/spaces/comments/ArtifactCommentsHost";
import { OfficePresenceOverlay } from "@/features/spaces/rooms/OfficePresenceOverlay";
import { useOfficeFile } from "@/features/spaces/rooms/useOfficeFile";

const loadSlidesEditor = async () => ({
  default: (await import("@misty-ui/desktop/slides")).SlidesEditor,
});
const LazySlidesEditor = lazyTool(loadSlidesEditor);

export function SlidesEditorView({ artifact }: { artifact: Artifact }) {
  useEffect(() => {
    void loadSlidesEditor().catch(() => undefined);
  }, []);
  const file = useOfficeFile(artifact, "slides", "The presentation couldn't open.");

  if (!file.host)
    return (
      <PaneLoading
        label="Opening the presentation"
        what="the presentation"
        error={file.error}
        onRetry={file.retry}
      />
    );
  return (
    <ArtifactCommentsHost artifact={artifact} artifactType="slide">
      <div
        {...file.frame}
        className="relative flex min-h-0 min-w-0 flex-1 size-full overflow-hidden"
      >
        <OfficePresenceOverlay spaceId={artifact.space_id} peers={file.peers} />
        <ToolSuspense label="Opening the presentation" what="the presentation editor">
          <LazySlidesEditor key={file.editorKey} host={file.host} />
        </ToolSuspense>
      </div>
    </ArtifactCommentsHost>
  );
}
