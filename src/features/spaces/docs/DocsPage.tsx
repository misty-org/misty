import { useEffect, useState } from "react";
import { EmptyState, FramedBar, FramedPage, PaneLoading, Text } from "@misty/ui";
import { useWorkspaceViewTitle } from "@/features/app-windows";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { useArtifactNames } from "@/features/spaces/artifacts/use_artifact_names";
import { DocsEditor } from "./DocsEditor";
import { opensInDocs } from "./docs_route";

type Opened =
  | { state: "loading" }
  | { state: "failed"; error: string }
  | { state: "ready"; artifact: Artifact };

/** One document in a tab of its own, as a page of the Space. */
export function DocsPage(props: { spaceId: string; artifactId: string; workspaceTabId?: string }) {
  const { spaceId, artifactId, workspaceTabId } = props;
  const [opened, setOpened] = useState<Opened>({ state: "loading" });
  const [round, setRound] = useState(0);
  const names = useArtifactNames(spaceId);
  useWorkspaceViewTitle(workspaceTabId, opened.state === "ready" ? opened.artifact.name : "Document");

  useEffect(() => {
    let current = true;
    setOpened({ state: "loading" });
    artifactsAPI.get(spaceId, artifactId).then(
      (artifact) => {
        if (current) setOpened({ state: "ready", artifact });
      },
      (cause: unknown) => {
        if (current)
          setOpened({
            state: "failed",
            error: cause instanceof Error && cause.message ? cause.message : "The document couldn't open.",
          });
      },
    );
    return () => {
      current = false;
    };
  }, [spaceId, artifactId, round]);

  if (opened.state !== "ready")
    return (
      <FramedPage>
        <PaneLoading
          label="Opening the document"
          what="the document"
          error={opened.state === "failed" ? opened.error : null}
          onRetry={() => setRound((value) => value + 1)}
        />
      </FramedPage>
    );
  const { artifact } = opened;
  if (!opensInDocs(artifact))
    return (
      <FramedPage>
        <EmptyState title="Docs opens Markdown files" />
      </FramedPage>
    );
  return (
    <FramedPage
      toolbar={
        <FramedBar
          start={
            <Text size="control" weight="medium" tone="bright">
              {artifact.name}
            </Text>
          }
        />
      }
    >
      <DocsEditor key={artifact.id} artifact={artifact} names={names} />
    </FramedPage>
  );
}
