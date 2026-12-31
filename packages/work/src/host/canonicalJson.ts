function compareLexicographic(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

/**
 * Recursively canonicalizes a JSON-serializable value by sorting all object
 * keys lexicographically (matching Rust `serde_json::Value` without
 * `preserve_order`) and omitting `undefined`/non-JSON object properties just
 * like `JSON.stringify`.
 */
export function canonicalizeJsonValue(value: unknown): unknown {
  if (value === null || typeof value !== "object") {
    return value;
  }
  if (typeof (value as { toJSON?: unknown }).toJSON === "function") {
    return canonicalizeJsonValue((value as { toJSON: () => unknown }).toJSON());
  }
  if (Array.isArray(value)) {
    return value.map((item) =>
      item === undefined || typeof item === "function" || typeof item === "symbol"
        ? null
        : canonicalizeJsonValue(item),
    );
  }
  const source = value as Record<string, unknown>;
  const sorted: Record<string, unknown> = {};
  for (const key of Object.keys(source).sort(compareLexicographic)) {
    const entry = source[key];
    if (entry === undefined || typeof entry === "function" || typeof entry === "symbol") {
      continue;
    }
    sorted[key] = canonicalizeJsonValue(entry);
  }
  return sorted;
}

export function canonicalJsonStringify(value: unknown): string {
  const serialized = JSON.stringify(canonicalizeJsonValue(value));
  return serialized === undefined ? "null" : serialized;
}
