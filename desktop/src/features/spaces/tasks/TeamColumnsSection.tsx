import { GripVertical, Pencil, Plus, Trash2 } from "lucide-react";
import { useId, useState } from "react";
import {
  IconButton,
  Input,
  OptionSelect,
  Popover,
  PopoverContent,
  PopoverTrigger,
  RowTools,
  SettingsRow,
  SettingsSection,
  TaskStatusMark,
  Text,
  reorderIds,
  taskStatusName,
  usePointerReorder,
} from "@misty-ui/desktop";
import {
  addedColumn,
  changedColumn,
  columnKinds,
  columnNameLimit,
  fewestColumns,
  type ColumnDraft,
} from "@misty/core/tasks/teamColumns";
import { type ColumnKind } from "@misty/core/tasks/taskTypes";

function RenameColumn({ name, onRename }: { name: string; onRename(name: string): void }) {
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState(name);
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (next) setDraft(name);
      }}
    >
      <PopoverTrigger asChild>
        <IconButton label="Rename column">
          <Pencil />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent size="sm" align="end">
        <Input
          autoFocus
          aria-label="Column name"
          value={draft}
          maxLength={columnNameLimit}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && draft.trim()) {
              onRename(draft.trim());
              setOpen(false);
            }
          }}
        />
      </PopoverContent>
    </Popover>
  );
}

export function TeamColumnsSection({
  columns,
  manage,
  onSave,
}: {
  columns: ColumnDraft[];
  manage: boolean;
  onSave(next: ColumnDraft[]): void;
}) {
  const scope = useId();
  const keys = columns.map((column, index) => column.id || `new:${index}`);
  const move = (id: string, target: string, after: boolean) => {
    const nextKeys = reorderIds(keys, [id], target, after);
    const byKey = new Map(columns.map((column, index) => [keys[index]!, column]));
    onSave(nextKeys.map((key) => byKey.get(key)!).filter(Boolean));
  };
  const reorder = usePointerReorder<HTMLDivElement>({
    scope,
    axis: "y",
    getDrag: (id) => {
      const index = keys.indexOf(id);
      const column = columns[index];
      return column ? { id, label: column.name } : null;
    },
    onDrop: (drag, target, after) => {
      if (manage) move(drag.id, target, after);
    },
    onKeyboardMove: (id, direction) => {
      if (!manage) return;
      const target = keys[keys.indexOf(id) + direction];
      if (target) move(id, target, direction === 1);
    },
  });
  return (
    <SettingsSection
      title="Columns"
      action={
        manage
          ? {
              label: "Add column",
              icon: Plus,
              onSelect: () => onSave(addedColumn(columns)),
            }
          : undefined
      }
    >
      <div {...(manage ? reorder : {})} className="flex flex-col">
        {columns.map((column, index) => {
          const key = keys[index]!;
          return (
            <div key={key} data-reorder-item={manage ? key : undefined}>
              <SettingsRow
                label={column.name}
                description={taskStatusName(column.kind)}
                leading={
                  manage ? (
                    <Text
                      bare
                      tone="muted"
                      data-reorder-handle=""
                      data-reorder-preview=""
                      className="flex shrink-0 cursor-grab opacity-60 active:cursor-grabbing"
                    >
                      <GripVertical aria-hidden className="size-(--ui-icon-detail)" />
                    </Text>
                  ) : undefined
                }
              >
                <div className="flex items-center gap-2" data-reorder-ignore="">
                  <TaskStatusMark status={column.kind} />
                  {manage ? (
                    <>
                      <OptionSelect
                        value={column.kind}
                        onValueChange={(kind) =>
                          onSave(changedColumn(columns, index, { kind: kind as ColumnKind }))
                        }
                        options={columnKinds.map((kind) => ({
                          value: kind,
                          label: `Counts as ${taskStatusName(kind).toLowerCase()}`,
                        }))}
                      />
                      <RowTools>
                        <RenameColumn
                          name={column.name}
                          onRename={(name) => onSave(changedColumn(columns, index, { name }))}
                        />
                        <IconButton
                          label="Remove column"
                          disabled={columns.length <= fewestColumns}
                          onClick={() => onSave(columns.filter((_, at) => at !== index))}
                        >
                          <Trash2 />
                        </IconButton>
                      </RowTools>
                    </>
                  ) : null}
                </div>
              </SettingsRow>
            </div>
          );
        })}
      </div>
    </SettingsSection>
  );
}
