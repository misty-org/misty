import { useRef, useState } from "react";
import { Pencil, Plus, Table2, Trash2, Upload } from "lucide-react";
import {
  Button,
  EmptyState,
  FileInput,
  MenuItem,
  MenuSeparator,
  RenameItemDialog,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { atText } from "@/desktop/shell/DesktopLayout/workflows/runWords";
import {
  askHost,
  attempt,
  type TableColumn,
  type TableInfo,
} from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { openPlace } from "@/desktop/shell/DesktopLayout/workflows/workflowPaths";
import { readCsv } from "./csv";
import { Listing, matching, Name, Quiet } from "./Listing";
import { DataTabs } from "./PlaceTabs";

const saveTable = (table: { id?: string; name: string; columns: TableColumn[] }) =>
  askHost<{ id: string }>("table.save", table);

async function importCsv(file: File) {
  const [head, ...body] = readCsv(await file.text());
  if (!head) throw new Error("That file has no rows.");
  const seen = new Set<string>();
  const columns = head.map((title, index) => {
    const base = title.trim() || `Column ${index + 1}`;
    let name = base;
    for (let number = 2; seen.has(name.toLowerCase()); number += 1) name = `${base} ${number}`;
    seen.add(name.toLowerCase());
    const values = body.map((row) => row[index]?.trim() ?? "").filter(Boolean);
    const numbers =
      values.length > 0 && values.every((value) => /^-?(0|[1-9]\d*)(\.\d+)?$/.test(value));
    return { name, type: numbers ? ("number" as const) : ("text" as const) };
  });
  const { id } = await saveTable({ name: file.name.replace(/\.[^.]+$/, ""), columns });
  for (let from = 0; from < body.length; from += 200)
    await askHost("table.add", {
      table: id,
      rows: body.slice(from, from + 200).map((row) =>
        Object.fromEntries(
          columns.map(({ name, type }, index) => {
            const value = row[index]?.trim() ?? "";
            return [name, type === "number" ? (value ? Number(value) : null) : (row[index] ?? "")];
          }),
        ),
      ),
    });
  return id;
}

/** Tables that workflows read and write. */
export function TablesPage() {
  const { items, problem, reload } = useList("tables");
  const [search, setSearch] = useState("");
  const [naming, setNaming] = useState<TableInfo | "new" | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const file = useRef<HTMLInputElement>(null);
  const open = (id: string) => openPlace({ view: "tables", id });
  return (
    <>
      <Listing
        title="Tables"
        tabs={<DataTabs at="tables" />}
        items={matching(items, search)}
        problem={problem}
        reload={reload}
        search={search}
        onSearch={setSearch}
        onOpen={({ id }) => open(id)}
        columns={[
          { title: "Name", show: ({ name }) => <Name>{name}</Name>, sort: ({ name }) => name },
          {
            title: "Columns",
            show: ({ columns }) => <Quiet>{columns.length}</Quiet>,
            sort: ({ columns }) => columns.length,
          },
          {
            title: "Rows",
            show: ({ rows }) => <Quiet>{rows.toLocaleString()}</Quiet>,
            sort: ({ rows }) => rows,
          },
          {
            title: "Created",
            show: ({ createdAt }) => <Quiet>{atText(createdAt)}</Quiet>,
            sort: ({ createdAt }) => createdAt,
          },
          {
            title: "Last updated",
            show: ({ updatedAt }) => <Quiet>{atText(updatedAt)}</Quiet>,
            sort: ({ updatedAt }) => updatedAt,
          },
        ]}
        actions={
          <>
            <Button variant="secondary" icon={Upload} onClick={() => file.current?.click()}>
              Import CSV
            </Button>
            <Button variant="primary" icon={Plus} onClick={() => setNaming("new")}>
              New table
            </Button>
          </>
        }
        empty={<EmptyState icon={Table2} title="No tables yet" />}
        menu={(table) => (
          <>
            <MenuItem icon={Pencil} label="Rename" onSelect={() => setNaming(table)} />
            <MenuSeparator />
            <MenuItem
              icon={Trash2}
              label="Delete"
              danger
              onSelect={() =>
                void confirm({
                  title: "Delete this table?",
                  what: `${table.name} and its ${table.rows.toLocaleString()} rows are deleted from this computer.`,
                  onConfirm: () => askHost("table.remove", { id: table.id }),
                })
              }
            />
          </>
        )}
      />
      <FileInput
        ref={file}
        accept=".csv,.tsv,text/csv"
        onChange={(event) => {
          const [chosen] = event.target.files ?? [];
          event.target.value = "";
          if (chosen) void attempt(() => importCsv(chosen)).then((id) => id && open(id));
        }}
      />
      {dialog}
      {naming ? (
        <RenameItemDialog
          title={naming === "new" ? "New table" : "Rename table"}
          confirmLabel={naming === "new" ? "Create" : undefined}
          initialName={naming === "new" ? "" : naming.name}
          onClose={() => setNaming(null)}
          onConfirm={async (name) => {
            if (naming === "new")
              open((await saveTable({ name, columns: [{ name: "Name", type: "text" }] })).id);
            else await saveTable({ id: naming.id, name, columns: naming.columns });
          }}
        />
      ) : null}
    </>
  );
}
