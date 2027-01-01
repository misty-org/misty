/**
 * The server leaves empty fields out of its JSON and names its JSON columns `…_json`. These read
 * either form, so a record always has every field its type promises.
 */
export type Wire = Record<string, unknown>;

export const wireOf = (value: unknown): Wire =>
  value && typeof value === "object" && !Array.isArray(value) ? (value as Wire) : {};

export const wireText = (value: unknown): string => (typeof value === "string" ? value : "");

export const wireNumber = (value: unknown): number => (typeof value === "number" ? value : 0);

/** An ID or a time: null when the server left it out or sent an empty one. */
export const wireMaybe = (value: unknown): string | null =>
  typeof value === "string" && value ? value : null;

export const wireList = <T>(...values: unknown[]): T[] =>
  (values.find((value) => Array.isArray(value)) as T[] | undefined) ?? [];
