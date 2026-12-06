import { useCallback, useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import {
  BackButton,
  EmptyState,
  ErrorState,
  FramedBar,
  ListRow,
  MenuItem,
  PaneLoading,
  RowGroup,
  SkeletonList,
  Text,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import { SnapshotMessages } from "./SnapshotMessages";
import { snapshotsAPI, type SnapshotSummary, type SnapshotView } from "./snapshots_api";

const projectEvent = "misty:space-task-event";
const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

function aboutOf(snapshot: SnapshotSummary) {
  const agent = snapshot.agent_name || "An agent";
  const where = snapshot.branch ? `${agent} on ${snapshot.branch}` : agent;
  return `${where}, shared by ${snapshot.shared_by || "someone"}`;
}

function OpenSnapshot({
  projectId,
  summary,
  onBack,
}: {
  projectId: string;
  summary: SnapshotSummary;
  onBack(): void;
}) {
  const [view, setView] = useState<SnapshotView>();
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let live = true;
    snapshotsAPI
      .get(projectId, summary.id)
      .then((found) => live && setView(found))
      .catch((reason) => live && setError(message(reason)));
    return () => {
      live = false;
    };
  }, [projectId, summary.id, attempt]);
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        start={
          <div className="flex min-w-0 items-center gap-2">
            <BackButton onClick={onBack} />
            <Text size="control" weight="medium">
              {summary.title}
            </Text>
          </div>
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto px-2">
        {view ? (
          <SnapshotMessages head={view} messages={view.body.messages} />
        ) : (
          <PaneLoading
            label="Opening the shared chat"
            what="the shared chat"
            error={error || null}
            onRetry={() => {
              setError("");
              setAttempt((count) => count + 1);
            }}
          />
        )}
      </div>
    </div>
  );
}

export function SharedChats({
  projectId,
  role,
}: {
  spaceId: string;
  projectId: string;
  role?: "admin" | "member";
}) {
  const [snapshots, setSnapshots] = useState<SnapshotSummary[] | null>(null);
  const [error, setError] = useState("");
  const [openId, setOpenId] = useState<string>();
  const { confirm, dialog } = useConfirmDelete();
  const load = useCallback(() => {
    void snapshotsAPI.list(projectId).then(
      (found) => {
        setError("");
        setSnapshots(found);
      },
      (reason) => setError(message(reason)),
    );
  }, [projectId]);
  useEffect(load, [load]);
  useEffect(() => {
    const listen = (raw: Event) => {
      const event = (raw as CustomEvent<{ type?: string; entity_id?: string }>).detail;
      if (event?.type === "project.snapshot" && event.entity_id === projectId) load();
    };
    window.addEventListener(projectEvent, listen);
    return () => window.removeEventListener(projectEvent, listen);
  }, [projectId, load]);
  const opened = snapshots?.find((snapshot) => snapshot.id === openId);
  if (opened) {
    return <OpenSnapshot projectId={projectId} summary={opened} onBack={() => setOpenId(undefined)} />;
  }
  if (error && !snapshots) {
    return (
      <ErrorState
        title="Shared chats couldn't load"
        line={error}
        action={{ label: "Try again", onClick: load }}
      />
    );
  }
  if (!snapshots) return <SkeletonList label="Shared chats" rows={4} lines={2} />;
  if (!snapshots.length) return <EmptyState title="No shared chats yet" />;
  const remove = (snapshot: SnapshotSummary) =>
    void confirm({
      title: `Delete "${snapshot.title}"?`,
      what: "Everyone in the project stops seeing this shared chat. The chat itself stays where it is.",
      onConfirm: async () => {
        try {
          await snapshotsAPI.remove(projectId, snapshot.id);
          setSnapshots((current) => (current ?? []).filter((each) => each.id !== snapshot.id));
        } catch (reason) {
          notify({ message: message(reason), tone: "error" });
        }
      },
    });
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-4">
      <RowGroup>
        {snapshots.map((snapshot) => (
          <ListRow
            key={snapshot.id}
            label={snapshot.title}
            description={aboutOf(snapshot)}
            onOpen={() => setOpenId(snapshot.id)}
            menu={
              snapshot.mine || role === "admin" ? (
                <MenuItem icon={Trash2} label="Delete" danger onSelect={() => remove(snapshot)} />
              ) : undefined
            }
          />
        ))}
      </RowGroup>
      {dialog}
    </div>
  );
}
