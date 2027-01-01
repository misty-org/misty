import type { Block, BlockForm, FieldType, Workflow } from "@misty/agent-kit/workflows";
import { changeBlock, renameBlock } from "./workflowGraph";
import { formOf } from "./workflowEditor";

type Path = readonly (string | number)[];

/** One place a word stands: a block's name, or one text in one of its fields. */
export interface FoundWord {
  block: string;
  /** Where in the block's values. Without it, the name. */
  path?: Path;
}

/** Fields that hold what a person writes. The others hold choices, by ID. */
const written: ReadonlySet<FieldType> = new Set([
  "short-input",
  "long-input",
  "code",
  "table",
  "inputs",
  "conditions",
  "routes",
  "metrics",
  "messages",
  "assignments",
  "rows",
  "note",
]);
const notWritten = new Set(["id", "role", "type"]);

function* textsIn(value: unknown, path: Path): Generator<{ path: Path; text: string }> {
  if (typeof value === "string") yield { path, text: value };
  else if (Array.isArray(value))
    for (const [index, item] of value.entries()) yield* textsIn(item, [...path, index]);
  else if (value && typeof value === "object")
    for (const [key, item] of Object.entries(value))
      if (!notWritten.has(key)) yield* textsIn(item, [...path, key]);
}

const escaped = (word: string) => word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const pattern = (word: string, exact: boolean) => new RegExp(escaped(word), exact ? "g" : "gi");

/** Everywhere a word stands in a workflow, block by block from left to right. */
export function findWord(
  workflow: Workflow,
  forms: Record<string, BlockForm>,
  word: string,
  exact: boolean,
): FoundWord[] {
  if (!word) return [];
  const wanted = exact ? word : word.toLowerCase();
  const has = (text: string) => (exact ? text : text.toLowerCase()).includes(wanted);
  const found: FoundWord[] = [];
  const blocks = Object.values(workflow.blocks).toSorted(
    (a, b) => a.position.x - b.position.x || a.position.y - b.position.y,
  );
  for (const block of blocks) {
    if (has(block.name)) found.push({ block: block.id });
    for (const field of formOf(block.type, forms)?.fields ?? [])
      if (written.has(field.type) && !field.password)
        for (const { path, text } of textsIn(block.values[field.id], [field.id]))
          if (has(text)) found.push({ block: block.id, path });
  }
  return found;
}

function put(value: unknown, path: Path, make: (text: string) => string): unknown {
  const [at, ...rest] = path;
  if (at === undefined) return typeof value === "string" ? make(value) : value;
  if (Array.isArray(value)) return value.with(Number(at), put(value[Number(at)], rest, make));
  const now = (value ?? {}) as Record<string, unknown>;
  return { ...now, [at]: put(now[at], rest, make) };
}

/** Puts another word in some of the places. A locked block keeps its own. */
export function replaceWord(
  workflow: Workflow,
  places: readonly FoundWord[],
  word: string,
  other: string,
  exact: boolean,
): Workflow {
  const make = (text: string) => text.replace(pattern(word, exact), () => other);
  let next = workflow;
  for (const { block: id, path } of places) {
    const block: Block | undefined = next.blocks[id];
    if (!block || block.locked) continue;
    next = path
      ? changeBlock(next, id, { values: put(block.values, path, make) as Block["values"] })
      : renameBlock(next, id, make(block.name));
  }
  return next;
}
