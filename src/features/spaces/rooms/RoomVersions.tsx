import { useCallback, useEffect, useState } from "react";
import { History, X } from "lucide-react";
import {
  EmptyState,
  FramedBar,
  IconButton,
  ListRow,
  PaneLoading,
  ScrollArea,
  Text,
} from "@misty/ui";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { onArtifactChange } from "@/features/spaces/artifacts/artifact_events";
import { formatArtifactDate } from "@/features/spaces/artifacts/artifact_kinds";
import type { ArtifactVersion } from "@/features/spaces/artifacts/artifact_types";
import { PersonOrAgentFace, useTaskPeople, assigneeName } from "@/features/spaces/tasks/TaskFace";

type Loaded =
  | { state: "loading" }
  | { state: "failed"; error: string }
  | { state: "ready"; versions: ArtifactVersion[] };

export function RoomColumnHeader({ title, onClose }: { title: string; onClose(): void }) {
  return (
    <FramedBar
      start={
        <Text size="control" weight="medium" tone="bright">
          {title}
        </Text>
      }
    >
      <IconButton label={`Close ${title.toLowerCase()}`} onClick={onClose}>
        <X />
      </IconButton>
    </FramedBar>
  );
}

export function RoomVersions(props: {
  spaceId: string;
  artifactId: string;
  open: number | null;
  onOpen(version: ArtifactVersion | null): void;
}) {
  const { spaceId, artifactId, open, onOpen } = props;
  const people = useTaskPeople(spaceId);
  const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });
  const [round, setRound] = useState(0);
  const load = useCallback(() => setRound((value) => value + 1), []);

  useEffect(() => {
    let current = true;
    artifactsAPI.versions(spaceId, artifactId).then(
      (versions) => {
        if (current)
          setLoaded({
            state: "ready",
            versions: [...versions].sort((a, b) => b.version - a.version),
          });
      },
      (cause: unknown) => {
        if (current)
          setLoaded({
            state: "failed",
            error:
              cause instanceof Error && cause.message
                ? cause.message
                : "The versions couldn't load.",
          });
      },
    );
    return () => {
      current = false;
    };
  }, [spaceId, artifactId, round]);

  useEffect(
    () =>
      onArtifactChange((change) => {
        if (change.kind === "changed" && change.artifact.id === artifactId) load();
      }),
    [artifactId, load],
  );

  if (loaded.state !== "ready")
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        <PaneLoading
          label="Loading versions"
          what="the versions"
          error={loaded.state === "failed" ? loaded.error : null}
          onRetry={load}
        />
      </div>
    );
  if (!loaded.versions.length)
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        <EmptyState inline icon={History} title="No versions yet" />
      </div>
    );
  const newest = loaded.versions[0]!.version;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <ScrollArea className="min-h-0 flex-1">
        <ul aria-label="Versions" className="grid gap-px px-1.5 pb-3">
          {loaded.versions.map((version) => {
            const who = {
              assignee_user_id: version.saved_by_agent_id ? "" : version.saved_by_user_id,
              assignee_agent_id: version.saved_by_agent_id,
            };
            return (
              <li key={version.version}>
                <ListRow
                  label={
                    version.version === newest
                      ? "Current version"
                      : formatArtifactDate(version.created_at)
                  }
                  description={
                    version.version === newest
                      ? `${assigneeName(who, people) || "Someone"}, ${formatArtifactDate(version.created_at)}`
                      : assigneeName(who, people) || "Someone"
                  }
                  leading={
                    <PersonOrAgentFace
                      {...(who.assignee_user_id ? { userId: who.assignee_user_id } : {})}
                      {...(who.assignee_agent_id ? { agentId: who.assignee_agent_id } : {})}
                      people={people}
                      size="xs"
                    />
                  }
                  selected={
                    open === version.version || (open === null && version.version === newest)
                  }
                  onOpen={() => onOpen(version.version === newest ? null : version)}
                />
              </li>
            );
          })}
        </ul>
      </ScrollArea>
    </div>
  );
}
