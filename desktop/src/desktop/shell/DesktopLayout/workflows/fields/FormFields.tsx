import { useState } from "react";
import {
  Checkbox,
  DisclosureButton,
  Field,
  OptionSelect,
  SearchablePicker,
  Slider,
  Switch,
  Text,
  Textarea,
} from "@misty-ui/desktop";
import {
  isRequired,
  isService,
  shownFields,
  valuesOf,
  type Field as FormField,
  type ToolChoice,
  type Variable,
} from "@misty/workflows";
import { useList } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { AccountField } from "./AccountField";
import {
  AssignmentsField,
  ConditionsField,
  FoldersField,
  InputsField,
  MessagesField,
  MetricsField,
  RoutesField,
  TableField,
} from "./ListFields";
import { ReferenceText } from "./ReferenceText";
import { ScheduleField } from "./ScheduleField";
import { ToolsField } from "./ToolsField";

interface FormProps {
  type: string;
  fields: readonly FormField[];
  values: Record<string, unknown>;
  onChange(id: string, value: unknown): void;
  disabled?: boolean;
  /** Marks nothing as needed, for a tool whose agent fills in the rest. */
  relaxed?: boolean;
  variables?: readonly Variable[];
  workflowId?: string;
}

/** The fields of a block, and the ones hardly anyone needs behind a button. */
export function FormFields(props: FormProps) {
  const [more, setMore] = useState(false);
  const values = valuesOf(props.fields, props.values);
  const shown = shownFields(props.fields, values);
  const plain = shown.filter((field) => !field.advanced);
  const advanced = shown.filter((field) => field.advanced);
  const field = (each: FormField) => (
    <OneField key={each.id} {...props} field={each} values={values} />
  );
  return (
    <>
      {plain.map(field)}
      {advanced.length ? (
        <>
          <div>
            <DisclosureButton open={more} onClick={() => setMore(!more)}>
              More fields
            </DisclosureButton>
          </div>
          {more ? advanced.map(field) : null}
        </>
      ) : null}
    </>
  );
}

const words = (value: unknown): string =>
  value === undefined || value === null
    ? ""
    : typeof value === "string"
      ? value
      : JSON.stringify(value, null, 2);

function OneField({ field, relaxed, ...props }: FormProps & { field: FormField }) {
  const { values, onChange, disabled } = props;
  const value = values[field.id];
  const set = (next: unknown) => onChange(field.id, next);
  if (field.type === "switch")
    return (
      <Field label={field.title} layout="inline" hint={field.description}>
        <Switch
          checked={value === true || value === "true"}
          disabled={disabled}
          onCheckedChange={set}
        />
      </Field>
    );
  if (field.type === "checkbox-list")
    // Each choice is a value of its own.
    return (
      <div role="group" aria-label={field.title} className="flex flex-col gap-2">
        <Text size="control">{field.title}</Text>
        {field.options?.map((option) => (
          <Field key={option.id} label={option.label} layout="inline">
            <Checkbox
              checked={values[option.id] === true}
              disabled={disabled}
              onCheckedChange={(on) => onChange(option.id, on === true)}
            />
          </Field>
        ))}
      </div>
    );
  if (field.type === "schedule")
    return <ScheduleField value={value} disabled={disabled} onChange={set} />;
  const needed = !relaxed && isRequired(field, values);
  const list = { value, disabled, onChange: set };
  const lists = {
    inputs: () => <InputsField {...list} />,
    folders: () => <FoldersField {...list} />,
    conditions: () => <ConditionsField {...list} />,
    routes: () => <RoutesField {...list} />,
    metrics: () => <MetricsField {...list} />,
    messages: () => <MessagesField {...list} />,
    assignments: () => <AssignmentsField {...list} variables={props.variables ?? []} />,
    table: () => (
      <TableField
        {...list}
        service={isService(props.type)}
        columns={field.columns ?? ["Key", "Value"]}
      />
    ),
    tools: () => (
      <ToolsField
        value={value}
        disabled={disabled}
        workflowId={props.workflowId ?? ""}
        onChange={(next: ToolChoice[]) => set(next)}
      />
    ),
  } as const;
  const asList = lists[field.type as keyof typeof lists];
  if (asList)
    return (
      <div role="group" aria-label={field.title} className="flex flex-col gap-2">
        <Text size="control">{field.title}</Text>
        {asList()}
        {field.type === "folders" && field.description ? (
          <Text size="meta" tone="muted" wrap>
            {field.description}
          </Text>
        ) : null}
      </div>
    );
  return (
    <Field
      wide={field.type === "long-input" || field.type === "code" || field.type === "note"}
      label={needed ? `${field.title} (needed)` : field.title}
      hint={field.description}
    >
      <Control field={field} type={props.type} value={value} disabled={disabled} onChange={set} />
    </Field>
  );
}

