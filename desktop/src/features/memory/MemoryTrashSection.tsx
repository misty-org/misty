import { useState } from "react";
import { RotateCcw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  ConfirmDeleteDialog,
  ListRow,
  OptionSelect,
  RowGroupSection,
  Surface,
  Text,
  useNow,
} from "@misty/ui";
import type { MemoryFileRecord } from "@misty/work/memory/memory_file_types";
import type { MemorySpaceSummary } from "@misty/work/memory/memory_tree";
import { formatMoveDeadline } from "./memory_tree_adapter";

export function DepartedFilesBanner(props: {
  files: readonly MemoryFileRecord[];
  spaces: readonly MemorySpaceSummary[];
  mutating: boolean;
  onMove: (file: MemoryFileRecord, targetSpaceId: string) => Promise<void>;
  onTrash: (file: MemoryFileRecord) => Promise<void>;
}) {
  const now = useNow();
  const [targetSpaceId, setTargetSpaceId] = useState(props.spaces[0]?.id ?? "");

  if (props.files.length === 0) return null;
  const resolvedSpaceId = targetSpaceId || props.spaces[0]?.id || "";

  return (
    <Surface
      tone="card"
      edge="hairline"
      state="waiting"
      radius="xl"
      role="region"
      aria-label="Files from Spaces you left"
      className="grid gap-2 p-3"
    >
      <div className="flex items-center justify-between gap-2">
        <Text size="control" weight="semibold" tone="bright">
          Move files from left Spaces
        </Text>
        <Badge tone="amber">{props.files.length}</Badge>
      </div>
      <Text as="p" size="caption" tone="muted" wrap className="m-0">
        Choose a Space to move these files as private within 30 days, or move them to Trash.
      </Text>
      {props.spaces.length > 0 ? (
        <OptionSelect
          aria-label="Destination Space"
          value={resolvedSpaceId}
          onValueChange={setTargetSpaceId}
          options={props.spaces.map((space) => ({ value: space.id, label: space.name }))}
        />
      ) : null}
      <div className="grid gap-1">
        {props.files.map((file) => (
          <ListRow
            key={file.id}
            label={file.path}
            description={formatMoveDeadline(file.move_deadline_at, now)}
            trailing={
              <div className="flex shrink-0 items-center gap-1">
                {resolvedSpaceId ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={props.mutating}
                    onClick={() => void props.onMove(file, resolvedSpaceId)}
                  >
                    Move
                  </Button>
                ) : null}
                <Button
                  variant="quiet"
                  size="sm"
                  disabled={props.mutating}
                  onClick={() => void props.onTrash(file)}
                >
                  Trash
                </Button>
              </div>
            }
          />
        ))}
      </div>
    </Surface>
  );
}

export function MemoryTrashSection(props: {
  trashedFiles: readonly MemoryFileRecord[];
  mutating: boolean;
  onRestore: (file: MemoryFileRecord) => Promise<void>;
  onEmptyTrash: () => Promise<void>;
}) {
  const [confirmEmpty, setConfirmEmpty] = useState(false);

  if (props.trashedFiles.length === 0) return null;

  return (
    <>
      <RowGroupSection
        title="Trash"
        count={props.trashedFiles.length}
        description="Restored files always come back private."
        action={{
          label: "Empty trash",
          icon: Trash2,
          onSelect: () => setConfirmEmpty(true),
        }}
      >
        {props.trashedFiles.map((file) => (
          <ListRow
            key={file.id}
            label={file.path}
            description="Restores as private"
            trailing={
              <Button
                variant="secondary"
                size="sm"
                icon={RotateCcw}
                disabled={props.mutating}
                onClick={() => void props.onRestore(file)}
              >
                Restore
              </Button>
            }
          />
        ))}
      </RowGroupSection>

      <ConfirmDeleteDialog
        open={confirmEmpty}
        onOpenChange={setConfirmEmpty}
        title="Empty memory trash?"
        what="Every trashed memory file and its version history will be permanently deleted."
        confirmLabel="Empty trash"
        onConfirm={async () => {
          await props.onEmptyTrash();
          setConfirmEmpty(false);
        }}
      />
    </>
  );
}
