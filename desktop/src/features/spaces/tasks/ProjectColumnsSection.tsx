import { ArrowDown, ArrowUp, Pencil, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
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
  taskStatusName,
} from "@misty/ui";
import {
  addedColumn,
  changedColumn,
  columnKinds,
  columnNameLimit,
  fewestColumns,
  movedColumn,
  type ColumnDraft,
} from "@misty/work/tasks/project_columns";
import { type ColumnKind } from "@misty/work/tasks/task_types";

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

export function ProjectColumnsSection({
  columns,
  manage,
  onSave,
}: {
  columns: ColumnDraft[];
  manage: boolean;
  onSave(next: ColumnDraft[]): void;
}) {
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
      {columns.map((column, index) => (
        <SettingsRow
          key={column.id || `new:${index}`}
          label={column.name}
          description={taskStatusName(column.kind)}
        >
          <div className="flex items-center gap-2">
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
                    label="Move up"
                    disabled={index === 0}
                    onClick={() => onSave(movedColumn(columns, index, -1))}
                  >
                    <ArrowUp />
                  </IconButton>
                  <IconButton
                    label="Move down"
                    disabled={index === columns.length - 1}
                    onClick={() => onSave(movedColumn(columns, index, 1))}
                  >
                    <ArrowDown />
                  </IconButton>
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
      ))}
    </SettingsSection>
  );
}
