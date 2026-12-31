import { useEffect, useRef, useState } from "react";
import { ArrowDown, ArrowUp, Columns3, Plus, X } from "lucide-react";
import {
  Button,
  Checkbox,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  Pressable,
  Table,
  TableBody,
  TableHead,
  TableHeader,
  TableRow,
  Text,
} from "@misty-ui/desktop";
import type { TableColumn } from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import {
  boxOf,
  cellText,
  copiedCells,
  emptyCell,
  pastedCells,
  type CellAt,
  type TableOrder,
  type TableRowData,
} from "./tableCells";
import { TableGridRow } from "./TableGridRow";

/** New values for some cells of one row. */
export interface RowChange {
  row: string;
  /** What was typed or pasted, still to be read as the column's kind, or a value as it is. */
  data: Record<string, { text: string } | { value: unknown }>;
}

function ColumnHead({
  column,
  order,
  onOrder,
  onColumns,
}: {
  column: TableColumn;
  order: TableOrder | null;
  onOrder(order: TableOrder | null): void;
  onColumns(): void;
}) {
  const own = order?.column === column.name ? order : null;
  const sort = (down: boolean) =>
    onOrder(own?.down === down ? null : { column: column.name, down });
  return (
    <TableHead
      className="border-r"
      aria-sort={own ? (own.down ? "descending" : "ascending") : undefined}
    >
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Pressable wash="text" className="flex w-full items-center gap-1 text-left">
            <Text size="meta" className="min-w-0 flex-1">
              {column.name}
            </Text>
            {own ? own.down ? <ArrowDown /> : <ArrowUp /> : null}
          </Pressable>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start">
          <MenuCheckItem
            icon={ArrowUp}
            label="Sort up"
            checked={own?.down === false}
            onCheckedChange={() => sort(false)}
          />
          <MenuCheckItem
            icon={ArrowDown}
            label="Sort down"
            checked={own?.down === true}
            onCheckedChange={() => sort(true)}
          />
          {own ? <MenuItem icon={X} label="Don’t sort" onSelect={() => onOrder(null)} /> : null}
          <MenuSeparator />
          <MenuItem icon={Columns3} label="Change columns" onSelect={onColumns} />
        </DropdownMenuContent>
      </DropdownMenu>
    </TableHead>
  );
}

