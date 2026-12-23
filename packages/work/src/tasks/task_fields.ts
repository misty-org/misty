import { plainDay } from "./task_dates";
import type { FieldKind, ProjectField } from "./task_types";

export const fieldKindNames: Record<FieldKind, string> = {
  text: "Text",
  number: "Number",
  date: "Date",
  select: "Dropdown",
  multiselect: "Dropdown, several",
  checkbox: "Checkbox",
};

/** What a field of several choices holds. */
export function picks(value: string): string[] {
  try {
    const parsed = JSON.parse(value) as unknown;
    return Array.isArray(parsed)
      ? parsed.filter((item): item is string => typeof item === "string")
      : [];
  } catch {
    return [];
  }
}

export function fieldWords(field: ProjectField, value: string | undefined) {
  if (!value) return "";
  switch (field.kind) {
    case "date":
      return plainDay(value);
    case "checkbox":
      return value === "true" ? "Yes" : "No";
    case "multiselect":
      return picks(value).join(", ");
    default:
      return value;
  }
}

/** The fields of a project in the order they are asked for: the required ones first. */
export function orderedFields(fields: ProjectField[] | undefined) {
  return [...(fields ?? [])].sort(
    (a, b) => Number(b.required) - Number(a.required) || a.position - b.position,
  );
}

/** A field's value once `option` is picked or let go, or nothing when that would empty a required one. */
export function toggledPick(
  field: ProjectField,
  value: string,
  option: string,
): string | undefined {
  const now = picks(value);
  const next = now.includes(option) ? now.filter((item) => item !== option) : [...now, option];
  if (!next.length) return field.required ? undefined : "";
  return JSON.stringify(next);
}

/** The options to pick from: the ones still offered, and those already picked. */
export function offeredOptions(field: ProjectField, value: string) {
  const picked = field.kind === "multiselect" ? picks(value) : [value];
  return field.options.filter(
    (option) => !field.hidden_options.includes(option) || picked.includes(option),
  );
}

/** Only the values of fields a project has. */
export const filledFields = (values: Record<string, string>, fields: readonly ProjectField[]) =>
  Object.fromEntries(
    Object.entries(values).filter(
      ([id, value]) => value && fields.some((field) => field.id === id),
    ),
  );

/** What a typed value is once saved, or nothing when it can't be. */
export function typedValue(field: ProjectField, typed: string): string | undefined {
  const next = typed.trim();
  if (field.kind === "number" && next && Number.isNaN(Number(next))) return undefined;
  return field.required && !next ? undefined : next;
}

export const isChoice = (kind: FieldKind) => kind === "select" || kind === "multiselect";

/** Options typed one a line, each once. */
export const optionLines = (text: string) =>
  text
    .split("\n")
    .map((option) => option.trim())
    .filter((option, index, all) => option && all.indexOf(option) === index);

/** The kinds a field can have. One that exists only moves between the two dropdowns. */
export function kindsFor(field: ProjectField | undefined): FieldKind[] {
  if (!field) return Object.keys(fieldKindNames) as FieldKind[];
  return isChoice(field.kind) ? ["select", "multiselect"] : [field.kind];
}

export interface FieldDraft {
  name: string;
  kind: FieldKind;
  /** One a line. */
  options: string;
  hidden: string[];
  required: boolean;
  fallback: string;
}

export function fieldProblem(draft: FieldDraft): string | undefined {
  if (isChoice(draft.kind) && !optionLines(draft.options).length)
    return "A dropdown needs at least one option.";
  if (draft.required && !draft.fallback.trim())
    return "A required field needs a default, given to tasks without a value.";
}

export function fieldFrom(draft: FieldDraft, start?: ProjectField): Omit<ProjectField, "position"> {
  const list = isChoice(draft.kind) ? optionLines(draft.options) : [];
  return {
    id: start?.id ?? "",
    name: draft.name.trim(),
    kind: draft.kind,
    options: list,
    hidden_options: draft.hidden.filter((item) => list.includes(item)),
    required: draft.required,
    default_value: draft.fallback.trim(),
  };
}
