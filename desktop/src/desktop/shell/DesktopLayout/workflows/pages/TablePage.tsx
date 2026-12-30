import { useCallback, useEffect, useState } from "react";
import { ArrowLeft, Columns3, Download, Plus, Trash2, X } from "lucide-react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  Input,
  OptionSelect,
  PaneLoading,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
  Text,
} from "@misty/ui";
import { download, fileNameOf } from "@/desktop/shell/DesktopLayout/workflows/workflow_files";
import {
  askHost,
  attempt,
  onWorkflowEvent,
  type TableColumn,
  type TableInfo,
} from "@/desktop/shell/DesktopLayout/workflows/workflow_host";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflow_lists";
import { openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflow_paths";
import { writeCsv } from "./csv";

type Row = { id: string } & Record<string, unknown>;

const cellText = (value: unknown) =>
  value === null || value === undefined
    ? ""
    : typeof value === "object"
      ? JSON.stringify(value)
      : String(value);

function readCell(text: string, type: TableColumn["type"]): unknown {
  if (type === "text") return text;
  if (!text.trim()) return null;
  if (type === "number") {
    const number = Number(text);
    if (Number.isNaN(number)) throw new Error("That column holds numbers.");
    return number;
  }
  if (type === "boolean") return /^(true|yes|1)$/i.test(text.trim());
  try {
    return JSON.parse(text);
  } catch {
    throw new Error("That column holds JSON.");
  }
}

function Cell({
  row,
  column,
  onSave,
}: {
  row: Row;
  column: TableColumn;
  onSave(value: unknown): void;
}) {
  const now = cellText(row[column.name]);
  const [text, setText] = useState(now);
  useEffect(() => setText(now), [now]);
  if (column.type === "boolean")
    return (
      <Checkbox
        aria-label={column.name}
        checked={row[column.name] === true}
        onCheckedChange={(on) => onSave(on === true)}
      />
    );
  return (
    <Input
      aria-label={column.name}
      value={text}
      onChange={(event) => setText(event.target.value)}
      onKeyDown={(event) => {
        if (event.key === "Enter") event.currentTarget.blur();
        if (event.key === "Escape") setText(now);
      }}
      onBlur={() => {
        if (text === now) return;
        void attempt(async () => {
          try {
            onSave(readCell(text, column.type));
          } catch (error) {
            setText(now);
            throw error;
          }
        });
      }}
    />
  );
}

const types = [
  { value: "text", label: "Text" },
  { value: "number", label: "Number" },
  { value: "boolean", label: "Yes or no" },
  { value: "json", label: "JSON" },
];

function ColumnsDialog({ table, onClose }: { table: TableInfo; onClose(): void }) {
  const [columns, setColumns] = useState(table.columns);
  const names = columns.map(({ name }) => name.trim().toLowerCase());
  const ready = names.every(Boolean) && new Set(names).size === names.length && names.length > 0;
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>Columns</DialogTitle>
          <DialogDescription>
            A column that is renamed or removed no longer shows what its rows held.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-2">
            {columns.map((column, index) => (
              <div key={index} className="grid grid-cols-[1fr_9rem_auto] items-center gap-2">
                <Input
                  aria-label="Name"
                  placeholder="Name"
                  value={column.name}
                  onChange={(event) =>
                    setColumns(columns.with(index, { ...column, name: event.target.value }))
                  }
                />
                <OptionSelect
                  aria-label="Type"
                  value={column.type}
                  options={types}
                  onValueChange={(type) =>
                    setColumns(
                      columns.with(index, { ...column, type: type as TableColumn["type"] }),
                    )
                  }
                />
                <IconButton
                  size="sm"
                  label="Remove"
                  onClick={() => setColumns(columns.filter((_, at) => at !== index))}
                >
                  <X />
                </IconButton>
              </div>
            ))}
            <div>
              <Button
                variant="quiet"
                icon={Plus}
                onClick={() => setColumns([...columns, { name: "", type: "text" }])}
              >
                Add a column
              </Button>
            </div>
          </div>
        </DialogBody>
        <DialogFooter>
          <Button
            variant="primary"
            disabled={!ready}
            onClick={() =>
              void attempt(async () => {
                await askHost("table.save", {
                  id: table.id,
                  name: table.name,
                  columns: columns.map((column) => ({ ...column, name: column.name.trim() })),
                });
                onClose();
              })
            }
          >
            Apply
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

const pageSize = 200;

/** One table: its rows, changed in place. */
export function TablePage({ id }: { id: string }) {
  const { items, problem, reload } = useList("tables");
  const table = items?.find((each) => each.id === id);
  const [rows, setRows] = useState<Row[] | null>(null);
  const [total, setTotal] = useState(0);
  const [shown, setShown] = useState(pageSize);
  const [picked, setPicked] = useState<readonly string[]>([]);
  const [columns, setColumns] = useState(false);

  const read = useCallback(async () => {
    const found = await attempt(async () => {
      const all: Row[] = [];
      let count = 0;
      do {
        const page = await askHost<{ rows: Row[]; total: number }>("table.rows", {
          table: id,
          from: all.length,
        });
        all.push(...page.rows);
        count = page.total;
        if (!page.rows.length) break;
      } while (all.length < Math.min(shown, count));
      return { all, count };
    });
    if (!found) return;
    setRows(found.all);
    setTotal(found.count);
  }, [id, shown]);
  useEffect(() => {
    void read();
    return onWorkflowEvent((event) => {
      if (event.kind === "changed" && event.what === "table") void read();
    });
  }, [read]);

  if (!table)
    return problem ? (
      <ErrorState
        title="Tables couldn’t load"
        line={problem}
        explain
        action={{ label: "Try again", onClick: reload }}
      />
    ) : items ? (
      <EmptyState title="This table is gone" />
    ) : (
      <PaneLoading label="Opening the table" />
    );

  const saveAs = () =>
    void attempt(async () => {
      const all: Row[] = [];
      for (;;) {
        const page = await askHost<{ rows: Row[]; total: number }>("table.rows", {
          table: id,
          from: all.length,
        });
        all.push(...page.rows);
        if (!page.rows.length || all.length >= page.total) break;
      }
      const names = table.columns.map(({ name }) => name);
      const text = writeCsv([names, ...all.map((row) => names.map((name) => row[name]))]);
      download(fileNameOf(table.name, "csv"), text, "text/csv");
    });

  return (
    <FramedPage
      header={
        <FramedBar
          aria-label={table.name}
          start={
            <>
              <IconButton label="All tables" onClick={() => openPlace({ view: "tables" })}>
                <ArrowLeft />
              </IconButton>
              <Text size="control" weight="medium">
                {table.name}
              </Text>
            </>
          }
        >
          {picked.length ? (
            <Button
              variant="danger"
              icon={Trash2}
              onClick={() =>
                void attempt(async () => {
                  await askHost("table.drop", { rows: picked });
                  setPicked([]);
                })
              }
            >
              {picked.length === 1 ? "Delete 1 row" : `Delete ${picked.length} rows`}
            </Button>
          ) : null}
          <IconButton label="Export CSV" onClick={saveAs}>
            <Download />
          </IconButton>
          <Button variant="secondary" icon={Columns3} onClick={() => setColumns(true)}>
            Columns
          </Button>
          <Button
            variant="primary"
            icon={Plus}
            onClick={() => void attempt(() => askHost("table.add", { table: id, rows: [{}] }))}
          >
            New row
          </Button>
        </FramedBar>
      }
    >
      {!rows ? (
        <PaneLoading label="Opening the rows" />
      ) : !rows.length ? (
        <EmptyState title="No rows yet" />
      ) : (
        <div className="misty-scrollbar-rounded h-full overflow-auto px-3 pb-6">
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead aria-label="Pick" className="w-8" />
                {table.columns.map(({ name }) => (
                  <TableHead key={name}>{name}</TableHead>
                ))}
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((row) => (
                <TableRow
                  key={row.id}
                  data-state={picked.includes(row.id) ? "selected" : undefined}
                >
                  <TableCell>
                    <Checkbox
                      aria-label="Pick this row"
                      checked={picked.includes(row.id)}
                      onCheckedChange={(on) =>
                        setPicked(
                          on === true
                            ? [...picked, row.id]
                            : picked.filter((each) => each !== row.id),
                        )
                      }
                    />
                  </TableCell>
                  {table.columns.map((column) => (
                    <TableCell key={column.name} className="min-w-40">
                      <Cell
                        row={row}
                        column={column}
                        onSave={(value) => {
                          setRows((now) =>
                            (now ?? []).map((each) =>
                              each.id === row.id ? { ...each, [column.name]: value } : each,
                            ),
                          );
                          void attempt(() =>
                            askHost("table.set", {
                              table: id,
                              row: row.id,
                              data: { [column.name]: value },
                            }),
                          );
                        }}
                      />
                    </TableCell>
                  ))}
                </TableRow>
              ))}
            </TableBody>
          </Table>
          {rows.length < total ? (
            <div className="flex justify-center pt-3">
              <Button variant="quiet" onClick={() => setShown(rows.length + pageSize)}>
                Show more
              </Button>
            </div>
          ) : null}
        </div>
      )}
      {columns ? <ColumnsDialog table={table} onClose={() => setColumns(false)} /> : null}
    </FramedPage>
  );
}