function Control({
  field,
  type,
  value,
  onChange,
  disabled,
  ...rest
}: {
  field: FormField;
  type: string;
  value: unknown;
  onChange(value: unknown): void;
  disabled?: boolean;
  id?: string;
  "aria-describedby"?: string;
}) {
  const shared = { ...rest, disabled };
  switch (field.type) {
    case "dropdown":
    case "combobox":
      return (field.options?.length ?? 0) > 9 || field.type === "combobox" ? (
        <SearchablePicker
          {...shared}
          variant="field"
          label={field.title}
          placeholder={field.placeholder ?? "Choose one"}
          searchLabel={`Search ${field.title.toLowerCase()}`}
          emptyLabel="Nothing matches"
          value={words(value)}
          options={(field.options ?? []).map(({ id, label }) => ({ value: id, label }))}
          onPick={onChange}
        />
      ) : (
        <OptionSelect
          {...shared}
          placeholder={field.placeholder ?? "Choose one"}
          value={words(value)}
          options={(field.options ?? []).map(({ id, label }) => ({ value: id, label }))}
          onValueChange={onChange}
        />
      );
    case "slider":
      return (
        <div className="flex items-center gap-3">
          <Slider
            {...shared}
            min={field.min ?? 0}
            max={field.max ?? 100}
            step={field.step ?? (field.integer ? 1 : 0.1)}
            value={[Number(value ?? field.min ?? 0)]}
            onValueChange={([next]) => onChange(next)}
          />
          <Text size="meta" tone="muted" className="w-8 text-right tabular-nums">
            {Number(value ?? field.min ?? 0)}
          </Text>
        </div>
      );
    case "account":
      return (
        <AccountField
          {...shared}
          type={isService(type) ? type : (field.service ?? type)}
          value={words(value)}
          onChange={onChange}
        />
      );
    case "agent":
    case "bot":
    case "workflow":
    case "data-table":
    case "knowledge":
    case "file":
      return <ThingField {...shared} kind={field.type} value={words(value)} onChange={onChange} />;
    case "note":
      return (
        <Textarea
          {...shared}
          rows={6}
          value={words(value)}
          onChange={(event) => onChange(event.target.value)}
        />
      );
    default:
      return (
        <ReferenceText
          {...shared}
          code={field.type === "code"}
          password={field.password}
          lines={field.type === "code" ? 6 : field.type === "long-input" ? (field.rows ?? 4) : 1}
          placeholder={field.placeholder}
          value={words(value)}
          onChange={onChange}
        />
      );
  }
}

const things = {
  agent: { list: "agents", label: "Agent", empty: "No agent is signed in" },
  bot: { list: "bots", label: "Bot", empty: "No Bot lives on this computer" },
  workflow: { list: "overview", label: "Workflow", empty: "No other workflow yet" },
  "data-table": { list: "tables", label: "Table", empty: "No table yet" },
  knowledge: { list: "bases", label: "Knowledge base", empty: "No knowledge base yet" },
  file: { list: "files", label: "File", empty: "No file yet" },
} as const;

/** One of the things kept beside the workflows. */
function ThingField({
  kind,
  value,
  onChange,
  ...rest
}: {
  kind: keyof typeof things;
  value: string;
  onChange(value: string): void;
  disabled?: boolean;
  id?: string;
}) {
  const { list, label, empty } = things[kind];
  const { items } = useList(list);
  const all: readonly { id: string; name: string }[] = !items
    ? []
    : "workflows" in items
      ? items.workflows
      : items;
  return (
    <SearchablePicker
      {...rest}
      variant="field"
      label={label}
      placeholder={kind === "agent" ? "The first one signed in" : "Choose one"}
      searchLabel={`Search ${label.toLowerCase()}s`}
      emptyLabel={empty}
      value={value}
      options={[
        ...(kind === "agent" ? [{ value: "", label: "The first one signed in" }] : []),
        ...all.map(({ id, name }) => ({ value: id, label: name })),
      ]}
      onPick={onChange}
    />
  );
}
