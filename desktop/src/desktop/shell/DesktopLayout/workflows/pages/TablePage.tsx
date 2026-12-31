import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, Columns3, Download, Plus, Table2, Trash2, X } from "lucide-react";
import {
  Button,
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
  notify,
  PaneLoading,
  SearchField,
  Text,
} from "@misty-ui/desktop";
import { download, fileNameOf } from "@/desktop/shell/DesktopLayout/workflows/workflowFiles";
import {
  askHost,
  attempt,
  onWorkflowEvent,
  type TableColumn,
  type TableInfo,
} from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflowPaths";
import { writeCsv } from "./csv";
import { arranged, readCell, type TableOrder, type TableRowData } from "./tableCells";
import { TableGrid, type RowChange } from "./TableGrid";

/** What some rows held before a change and hold after it. */
type Step = { row: string; before: Record<string, unknown>; after: Record<string, unknown> }[];
const mostSteps = 100;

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
  const [rows, setRows] = useState<TableRowData[] | null>(null);
  const [total, setTotal] = useState(0);
  const [shown, setShown] = useState(pageSize);
  const [picked, setPicked] = useState<readonly string[]>([]);
  const [columns, setColumns] = useState(false);
  const [search, setSearch] = useState("");
  const [order, setOrder] = useState<TableOrder | null>(null);
  const past = useRef<Step[]>([]);
  const future = useRef<Step[]>([]);
  // A search and an order are for all of the rows, not only those that were read so far.
  const everything = Boolean(search.trim()) || order !== null;

  const read = useCallback(async () => {
    const found = await attempt(async () => {
      const all: TableRowData[] = [];
      let count = 0;
      do {
        const page = await askHost<{ rows: TableRowData[]; total: number }>("table.rows", {
          table: id,
          from: all.length,
        });
        all.push(...page.rows);
        count = page.total;
        if (!page.rows.length) break;
      } while (all.length < (everything ? count : Math.min(shown, count)));
      return { all, count };
    });
    if (!found) return;
    setRows(found.all);
    setTotal(found.count);
  }, [id, shown, everything]);
  useEffect(() => {
    void read();
    return onWorkflowEvent((event) => {
      if (event.kind === "changed" && event.what === "table") void read();
    });
  }, [read]);

  const arrangedRows = useMemo(
    () => arranged(rows ?? [], table?.columns ?? [], search, order),
    [rows, table?.columns, search, order],
  );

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

  const write = (step: { row: string; data: Record<string, unknown> }[]) => {
    const changed = new Map(step.map(({ row, data }) => [row, data]));
    setRows((now) =>
      (now ?? []).map((row) => (changed.has(row.id) ? { ...row, ...changed.get(row.id) } : row)),
    );
    void attempt(async () => {
      try {
        for (const { row, data } of step) await askHost("table.set", { table: id, row, data });
      } catch (error) {
        await read();
        throw error;
      }
    });
  };
  const typeOf = new Map(table.columns.map(({ name, type }) => [name, type]));
  const valuesOf = (data: RowChange["data"]) =>
    Object.fromEntries(
      Object.entries(data).map(([name, given]) => [
        name,
        "text" in given ? readCell(given.text, typeOf.get(name) ?? "text") : given.value,
      ]),
    );
  const change = (changes: readonly RowChange[]) =>
    void attempt(async () => {
      const old = new Map((rows ?? []).map((row) => [row.id, row]));
      const step: Step = changes.map(({ row, data }) => {
        const after = valuesOf(data);
        const before = Object.fromEntries(
          Object.keys(after).map((name) => [name, old.get(row)?.[name] ?? null]),
        );
        return { row, before, after };
      });
      past.current = [...past.current.slice(1 - mostSteps), step];
      future.current = [];
      write(step.map(({ row, after }) => ({ row, data: after })));
    });
  const undo = () => {
    const step = past.current.pop();
    if (!step) return;
    future.current.push(step);
    write(step.map(({ row, before }) => ({ row, data: before })));
  };
  const redo = () => {
    const step = future.current.pop();
    if (!step) return;
    past.current.push(step);
    write(step.map(({ row, after }) => ({ row, data: after })));
  };
  const add = (made: readonly RowChange["data"][]) =>
    void attempt(async () => {
      await askHost("table.add", { table: id, rows: made.map(valuesOf) });
    });
  const drop = (gone: readonly string[]) =>
    void attempt(async () => {
      const kept = (rows ?? []).filter((row) => gone.includes(row.id));
      await askHost("table.drop", { rows: gone });
      setPicked((now) => now.filter((each) => !gone.includes(each)));
      notify({
        message: gone.length === 1 ? "1 row deleted" : `${gone.length} rows deleted`,
        action: {
          label: "Undo",
          // They come back at the end, where new rows go.
          onSelect: () =>
            void attempt(() =>
              askHost("table.add", {
                table: id,
                rows: kept.map((row) =>
                  Object.fromEntries(
                    table.columns
                      .filter(({ name }) => row[name] !== undefined)
                      .map(({ name }) => [name, row[name]]),
                  ),
                ),
              }),
            ),
        },
      });
    });

  const saveAs = () =>
    void attempt(async () => {
      const all: TableRowData[] = [];
      for (;;) {
        const page = await askHost<{ rows: TableRowData[]; total: number }>("table.rows", {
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
              <SearchField
                aria-label="Search the rows"
                placeholder="Search the rows"
                value={search}
                onChange={(event) => setSearch(event.target.value)}
              />
            </>
          }
        >
          {picked.length ? (
            <Button variant="danger" icon={Trash2} onClick={() => drop(picked)}>
              {picked.length === 1 ? "Delete 1 row" : `Delete ${picked.length} rows`}
            </Button>
          ) : null}
          <IconButton label="Export CSV" onClick={saveAs}>
            <Download />
          </IconButton>
          <Button variant="secondary" icon={Columns3} onClick={() => setColumns(true)}>
            Columns
          </Button>
          <Button variant="primary" icon={Plus} onClick={() => add([{}])}>
            New row
          </Button>
        </FramedBar>
      }
    >
      {!rows ? (
        <PaneLoading label="Opening the rows" />
      ) : !rows.length ? (
        <EmptyState
          icon={Table2}
          title="No rows yet"
          action={{ label: "New row", icon: Plus, onClick: () => add([{}]) }}
        />
      ) : !arrangedRows.length ? (
        <EmptyState title="Nothing matches" />
      ) : (
        <TableGrid
          rows={arrangedRows}
          columns={table.columns}
          picked={picked}
          onPicked={setPicked}
          order={order}
          onOrder={setOrder}
          onColumns={() => setColumns(true)}
          onChange={change}
          onAdd={add}
          onDelete={drop}
          onUndo={undo}
          onRedo={redo}
          foot={
            rows.length < total ? (
              <Button variant="quiet" onClick={() => setShown(rows.length + pageSize)}>
                Show more
              </Button>
            ) : null
          }
        />
      )}
      {columns ? <ColumnsDialog table={table} onClose={() => setColumns(false)} /> : null}
    </FramedPage>
  );
}
