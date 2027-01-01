import { EmptyState, PaneLoading } from "@misty-ui/desktop";
import { useWorkspaceViewTitle } from "@app/windows";
import { useOpenArtifact } from "@features/spaces/artifacts/useOpenArtifact";
import { DocsEditorView } from "./DocsEditorView";
import { opensInDocs } from "./docsRoute";

/** One document in a tab of its own, as a page of the Space. */
export function DocsPage(props: { spaceId: string; artifactId: string; workspaceTabId?: string }) {
  const { spaceId, artifactId, workspaceTabId } = props;
  const { opened, retry } = useOpenArtifact(spaceId, artifactId, "document", true);
  useWorkspaceViewTitle(
    workspaceTabId,
    opened.state === "ready" ? opened.artifact.name : "Document",
  );

  if (opened.state !== "ready")
    return (
      <PaneLoading
        label="Opening the document"
        what="the document"
        error={opened.state === "failed" ? opened.error : null}
        onRetry={retry}
      />
    );
  const { artifact } = opened;
  if (!opensInDocs(artifact))
    return <EmptyState title="Docs opens Word (.docx), OpenDocument (.odt) and RTF files" />;
  return <DocsEditorView key={artifactId} artifact={artifact} />;
}
