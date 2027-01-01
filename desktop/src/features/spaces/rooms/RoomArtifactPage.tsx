import type { ReactNode } from "react";
import { EmptyState, PaneLoading } from "@misty-ui/desktop";
import { useWorkspaceViewTitle } from "@app/windows";
import { artifactsAPI } from "@features/spaces/api/artifacts";
import { announceArtifact } from "@features/spaces/artifacts/artifactEvents";
import {
  getPendingArtifact,
  isPendingArtifactId,
} from "@features/spaces/artifacts/artifactHandoff";
import type { Artifact } from "@features/spaces/artifacts/artifactTypes";
import { useOpenArtifact } from "@features/spaces/artifacts/useOpenArtifact";
import { roomKinds, type RoomKind } from "./roomKinds";
import { roomTitle } from "./RoomBar";

export function RoomArtifactPage(props: {
  spaceId: string;
  artifactId: string;
  kind: RoomKind;
  workspaceTabId?: string;
  render(artifact: Artifact, rename: (name: string) => Promise<void>): ReactNode;
}) {
  const { spaceId, artifactId, kind, workspaceTabId, render } = props;
  const info = roomKinds[kind];
  const { opened, show, retry } = useOpenArtifact(
    spaceId,
    artifactId,
    info.noun,
    kind === "sheets" || kind === "slides",
  );
  const pendingMeta = getPendingArtifact(artifactId);
  const title =
    opened.state === "ready"
      ? roomTitle(opened.artifact.name)
      : pendingMeta
        ? roomTitle(pendingMeta.placeholder.name)
        : info.name;
  useWorkspaceViewTitle(workspaceTabId, title);

  if (opened.state !== "ready")
    return (
      <PaneLoading
        label={`Opening the ${info.noun}`}
        what={`the ${info.noun}`}
        error={opened.state === "failed" ? opened.error : null}
        onRetry={retry}
      />
    );
  if (!info.opens(opened.artifact.name))
    return <EmptyState title={`${info.name} can't open this file`} />;
  return render(opened.artifact, async (name) => {
    const target = isPendingArtifactId(opened.artifact.id)
      ? await getPendingArtifact(opened.artifact.id)?.promise
      : opened.artifact;
    if (!target) return;
    const renamed = await artifactsAPI.rename(spaceId, target.id, name);
    announceArtifact(renamed);
    show(renamed);
  });
}