/** The rows of a table, worked in with the keyboard the way a spreadsheet is. */
export function TableGrid({
  rows,
  columns,
  picked,
  onPicked,
  order,
  onOrder,
  onColumns,
  onChange,
  onAdd,
  onDelete,
  onUndo,
  onRedo,
  foot,
}: {
  rows: readonly TableRowData[];
  columns: readonly TableColumn[];
  picked: readonly string[];
  onPicked(rows: readonly string[]): void;
  order: TableOrder | null;
  onOrder(order: TableOrder | null): void;
  onColumns(): void;
  /** Changes cells. What doesn't fit its column is said, and nothing changes. */
  onChange(changes: readonly RowChange[]): void;
  onAdd(rows: readonly RowChange["data"][]): void;
  onDelete(rows: readonly string[]): void;
  onUndo(): void;
  onRedo(): void;
  foot?: React.ReactNode;
}) {
  const [cursor, setCursor] = useState<CellAt | null>(null);
  const [corner, setCorner] = useState<CellAt | null>(null);
  const [editing, setEditing] = useState<string>();
  const grid = useRef<HTMLDivElement>(null);
  const box = cursor && boxOf(cursor, corner ?? cursor);

  useEffect(() => {
    grid.current
      ?.querySelector('[data-cursor="true"]')
      ?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [cursor]);

  const inside = ({ row, column }: CellAt): CellAt => ({
    row: Math.min(Math.max(0, row), rows.length - 1),
    column: Math.min(Math.max(0, column), columns.length - 1),
  });
  const go = (at: CellAt, extend = false) => {
    if (extend && cursor) setCorner(inside(at));
    else {
      setCursor(inside(at));
      setCorner(null);
    }
  };
  const begin = (at: CellAt, text?: string) => {
    const [row, column] = [rows[at.row], columns[at.column]];
    if (!row || !column || column.type === "boolean") return;
    setCursor(at);
    setCorner(null);
    setEditing(text ?? cellText(row[column.name]));
  };
  /** The same change to every selected cell. */
  const each = (make: (row: TableRowData, column: TableColumn) => RowChange["data"][string]) => {
    if (!box) return;
    onChange(
      rows.slice(box.top, box.bottom + 1).map((row) => ({
        row: row.id,
        data: Object.fromEntries(
          columns.slice(box.left, box.right + 1).map((column) => [column.name, make(row, column)]),
        ),
      })),
    );
  };
  const clear = () => each((_, column) => ({ value: emptyCell(column.type) }));
  const end = (how: "down" | "right" | "left" | "stay" | "undo") => {
    if (editing === undefined || !cursor) return;
    setEditing(undefined);
    const [row, column] = [rows[cursor.row], columns[cursor.column]];
    if (how !== "undo" && row && column && editing !== cellText(row[column.name]))
      onChange([{ row: row.id, data: { [column.name]: { text: editing } } }]);
    if (how === "stay") return;
    grid.current?.focus({ preventScroll: true });
    if (how === "down") go({ ...cursor, row: cursor.row + 1 });
    else if (how !== "undo") go({ ...cursor, column: cursor.column + (how === "right" ? 1 : -1) });
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.target !== grid.current || !cursor || event.altKey) return;
    const command = event.metaKey || event.ctrlKey;
    const from = event.shiftKey ? (corner ?? cursor) : cursor;
    const far = command ? Infinity : 1;
    const step = {
      ArrowUp: { row: -far, column: 0 },
      ArrowDown: { row: far, column: 0 },
      ArrowLeft: { row: 0, column: -far },
      ArrowRight: { row: 0, column: far },
    }[event.key];
    const column = columns[cursor.column];
    let act: (() => void) | undefined;
    if (step)
      act = () =>
        go({ row: from.row + step.row, column: from.column + step.column }, event.shiftKey);
    else if (event.key === "Tab") {
      const next = cursor.column + (event.shiftKey ? -1 : 1);
      // At either end, Tab leaves the table as it does anywhere.
      if (next >= 0 && next < columns.length) act = () => go({ ...cursor, column: next });
    } else if (event.key === "Enter" || event.key === "F2")
      act = () => (column?.type === "boolean" ? flip() : begin(cursor));
    else if (event.key === " " && column?.type === "boolean") act = flip;
    else if (event.key === "Delete" || event.key === "Backspace")
      act = () => {
        if (!command) clear();
        else if (box) onDelete(rows.slice(box.top, box.bottom + 1).map(({ id }) => id));
      };
    else if (event.key === "Escape")
      act = () => {
        if (corner) setCorner(null);
        else setCursor(null);
      };
    else if (command) {
      act = {
        a: () => {
          setCursor({ row: 0, column: 0 });
          setCorner({ row: rows.length - 1, column: columns.length - 1 });
        },
        z: event.shiftKey ? onRedo : onUndo,
        // Every selected row takes what the first one holds.
        d: () => {
          const first = box && rows[box.top];
          if (first) each((_, { name }) => ({ value: first[name] ?? null }));
        },
      }[event.key.toLowerCase()];
    } else if (event.key.length === 1) act = () => begin(cursor, event.key);
    if (!act) return;
    event.preventDefault();
    event.stopPropagation();
    act();
  };
  const flip = () => {
    const row = cursor && rows[cursor.row];
    const column = cursor && columns[cursor.column];
    if (row && column)
      each((_, { name, type }) => ({
        value: type === "boolean" ? row[column.name] !== true : row[name],
      }));
  };

  const onPaste = (event: React.ClipboardEvent) => {
    if (event.target !== grid.current || !box) return;
    const cells = pastedCells(event.clipboardData.getData("text/plain"));
    event.preventDefault();
    // One copied cell fills everything that is selected.
    if (cells.length === 1 && cells[0]!.length === 1) {
      each(() => ({ text: cells[0]![0]! }));
      return;
    }
    const data = cells.map((texts) =>
      Object.fromEntries(
        texts
          .slice(0, columns.length - box.left)
          .map((text, at) => [columns[box.left + at]!.name, { text }]),
      ),
    );
    const fits = rows.length - box.top;
    onChange(data.slice(0, fits).map((own, at) => ({ row: rows[box.top + at]!.id, data: own })));
    if (data.length > fits) onAdd(data.slice(fits));
    setCorner(inside({ row: box.top + cells.length - 1, column: box.left + cells[0]!.length - 1 }));
  };
  const onCopy = (event: React.ClipboardEvent, cut: boolean) => {
    if (event.target !== grid.current || !box) return;
    event.preventDefault();
    event.clipboardData.setData("text/plain", copiedCells(rows, columns, box));
    if (cut) clear();
  };

  // The rows are kept as they are while only the cursor moves, so what they call stays the same.
  const now = useRef({
    rows,
    columns,
    picked,
    go,
    begin,
    end,
    onPicked,
    onChange,
    onAdd,
    onDelete,
  });
  now.current = { rows, columns, picked, go, begin, end, onPicked, onChange, onAdd, onDelete };
  const [calls] = useState(() => ({
    onPick: (row: string, on: boolean) =>
      now.current.onPicked(
        on ? [...now.current.picked, row] : now.current.picked.filter((each) => each !== row),
      ),
    onPoint: (at: CellAt, extend: boolean) => {
      now.current.go(at, extend);
      // The press itself would give the focus to nothing.
      requestAnimationFrame(() => grid.current?.focus({ preventScroll: true }));
    },
    onEdit: (at: CellAt) => now.current.begin(at),
    onType: (text: string) => setEditing(text),
    onEnd: (how: "down" | "right" | "left" | "stay" | "undo") => now.current.end(how),
    onToggle: (row: string, column: string, on: boolean) =>
      now.current.onChange([{ row, data: { [column]: { value: on } } }]),
    onCopy: (id: string) => {
      const at = now.current.rows.findIndex((each) => each.id === id);
      const right = now.current.columns.length - 1;
      void navigator.clipboard.writeText(
        copiedCells(now.current.rows, now.current.columns, {
          top: at,
          bottom: at,
          left: 0,
          right,
        }),
      );
    },
    onDuplicate: (id: string) => {
      const row = now.current.rows.find((each) => each.id === id);
      if (!row) return;
      now.current.onAdd([
        Object.fromEntries(
          now.current.columns
            .filter(({ name }) => row[name] !== undefined)
            .map(({ name }) => [name, { value: row[name] }]),
        ),
      ]);
    },
    onDelete: (id: string) => now.current.onDelete([id]),
  }));

  const all = rows.length > 0 && rows.every(({ id }) => picked.includes(id));
  return (
    <div
      ref={grid}
      role="grid"
      aria-label="Rows"
      aria-multiselectable="true"
      tabIndex={0}
      className="misty-scrollbar-rounded h-full overflow-auto px-3 pb-6 outline-none"
      onKeyDown={onKeyDown}
      onFocus={(event) => {
        if (event.target === grid.current && !cursor && rows.length) go({ row: 0, column: 0 });
      }}
      onPaste={onPaste}
      onCopy={(event) => onCopy(event, false)}
      onCut={(event) => onCopy(event, true)}
    >
      <Table unwrapped>
        <TableHeader>
          <TableRow>
            <TableHead className="w-8">
              <Checkbox
                aria-label="Pick every row"
                checked={all ? true : picked.length ? "indeterminate" : false}
                onCheckedChange={(on) => onPicked(on === true ? rows.map(({ id }) => id) : [])}
              />
            </TableHead>
            {columns.map((column) => (
              <ColumnHead
                key={column.name}
                column={column}
                order={order}
                onOrder={onOrder}
                onColumns={onColumns}
              />
            ))}
            <TableHead aria-label="Actions" />
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.map((row, index) => {
            const within = box && index >= box.top && index <= box.bottom;
            const here = cursor?.row === index;
            return (
              <TableGridRow
                key={row.id}
                row={row}
                index={index}
                columns={columns}
                picked={picked.includes(row.id)}
                cursor={here ? cursor.column : -1}
                from={within ? box.left : -1}
                to={within ? box.right : -1}
                editing={here ? editing : undefined}
                {...calls}
              />
            );
          })}
        </TableBody>
      </Table>
      <div className="flex items-center gap-2 pt-2">
        <Button variant="quiet" icon={Plus} onClick={() => onAdd([{}])}>
          New row
        </Button>
        {foot}
      </div>
    </div>
  );
}
