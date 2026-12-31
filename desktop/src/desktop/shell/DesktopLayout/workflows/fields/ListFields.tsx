import { Plus, X } from "lucide-react";
import { useEffect, type ReactNode } from "react";
import {
  Button,
  IconButton,
  Input,
  OptionSelect,
  SearchablePicker,
  Surface,
  Text,
} from "@misty-ui/desktop";
import { newId } from "@/desktop/shell/DesktopLayout/workflows/workflowGraph";
import { loadList, useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { ReferenceText } from "./ReferenceText";

type Row = Record<string, unknown>;

export interface ListProps {
  value: unknown;
  onChange(value: Row[]): void;
  disabled?: boolean;
}

const rowsOf = (value: unknown): Row[] => (Array.isArray(value) ? (value as Row[]) : []);
const words = (value: unknown): string =>
  value === undefined || value === null ? "" : String(value);

/** Rows of the same shape, each in a box with its own way out, and a button for one more. */
function Rows({
  value,
  onChange,
  disabled,
  add,
  make,
  title,
  least = 0,
  children,
}: ListProps & {
  add: string;
  make(): Row;
  title(row: Row, index: number, all: readonly Row[]): string;
  /** How many rows always stay. */
  least?: number;
  children(row: Row, set: (change: Row) => void, index: number): ReactNode;
}) {
  const rows = rowsOf(value);
  const set = (index: number, change: Row) =>
    onChange(rows.map((row, at) => (at === index ? { ...row, ...change } : row)));
  return (
    <div className="flex flex-col gap-2">
      {rows.map((row, index) => (
        <Surface
          key={words(row.id) || index}
          tone="faint"
          radius="md"
          className="flex flex-col gap-2 p-2"
        >
          <div className="flex h-6 items-center justify-between gap-2">
            <Text size="caption" tone="muted">
              {title(row, index, rows)}
            </Text>
            {rows.length > least && !disabled ? (
              <IconButton
                size="sm"
                label="Remove"
                onClick={() => onChange(rows.filter((_, at) => at !== index))}
              >
                <X />
              </IconButton>
            ) : null}
          </div>
          {children(row, (change) => set(index, change), index)}
        </Surface>
      ))}
      <div>
        <Button
          variant="quiet"
          icon={Plus}
          disabled={disabled}
          onClick={() => onChange([...rows, make()])}
        >
          {add}
        </Button>
      </div>
    </div>
  );
}

const inputTypes = [
  { value: "text", label: "Text" },
  { value: "number", label: "Number" },
  { value: "boolean", label: "Yes or no" },
  { value: "json", label: "JSON" },
  { value: "list", label: "List" },
];

/** What a workflow is asked for when it starts, or an approval when it is answered. */
export function InputsField(props: ListProps) {
  return (
    <Rows
      {...props}
      add="Add an input"
      make={() => ({ id: newId(), name: "", type: "text", description: "", value: "" })}
      title={(row, index) => words(row.name) || `Input ${index + 1}`}
    >
      {(row, set) => (
        <>
          <div className="grid grid-cols-2 gap-2">
            <Input
              aria-label="Name"
              placeholder="Name"
              value={words(row.name)}
              disabled={props.disabled}
              onChange={(event) => set({ name: event.target.value.replace(/[^\w$]/g, "") })}
            />
            <OptionSelect
              aria-label="Type"
              value={words(row.type) || "text"}
              options={inputTypes}
              disabled={props.disabled}
              onValueChange={(type) => set({ type })}
            />
          </div>
          <Input
            aria-label="Description"
            placeholder="What it is for"
            value={words(row.description)}
            disabled={props.disabled}
            onChange={(event) => set({ description: event.target.value })}
          />
          <Input
            aria-label="Value when nothing is given"
            placeholder="Value when nothing is given"
            value={words(row.value)}
            disabled={props.disabled}
            onChange={(event) => set({ value: event.target.value })}
          />
        </>
      )}
    </Rows>
  );
}

const folderRules = [
  { value: "any", label: "Everything else" },
  { value: "channel", label: "Channel or team" },
  { value: "label", label: "Label" },
  { value: "project", label: "Project" },
  { value: "repository", label: "Repository" },
];
const folderHints: Record<string, string> = {
  channel: "#dev, #ops",
  label: "bug, crash",
  project: "Website",
  repository: "owner/name",
};

/** Which folder an agent works in, by where the work came from. */
export function FoldersField(props: ListProps) {
  const folders = useList("folders").items ?? [];
  // A folder may have been opened in Build since the last time.
  useEffect(() => void loadList("folders"), []);
  return (
    <Rows
      {...props}
      add="Add a folder"
      make={() => ({ id: newId(), folder: "", when: "any", is: "" })}
      title={(row, index) =>
        folders.find(({ path }) => path === row.folder)?.name ??
        (words(row.folder) || `Folder ${index + 1}`)
      }
    >
      {(row, set) => {
        const when = words(row.when) || "any";
        const folder = words(row.folder);
        return (
          <>
            <SearchablePicker
              variant="field"
              label="Folder"
              placeholder="Choose a folder"
              searchLabel="Search folders"
              emptyLabel="Open a folder in Build first"
              value={folder}
              disabled={props.disabled}
              options={[
                ...folders.map(({ path, name }) => ({ value: path, label: name })),
                ...(folder && !folders.some(({ path }) => path === folder)
                  ? [{ value: folder, label: folder }]
                  : []),
              ]}
              onPick={(path) => set({ folder: path })}
            />
            <OptionSelect
              aria-label="Used for"
              value={when}
              options={folderRules}
              disabled={props.disabled}
              onValueChange={(next) => set({ when: next })}
            />
            {when === "any" ? null : (
              <ReferenceText
                aria-label="Which ones"
                placeholder={folderHints[when]}
                value={words(row.is)}
                disabled={props.disabled}
                onChange={(is) => set({ is })}
              />
            )}
          </>
        );
      }}
    </Rows>
  );
}

export function ConditionsField(props: ListProps) {
  return (
    <Rows
      {...props}
      least={2}
      add="Add a check"
      make={() => ({ id: newId(), check: "" })}
      title={(row, index, all) =>
        index === 0
          ? "If"
          : index === all.length - 1 && !words(row.check).trim()
            ? "Otherwise"
            : "Else if"
      }
      onChange={(rows) => {
        // The one with no check stays last, since nothing after it is ever reached.
        const last = rows.findIndex((row, index) => index > 0 && !words(row.check).trim());
        const moved =
          rows.length > rowsOf(props.value).length && last > 0
            ? [...rows.slice(0, last), ...rows.slice(last + 1), rows[last]!]
            : rows;
        props.onChange(moved);
      }}
    >
      {(row, set, index) => (
        <ReferenceText
          aria-label="Check"
          code
          lines={2}
          disabled={props.disabled}
          placeholder={index ? "Leave it empty for everything else" : '<agent.content> === "yes"'}
          value={words(row.check)}
          onChange={(check) => set({ check })}
        />
      )}
    </Rows>
  );
}

export function RoutesField(props: ListProps) {
  return (
    <Rows
      {...props}
      least={1}
      add="Add a route"
      make={() => ({ id: newId(), title: "", text: "" })}
      title={(row, index) => words(row.title) || `Route ${index + 1}`}
    >
      {(row, set) => (
        <>
          <Input
            aria-label="Name"
            placeholder="Name"
            value={words(row.title)}
            disabled={props.disabled}
            onChange={(event) => set({ title: event.target.value })}
          />
          <ReferenceText
            aria-label="When to take it"
            lines={2}
            placeholder="When to take it"
            disabled={props.disabled}
            value={words(row.text)}
            onChange={(text) => set({ text })}
          />
        </>
      )}
    </Rows>
  );
}

export function MetricsField(props: ListProps) {
  return (
    <Rows
      {...props}
      add="Add a measure"
      make={() => ({ id: newId(), name: "", description: "", min: 0, max: 10 })}
      title={(row, index) => words(row.name) || `Measure ${index + 1}`}
    >
      {(row, set) => (
        <>
          <Input
            aria-label="Name"
            placeholder="Name"
            value={words(row.name)}
            disabled={props.disabled}
            onChange={(event) => set({ name: event.target.value })}
          />
          <ReferenceText
            aria-label="What a good score means"
            lines={2}
            placeholder="What a good score means"
            disabled={props.disabled}
            value={words(row.description)}
            onChange={(description) => set({ description })}
          />
          <div className="grid grid-cols-2 gap-2">
            {(["min", "max"] as const).map((key) => (
              <Input
                key={key}
                type="number"
                aria-label={key === "min" ? "Lowest" : "Highest"}
                placeholder={key === "min" ? "Lowest" : "Highest"}
                value={words(row[key])}
                disabled={props.disabled}
                onChange={(event) => set({ [key]: Number(event.target.value) })}
              />
            ))}
          </div>
        </>
      )}
    </Rows>
  );
}

const roles = [
  { value: "system", label: "Instructions" },
  { value: "user", label: "Message" },
  { value: "assistant", label: "Agent’s answer" },
];

export function MessagesField(props: ListProps) {
  return (
    <Rows
      {...props}
      least={1}
      add="Add a message"
      make={() => ({ role: "user", content: "" })}
      title={(_, index) => `${index + 1}`}
    >
      {(row, set) => (
        <>
          <OptionSelect
            aria-label="From"
            value={words(row.role) || "user"}
            options={roles}
            disabled={props.disabled}
            onValueChange={(role) => set({ role })}
          />
          <ReferenceText
            aria-label="Text"
            lines={4}
            placeholder={
              row.role === "system"
                ? "How the agent should work"
                : "What to ask. Type < to use an answer"
            }
            disabled={props.disabled}
            value={words(row.content)}
            onChange={(content) => set({ content })}
          />
        </>
      )}
    </Rows>
  );
}

export function AssignmentsField({
  variables,
  ...props
}: ListProps & { variables: readonly { name: string }[] }) {
  if (!variables.length)
    return (
      <Text size="meta" tone="muted" wrap>
        This workflow has no variables yet. Add them from the ⋯ menu at the top.
      </Text>
    );
  return (
    <Rows
      {...props}
      add="Change a variable"
      make={() => ({ id: newId(), name: variables[0]!.name, value: "" })}
      title={(row) => words(row.name)}
    >
      {(row, set) => (
        <>
          <OptionSelect
            aria-label="Variable"
            value={words(row.name)}
            options={variables.map(({ name }) => ({ value: name, label: name }))}
            disabled={props.disabled}
            onValueChange={(name) => set({ name })}
          />
          <ReferenceText
            aria-label="New value"
            lines={2}
            placeholder="New value"
            disabled={props.disabled}
            value={words(row.value)}
            onChange={(value) => set({ value })}
          />
        </>
      )}
    </Rows>
  );
}

/** Pairs such as headers. A service keeps its rows one level deeper than Misty's own blocks do. */
export function TableField({
  columns,
  service,
  ...props
}: ListProps & { columns: readonly string[]; service: boolean }) {
  const cells = (row: Row) => (service ? ((row.cells as Row | undefined) ?? {}) : row);
  return (
    <Rows
      {...props}
      add="Add a row"
      make={() => {
        const empty = Object.fromEntries(columns.map((column) => [column, ""]));
        return { id: newId(), ...(service ? { cells: empty } : empty) };
      }}
      title={(row, index) => words(cells(row)[columns[0]!]) || `Row ${index + 1}`}
    >
      {(row, set) => (
        <div className="grid grid-cols-2 gap-2">
          {columns.map((column) => (
            <ReferenceText
              key={column}
              aria-label={column}
              placeholder={column}
              disabled={props.disabled}
              value={words(cells(row)[column])}
              onChange={(value) =>
                set(service ? { cells: { ...cells(row), [column]: value } } : { [column]: value })
              }
            />
          ))}
        </div>
      )}
    </Rows>
  );
}
