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
import { type ColumnKind } from "./task_types";

const kinds: ColumnKind[] = ["todo", "in_progress", "in_review", "done"];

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
          maxLength={40}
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
  columns: { id: string; name: string; kind: ColumnKind }[];
  manage: boolean;
  onSave(next: { id: string; name: string; kind: ColumnKind }[]): void;
}) {
  return (
    <SettingsSection
      title="Columns"
      action={
        manage
          ? {
              label: "Add column",
              icon: Plus,
              onSelect: () => onSave([...columns, { id: "", name: "New column", kind: "todo" }]),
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
                    onSave(
                      columns.map((item, at) =>
                        at === index ? { ...item, kind: kind as ColumnKind } : item,
                      ),
                    )
                  }
                  options={kinds.map((kind) => ({
                    value: kind,
                    label: `Counts as ${taskStatusName(kind).toLowerCase()}`,
                  }))}
                />
                <RowTools>
                  <RenameColumn
                    name={column.name}
                    onRename={(name) =>
                      onSave(columns.map((item, at) => (at === index ? { ...item, name } : item)))
                    }
                  />
                  <IconButton
                    label="Move up"
                    disabled={index === 0}
                    onClick={() => {
                      const next = [...columns];
                      [next[index - 1], next[index]] = [next[index], next[index - 1]];
                      onSave(next);
                    }}
                  >
                    <ArrowUp />
                  </IconButton>
                  <IconButton
                    label="Move down"
                    disabled={index === columns.length - 1}
                    onClick={() => {
                      const next = [...columns];
                      [next[index + 1], next[index]] = [next[index], next[index + 1]];
                      onSave(next);
                    }}
                  >
                    <ArrowDown />
                  </IconButton>
                  <IconButton
                    label="Remove column"
                    disabled={columns.length <= 2}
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
