import { useEffect, useState } from "react";
import { Check, History, Lock, RotateCcw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  ListRow,
  OptionSelect,
  PaneLoading,
  RowGroup,
  RowGroupSection,
  Surface,
  Switch,
  Text,
  Textarea,
  useNow,
} from "@misty/ui";
import type {
  MemoryFileRecord,
  MemoryFileVersionRecord,
} from "@misty/work/memory/memory_file_types";
import { needsOriginCheck, type MemorySpaceSummary } from "@misty/work/memory/memory_tree";
import { formatMemoryProvenance, formatMoveDeadline } from "./memory_tree_adapter";
import { errorText } from "@/shared/lib/format";

export interface MemoryFileInspectorProps {
  file: MemoryFileRecord;
  spaceName: string;
  spaces: readonly MemorySpaceSummary[];
  isOwner: boolean;
  isSpaceOwner: boolean;
  versions: readonly MemoryFileVersionRecord[];
  versionsLoading: boolean;
  mutating: boolean;
  onSaveContent: (file: MemoryFileRecord, content: string) => Promise<void>;
  onCheckFile: (file: MemoryFileRecord) => Promise<void>;
  onSetPublic: (file: MemoryFileRecord, nextPublic: boolean) => Promise<void>;
  onMoveFile: (file: MemoryFileRecord, targetSpaceId: string) => Promise<void>;
  onTrashFile: (file: MemoryFileRecord) => Promise<void>;
  onUndoToVersion: (file: MemoryFileRecord, version: MemoryFileVersionRecord) => Promise<void>;
}

