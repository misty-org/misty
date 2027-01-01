import type { Workflow } from "./types.ts";

/** `<block.path>`, `<loop.index>`, `<parallel.currentItem>` or `<variable.name>`. */
const reference = /<([A-Za-z_][\w-]*)((?:\.[A-Za-z_$][\w$-]*|\.\d+|\[\d+\])*)>/g;
const secret = /\{\{\s*([A-Za-z_]\w*)\s*\}\}/g;

/** How a block's name is written in a reference: lower case, without spaces or signs. */
export const referenceName = (name: string): string =>
  name.toLowerCase().replace(/[^a-z0-9_-]/g, "");

export type Path = readonly (string | number)[];

export function parsePath(text: string): Path {
  return [...text.matchAll(/\.([\w$-]+)|\[(\d+)\]/g)].map((part) =>
    part[2] !== undefined ? Number(part[2]) : part[1]!,
  );
}

export function readPath(value: unknown, path: Path): unknown {
  let at = value;
  for (const step of path) {
    if (at === null || at === undefined) return undefined;
    if (typeof at === "string" && typeof step === "string") {
      // An earlier block may have passed JSON on as text.
      try {
        at = JSON.parse(at);
      } catch {
        return undefined;
      }
    }
    if (at === null || typeof at !== "object") return undefined;
    at = (at as Record<string | number, unknown>)[step];
  }
  return at;
}

export interface Lookup {
  /** The value behind a name, or `undefined` for a name that isn't one, which stays as it is written. */
  root(name: string): { value: unknown } | undefined;
  secret(name: string): string | undefined;
}

export function asText(value: unknown): string {
  if (value === undefined || value === null) return "";
  return typeof value === "string" ? value : JSON.stringify(value);
}

function withSecrets(text: string, lookup: Lookup): string {
  return text.replace(secret, (whole, name: string) => {
    const value = lookup.secret(name);
    if (value === undefined) throw new Error(`There is no secret named ${name}.`);
    return value || whole;
  });
}

/** Fills in the references of a text. A text that is one reference and nothing else keeps its type. */
export function fillText(text: string, lookup: Lookup): unknown {
  const whole = text.trim();
  reference.lastIndex = 0;
  const only = reference.exec(whole);
  if (only && only[0] === whole) {
    const root = lookup.root(only[1]!);
    if (root) return readPath(root.value, parsePath(only[2]!));
  }
  // Secrets first, so nothing a block answered can ask for one.
  return withSecrets(text, lookup).replace(reference, (match, name: string, path: string) => {
    const root = lookup.root(name);
    return root ? asText(readPath(root.value, parsePath(path))) : match;
  });
}

export function fill(value: unknown, lookup: Lookup): unknown {
  if (typeof value === "string") return fillText(value, lookup);
  if (Array.isArray(value)) return value.map((item) => fill(item, lookup));
  if (value && typeof value === "object")
    return Object.fromEntries(
      Object.entries(value).map(([key, item]) => [key, fill(item, lookup)]),
    );
  return value;
}

/** Fills in a JSON text: a reference inside quotes becomes text, and one outside them any value. */
export function fillJson(text: string, lookup: Lookup): unknown {
  const alone = fillText(text, lookup);
  if (typeof alone !== "string") return alone;
  let out = "";
  let quoted = false;
  for (let at = 0; at < text.length; at++) {
    const char = text[at]!;
    if (quoted && char === "\\") {
      out += char + (text[at + 1] ?? "");
      at++;
      continue;
    }
    if (char === '"') quoted = !quoted;
    const token =
      char === "<" || char === "{" ? /^(<[^<>\n]+>|\{\{\s*\w+\s*\}\})/.exec(text.slice(at)) : null;
    const value = token ? fillText(token[0], lookup) : undefined;
    if (!token || value === token[0]) {
      out += char;
      continue;
    }
    if (quoted) out += JSON.stringify(asText(value)).slice(1, -1);
    else out += JSON.stringify(value ?? null);
    at += token[0].length - 1;
  }
  try {
    return JSON.parse(out);
  } catch {
    return alone;
  }
}

/** Turns the references of code into names, so what a block answered can never become code. */
export function bindCode(
  text: string,
  lookup: Lookup,
): { code: string; values: Record<string, unknown> } {
  const values: Record<string, unknown> = {};
  let count = 0;
  const bind = (value: unknown) => {
    const name = `__value${count++}`;
    values[name] = value ?? null;
    return name;
  };
  const code = text
    .replace(
      /(["'`])\{\{\s*([A-Za-z_]\w*)\s*\}\}\1|\{\{\s*([A-Za-z_]\w*)\s*\}\}/g,
      (_, _quote, a, b) => {
        const name = (a ?? b) as string;
        const value = lookup.secret(name);
        if (value === undefined) throw new Error(`There is no secret named ${name}.`);
        return bind(value);
      },
    )
    .replace(
      /(["'])<([A-Za-z_][\w-]*)((?:\.[\w$-]+|\[\d+\])*)>\1|<([A-Za-z_][\w-]*)((?:\.[\w$-]+|\[\d+\])*)>/g,
      (match, quote, a, aPath, b, bPath) => {
        const root = lookup.root((a ?? b) as string);
        if (!root) return match;
        const value = readPath(root.value, parsePath((a ? aPath : bPath) as string));
        return bind(quote ? asText(value) : value);
      },
    );
  return { code, values };
}

/** Writes a block's new name into every reference to it. */
export function renameReferences(workflow: Workflow, from: string, to: string): Workflow {
  const old = referenceName(from);
  const next = referenceName(to);
  if (!old || old === next) return workflow;
  const change = (value: unknown): unknown => {
    if (typeof value === "string")
      return value.replace(reference, (match, name: string, path: string) =>
        referenceName(name) === old ? `<${next}${path}>` : match,
      );
    if (Array.isArray(value)) return value.map(change);
    if (value && typeof value === "object")
      return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, change(item)]));
    return value;
  };
  const blocks = Object.fromEntries(
    Object.entries(workflow.blocks).map(([id, block]) => [
      id,
      { ...block, values: change(block.values) as Record<string, unknown> },
    ]),
  );
  return { ...workflow, blocks };
}
