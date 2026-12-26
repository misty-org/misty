import { useEffect, useState } from "react";
import { EmptyState, PaneLoading } from "@misty/ui";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact, onArtifactChange } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { getPendingArtifact, peekArtifact } from "@/features/spaces/artifacts/artifact_handoff";
import { subscribeOfficeEditEvents } from "@/features/spaces/rooms/office_agent_sync";
import { DocsEditorView } from "./DocsEditorView";
import { opensInDocs } from "./docs_route";

type Opened =
  | { state: "loading" }
  | { state: "failed"; error: string }
  | { state: "ready"; artifact: Artifact };

function initialOpened(spaceId: string, artifactId: string): Opened {
  const pending = getPendingArtifact(artifactId);
  if (pending) {
    if (pending.resolved) return { state: "ready", artifact: pending.resolved };
    if (pending.error) return { state: "failed", error: pending.error };
    return { state: "ready", artifact: pending.placeholder };
  }
  const cached = peekArtifact(spaceId, artifactId);
  if (cached) return { state: "ready", artifact: cached };
  return { state: "loading" };
}

/** One document in a tab of its own, as a page of the Space. */
export function DocsPage(props: { spaceId: string; artifactId: string; workspaceTabId?: string }) {
  const { spaceId, artifactId, workspaceTabId } = props;
  const [opened, setOpened] = useState<Opened>(() => initialOpened(spaceId, artifactId));
  const [round, setRound] = useState(0);
  useWorkspaceViewTitleSafe(
    workspaceTabId,
    opened.state === "ready" ? opened.artifact.name : "Document",
  );

  useEffect(() => {
    let current = true;
    const pending = getPendingArtifact(artifactId);
    if (pending) {
      if (pending.resolved) {
        setOpened({ state: "ready", artifact: pending.resolved });
        return;
      }
      if (pending.error) {
        setOpened({ state: "failed", error: pending.error });
        return;
      }
      setOpened({ state: "ready", artifact: pending.placeholder });
      void pending.promise.then(
        (artifact) => {
          if (current) setOpened({ state: "ready", artifact });
        },
        (cause: unknown) => {
          if (current)
            setOpened({
              state: "failed",
              error:
                cause instanceof Error && cause.message
                  ? cause.message
                  : "The document couldn't be created.",
            });
        },
      );
      return () => {
        current = false;
      };
    }

    const cached = round === 0 ? peekArtifact(spaceId, artifactId) : null;
    if (cached) {
      setOpened({ state: "ready", artifact: cached });
      return;
    }

    setOpened((prev) => (prev.state === "ready" && round > 0 ? prev : { state: "loading" }));
    artifactsAPI.get(spaceId, artifactId).then(
      (artifact) => {
        if (!current) return;
        if (round > 0) announceArtifact(artifact);
        setOpened({ state: "ready", artifact });
      },
      (cause: unknown) => {
        if (current)
          setOpened({
            state: "failed",
            error:
              cause instanceof Error && cause.message
                ? cause.message
                : "The document couldn't open.",
          });
      },
    );
    return () => {
      current = false;
    };
  }, [spaceId, artifactId, round]);

  useEffect(
    () =>
      subscribeOfficeEditEvents({ spaceId, domain: "docs", artifactId }, () => {
        setRound((value) => value + 1);
      }),
    [spaceId, artifactId],
  );

  // Renamed, moved or shared while it is open.
  useEffect(
    () =>
      onArtifactChange((change) => {
        if (change.kind !== "changed" || change.spaceId !== spaceId) return;
        setOpened((now) =>
          now.state === "ready" && now.artifact.id === change.artifact.id
            ? { state: "ready", artifact: change.artifact }
            : now,
        );
      }),
    [spaceId],
  );

  if (opened.state !== "ready")
    return (
      <PaneLoading
        label="Opening the document"
        what="the document"
        error={opened.state === "failed" ? opened.error : null}
        onRetry={() => setRound((value) => value + 1)}
      />
    );
  const { artifact } = opened;
  if (!opensInDocs(artifact))
    return <EmptyState title="Docs opens Word (.docx), OpenDocument (.odt) and RTF files" />;
  return <DocsEditorView key={artifactId} artifact={artifact} />;
}