export function MemoryFileInspector(props: MemoryFileInspectorProps) {
  const { file, spaceName, spaces, isOwner, isSpaceOwner, versions, versionsLoading, mutating } =
    props;
  const now = useNow();
  const [draft, setDraft] = useState(file.content);
  const [confirmPublicOpen, setConfirmPublicOpen] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [moveTargetSpaceId, setMoveTargetSpaceId] = useState(spaces[0]?.id ?? "");
  const [error, setError] = useState("");

  useEffect(() => {
    setDraft(file.content);
    setError("");
    setConfirmPublicOpen(false);
  }, [file.id, file.version, file.content]);

  useEffect(() => {
    if (!moveTargetSpaceId && spaces[0]?.id) {
      setMoveTargetSpaceId(spaces[0].id);
    }
  }, [moveTargetSpaceId, spaces]);

  const isDeparted = file.departed_at !== null || file.space_id === null;
  const needsCheck = isOwner && needsOriginCheck(file);
  const hasChanges = isOwner && draft !== file.content;
  const provenance = formatMemoryProvenance(file);

  const runAction = async (fn: () => Promise<void>) => {
    setError("");
    try {
      await fn();
    } catch (reason) {
      setError(errorText(reason));
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-4 overflow-y-auto p-4 misty-scrollbar-stable">
      <div className="flex items-start justify-between gap-3">
        <div className="grid min-w-0 gap-1">
          <Text size="title" weight="semibold" tone="bright" wrap>
            {file.path}
          </Text>
          <div className="flex items-center gap-2">
            <Badge
              tone={file.is_public ? "green" : undefined}
              variant={file.is_public ? undefined : "outline"}
            >
              {file.is_public ? "Public" : "Private"}
            </Badge>
            {!isOwner ? (
              <Badge variant="outline">
                <Lock aria-hidden="true" />
                Read-only
              </Badge>
            ) : null}
            <Text size="caption" tone="muted" className="tabular-nums">
              {`Version ${file.version}`}
            </Text>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          {isOwner && !isDeparted ? (
            <div className="flex items-center gap-2">
              <Text size="meta" tone="muted">
                Public
              </Text>
              <Switch
                aria-label="Share publicly in this Space"
                checked={file.is_public}
                disabled={mutating}
                onCheckedChange={(next) => {
                  if (next) {
                    setConfirmPublicOpen(true);
                  } else {
                    void runAction(() => props.onSetPublic(file, false));
                  }
                }}
              />
            </div>
          ) : null}

          {!isOwner && isSpaceOwner && file.is_public ? (
            <Button
              variant="secondary"
              disabled={mutating}
              onClick={() => void runAction(() => props.onSetPublic(file, false))}
            >
              Switch back to private
            </Button>
          ) : null}

          {isOwner ? (
            <Button
              variant="quiet"
              icon={History}
              aria-pressed={historyOpen}
              onClick={() => setHistoryOpen((prev) => !prev)}
            >
              History
            </Button>
          ) : null}
        </div>
      </div>

      <Surface
        tone="well"
        edge="hairline"
        state={needsCheck ? "waiting" : undefined}
        radius="lg"
        className="flex items-center justify-between gap-3 px-3 py-2.5"
      >
        <div className="grid min-w-0 gap-0.5">
          <Text size="meta" tone="bright" wrap>
            {provenance}
          </Text>
          {file.origin !== "you" && file.checked_version >= file.version ? (
            <Text size="caption" tone="muted">
              {`Checked at version ${file.checked_version}`}
            </Text>
          ) : null}
        </div>
        {needsCheck ? (
          <Button
            variant="primary"
            icon={Check}
            disabled={mutating}
            onClick={() => void runAction(() => props.onCheckFile(file))}
          >
            I checked this
          </Button>
        ) : null}
      </Surface>

      {isOwner && isDeparted ? (
        <Surface tone="card" edge="hairline" state="waiting" radius="xl" className="grid gap-3 p-3">
          <div className="flex items-center justify-between gap-2">
            <Text size="control" weight="semibold" tone="bright">
              Space no longer active
            </Text>
            <Badge tone="amber">{formatMoveDeadline(file.move_deadline_at, now)}</Badge>
          </div>
          <Text as="p" size="meta" tone="muted" wrap className="m-0">
            Move this file into another Space as private before the 30-day window ends, or move it
            to Trash.
          </Text>
          {spaces.length > 0 ? (
            <div className="flex items-center gap-2">
              <OptionSelect
                aria-label="Target Space"
                value={moveTargetSpaceId}
                onValueChange={setMoveTargetSpaceId}
                options={spaces.map((space) => ({ value: space.id, label: space.name }))}
              />
              <Button
                variant="primary"
                disabled={mutating || !moveTargetSpaceId}
                onClick={() => void runAction(() => props.onMoveFile(file, moveTargetSpaceId))}
              >
                Move as private
              </Button>
            </div>
          ) : null}
        </Surface>
      ) : null}

      <FieldError message={error} />

      {isOwner ? (
        <div className="flex min-h-48 flex-1 flex-col gap-3">
          <Textarea
            aria-label="Memory Markdown content"
            value={draft}
            disabled={mutating || isDeparted}
            onChange={(event) => setDraft(event.target.value)}
            placeholder="Write Markdown notes for this Space"
            className="min-h-48 flex-1 resize-none"
          />
          <div className="flex items-center justify-between gap-2">
            <Button
              variant="quiet"
              icon={Trash2}
              disabled={mutating}
              onClick={() => void runAction(() => props.onTrashFile(file))}
            >
              Move to Trash
            </Button>
            <Button
              variant="primary"
              disabled={mutating || isDeparted || !hasChanges}
              onClick={() => void runAction(() => props.onSaveContent(file, draft))}
            >
              Save changes
            </Button>
          </div>
        </div>
      ) : (
        <Surface tone="card" edge="hairline" radius="xl" className="min-h-40 flex-1 p-4">
          <Text as="p" size="body" tone="default" wrap className="m-0 whitespace-pre-wrap">
            {file.content || "This shared memory file is empty."}
          </Text>
        </Surface>
      )}

      {isOwner && historyOpen ? (
        <RowGroupSection
          title="Version history"
          count={versions.length}
          description="Up to 20 recent versions are kept. Undo writes the chosen version as a new revision."
        >
          {versionsLoading ? (
            <PaneLoading label="Version history" inline />
          ) : versions.length === 0 ? (
            <RowGroup>
              <ListRow label="No earlier versions yet" />
            </RowGroup>
          ) : (
            versions.slice(0, 20).map((entry) => (
              <ListRow
                key={entry.id}
                label={`Version ${entry.version}`}
                description={[
                  entry.source_detail || entry.origin,
                  new Date(entry.created_at).toLocaleString(),
                ]
                  .filter(Boolean)
                  .join(", ")}
                trailing={
                  entry.version === file.version ? (
                    <Badge tone="blue">Current</Badge>
                  ) : (
                    <Button
                      variant="secondary"
                      size="sm"
                      icon={RotateCcw}
                      disabled={mutating || isDeparted}
                      onClick={() => void runAction(() => props.onUndoToVersion(file, entry))}
                    >
                      Undo
                    </Button>
                  )
                }
              />
            ))
          )}
        </RowGroupSection>
      ) : null}

      <Dialog open={confirmPublicOpen} onOpenChange={setConfirmPublicOpen}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Make this memory file public?</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-3">
            <Text as="p" size="body" tone="muted" wrap className="m-0">
              {`Teammates and agents in ${spaceName} can read this, and anyone who joins later.`}
            </Text>
            <Text as="p" size="caption" tone="muted" wrap className="m-0">
              {`This shares exact version ${file.version} of "${file.path}".`}
            </Text>
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" disabled={mutating} onClick={() => setConfirmPublicOpen(false)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={mutating}
              onClick={() => {
                setConfirmPublicOpen(false);
                void runAction(() => props.onSetPublic(file, true));
              }}
            >
              Make public
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
