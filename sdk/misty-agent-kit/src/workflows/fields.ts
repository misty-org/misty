import type { Block, Condition, Field } from "./types.ts";

export function meets(condition: Condition | undefined, values: Record<string, unknown>): boolean {
  if (!condition) return true;
  const have = values[condition.field] ?? null;
  const wanted = condition.value;
  const same = Array.isArray(wanted) ? wanted.includes(have) : (wanted ?? null) === have;
  return same !== Boolean(condition.not) && meets(condition.and, values);
}

/** What a field holds, with its default for one nobody touched. */
export function valuesOf(fields: readonly Field[], values: Record<string, unknown>) {
  const all = { ...values };
  for (const field of fields)
    if (all[field.id] === undefined && field.default !== undefined) all[field.id] = field.default;
  return all;
}

export const shownFields = (fields: readonly Field[], values: Record<string, unknown>): Field[] =>
  fields.filter((field) => meets(field.condition, values));

export function isRequired(field: Field, values: Record<string, unknown>): boolean {
  return typeof field.required === "object"
    ? meets(field.required, values)
    : Boolean(field.required);
}

export function isEmpty(value: unknown): boolean {
  if (value === undefined || value === null) return true;
  if (typeof value === "string") return !value.trim();
  return Array.isArray(value) && value.length === 0;
}

/** The fields a block still needs before it can run. */
export function missingFields(fields: readonly Field[], block: Pick<Block, "values">): Field[] {
  const values = valuesOf(fields, block.values);
  return shownFields(fields, values).filter(
    (field) => isRequired(field, values) && isEmpty(values[field.id]),
  );
}
