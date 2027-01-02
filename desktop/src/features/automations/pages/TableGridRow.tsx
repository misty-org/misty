import { memo } from "react";
import { Copy, Files, Trash2 } from "lucide-react";
import {
  Checkbox,
  cn,
  Input,
  MenuItem,
  MenuSeparator,
  RowActions,
  TableCell,
  TableRow,
  Text,
} from "@misty-ui/desktop";
import type { TableColumn } from "@features/automations/workflowHost";
import { cellText, type CellAt, type TableRowData } from "./tableCells";

/** One row of the table: a box to pick it, its cells to type in, and what can be done to it. */
export const TableGridRow = memo(function TableGridRow({
  row,
  index,
  columns,
  picked,
  cursor,
  from,
  to,
  editing,
  onPick,
  onPoint,
  onEdit,
  onType,
  onEnd,
  onToggle,
  onCopy,
  onDuplicate,
  onDelete,
}: {
  row: TableRowData;
  index: number;
  columns: readonly TableColumn[];
  picked: boolean;
  /** The column the cursor is in, or -1. */
  cursor: number;
  /** The selected columns, or -1. */
  from: number;
  to: number;
  /** What is typed while the cursor's cell is being changed. */
  editing: string | undefined;
  onPick(row: string, on: boolean): void;
  onPoint(at: CellAt, extend: boolean): void;
  onEdit(at: CellAt): void;
  onType(text: string): void;
  onEnd(how: "down" | "right" | "left" | "stay" | "undo"): void;
  onToggle(row: string, column: string, on: boolean): void;
  onCopy(row: string): void;
  onDuplicate(row: string): void;
  onDelete(row: string): void;
}) {
  return (
    <TableRow className="group/row" data-state={picked ? "selected" : undefined}>
      <TableCell className="w-8">
        <Checkbox
          aria-label="Pick this row"
          checked={picked}
          onCheckedChange={(on) => onPick(row.id, on === true)}
        />
      </TableCell>
      {columns.map((column, at) => {
        const here = at === cursor;
        const cell = { row: index, column: at };
        return (
          <TableCell
            key={column.name}
            aria-selected={at >= from && at <= to}
            data-cursor={here || undefined}
            className={cn(
              "max-w-80 min-w-40 cursor-default border-r select-none",
              at >= from && at <= to && "bg-control-hover",
              here && "bg-control-active",
            )}
            onPointerDown={(event) => {
              if (event.button !== 0 || (here && editing !== undefined)) return;
              onPoint(cell, event.shiftKey);
            }}
            onPointerEnter={(event) => {
              if (event.buttons === 1 && editing === undefined) onPoint(cell, true);
            }}
            onDoubleClick={() => {
              if (column.type !== "boolean") onEdit(cell);
            }}
          >
            {here && editing !== undefined ? (
              <Input
                autoFocus
                aria-label={column.name}
                value={editing}
                onChange={(event) => onType(event.target.value)}
                onBlur={() => onEnd("stay")}
                onKeyDown={(event) => {
                  event.stopPropagation();
                  if (event.nativeEvent.isComposing) return;
                  const how = { Enter: "down", Escape: "undo" }[event.key] as
                    | "down"
                    | "undo"
                    | undefined;
                  if (event.key === "Tab") {
                    event.preventDefault();
                    onEnd(event.shiftKey ? "left" : "right");
                  } else if (how) {
                    event.preventDefault();
                    onEnd(how);
                  }
                }}
              />
            ) : column.type === "boolean" ? (
              <Checkbox
                aria-label={column.name}
                tabIndex={-1}
                checked={row[column.name] === true}
                onCheckedChange={(on) => onToggle(row.id, column.name, on === true)}
              />
            ) : (
              <Text
                size="control"
                className={cn("block", column.type === "number" && "text-right tabular-nums")}
              >
                {cellText(row[column.name])}
              </Text>
            )}
          </TableCell>
        );
      })}
      <TableCell className="w-10">
        <RowActions label="Row actions">
          {() => (
            <>
              <MenuItem icon={Copy} label="Copy" onSelect={() => onCopy(row.id)} />
              <MenuItem icon={Files} label="Duplicate" onSelect={() => onDuplicate(row.id)} />
              <MenuSeparator />
              <MenuItem icon={Trash2} label="Delete" danger onSelect={() => onDelete(row.id)} />
            </>
          )}
        </RowActions>
      </TableCell>
    </TableRow>
  );
});
