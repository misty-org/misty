import { useEffect, useState, type ReactNode } from "react";
import { EmptyState, PaneLoading } from "@misty/ui";
import { useWorkspaceViewTitle } from "@/features/app-windows";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact, onArtifactChange } from "@/features/spaces/artifacts/artifact_events";
import {
  getPendingArtifact,
  isPendingArtifactId,
  peekArtifact,
} from "@/features/spaces/artifacts/artifact_handoff";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { roomKinds, type RoomKind } from "./room_kinds";
import { subscribeOfficeEditEvents } from "./office_agent_sync";
import { roomTitle } from "./RoomBar";

type Opened =
  | { state: "loading" }
  | { state: "failed"; error: string }
  | { state: "ready"; artifact: Artifact };

function initialOpened(spaceId: string, artifactId: string, kind: RoomKind): Opened {
  const pending = getPendingArtifact(artifactId);
  if (pending) {
    if (pending.resolved) return { state: "ready", artifact: pending.resolved };
    if (pending.error) return { state: "failed", error: pending.error };
    if (kind === "sheets" || kind === "slides")
      return { state: "ready", artifact: pending.placeholder };
    return { state: "loading" };
  }
  const cached = peekArtifact(spaceId, artifactId);
  if (cached) return { state: "ready", artifact: cached };
  return { state: "loading" };
}

export function RoomArtifactPage(props: {
  spaceId: string;
  artifactId: string;
  kind: RoomKind;
  workspaceTabId?: string;
  render(artifact: Artifact, rename: (name: string) => Promise<void>): ReactNode;
}) {
  const { spaceId, artifactId, kind, workspaceTabId, render } = props;
  const info = roomKinds[kind];
  const [opened, setOpened] = useState<Opened>(() => initialOpened(spaceId, artifactId, kind));
  const [round, setRound] = useState(0);
  const pendingMeta = getPendingArtifact(artifactId);
  const title =
    opened.state === "ready"
      ? roomTitle(opened.artifact.name)
      : pendingMeta
        ? roomTitle(pendingMeta.placeholder.name)
        : info.name;
  useWorkspaceViewTitle(workspaceTabId, title);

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
      if (kind === "sheets" || kind === "slides") {
        setOpened({ state: "ready", artifact: pending.placeholder });
      } else {
        setOpened({ state: "loading" });
      }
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
                  : `The ${info.noun} couldn't be created.`,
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
                : `The ${info.noun} couldn't open.`,
          });
      },
    );
    return () => {
      current = false;
    };
  }, [spaceId, artifactId, round, info.noun, kind]);

  useEffect(
    () =>
      subscribeOfficeEditEvents(
        { spaceId, domain: kind === "page" ? "notebook" : kind, artifactId },
        () => {
          setRound((value) => value + 1);
        },
      ),
    [spaceId, kind, artifactId],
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
        label={`Opening the ${info.noun}`}
        what={`the ${info.noun}`}
        error={opened.state === "failed" ? opened.error : null}
        onRetry={() => setRound((value) => value + 1)}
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
    setOpened({ state: "ready", artifact: renamed });
  });
}
