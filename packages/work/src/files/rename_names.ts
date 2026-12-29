import type { At, RenameRule, Steps } from "./rename_steps";

/** What a rename needs to know of an item. */
export interface Renamed {
  path: string;
  name: string;
  folder: boolean;
  modifiedAt: number;
  createdAt?: number;
  takenAt?: number;
}

/** What an item will be called. One with a problem stays as it is. */
export interface RenamePreview {
  from: string;
  to: string;
  clash: boolean;
  problem?: string;
}

/** Where a computer does this itself, `power/steps.rs` says the same in Rust. */
const digitsMost = 12;

function split(name: string, folder: boolean): [stem: string, extension: string] {
  const at = folder ? -1 : name.lastIndexOf(".");
  return at > 0 && at < name.length - 1 ? [name.slice(0, at), name.slice(at)] : [name, ""];
}

/** Throws when a pattern can't be read. */
function finderOf({ find, pattern, case: exact }: Steps) {
  if (!find) return undefined;
  const text = pattern ? find : find.replace(/[\\^$.*+?()[\]{}|]/g, "\\$&");
  try {
    return new RegExp(text, exact ? "gu" : "giu");
  } catch {
    throw new Error("That pattern isn't right.");
  }
}

const capital = (word: string) => {
  const [first = "", ...rest] = word;
  return first.toUpperCase() + rest.join("").toLowerCase();
};

function lettered(text: string, letters: Steps["letters"]) {
  if (letters === "lower") return text.toLowerCase();
  if (letters === "upper") return text.toUpperCase();
  if (letters === "title") return text.replace(/[^ \-_.(]+/g, capital);
  if (letters === "same") return text;
  const start = text.length - text.trimStart().length;
  return text.slice(0, start) + capital(text.slice(start));
}

function dayOf(at: number | undefined) {
  if (!at || at <= 0) return undefined;
  const day = new Date(at);
  const two = (part: number) => String(part).padStart(2, "0");
  return `${day.getFullYear()}-${two(day.getMonth() + 1)}-${two(day.getDate())}`;
}

const joined = (stem: string, piece: string, at: At) =>
  !stem ? piece : at === "before" ? `${piece} ${stem}` : `${stem} ${piece}`;

function stepped(item: Renamed, position: number, steps: Steps, find?: RegExp) {
  const [was, extension] = split(item.name, item.folder);
  let stem = was;
  if (find) {
    // The computer writes a part it found as ${1} too.
    const parts = steps.replace.replace(
      /\$\{(\d+)\}/g,
      (_, part: string) => `$${part.padStart(2, "0")}`,
    );
    stem = steps.pattern ? was.replace(find, parts) : was.replace(find, () => steps.replace);
  }
  stem = `${steps.prefix}${lettered(stem, steps.letters)}${steps.suffix}`;
  if (steps.date) {
    const { from, at } = steps.date;
    const day = dayOf(
      from === "modified" ? item.modifiedAt : from === "created" ? item.createdAt : item.takenAt,
    );
    if (day) stem = joined(stem, day, at);
  }
  if (steps.number) {
    const { start, step, digits, at } = steps.number;
    const number = String(start + step * position).padStart(Math.min(digits, digitsMost), "0");
    stem = joined(stem, number, at);
  }
  return stem.trim() ? stem + extension : "";
}

function newName(item: Renamed, position: number, rule: RenameRule, find?: RegExp) {
  if (rule.kind === "steps") {
    const typed = rule.typed.find(({ path }) => path === item.path);
    return typed ? typed.name : stepped(item, position, rule.steps, find);
  }
  const number = String(rule.start + position);
  const [, extension] = split(item.name, item.folder);
  return (rule.at === "before" ? number + rule.base : rule.base + number) + extension;
}

const plain = (name: string) => name.normalize("NFC").toLowerCase();

/**
 * What each item of one folder would be called. `held` are the names already in that folder, and `problemWith` says
 * why a name can't be used there. Throws when a pattern can't be read.
 */
export function renamePreview(
  items: readonly Renamed[],
  rule: RenameRule,
  held: readonly string[],
  problemWith: (name: string) => string | undefined,
): RenamePreview[] {
  const find = rule.kind === "steps" ? finderOf(rule.steps) : undefined;
  const names = items.map((item, position) => newName(item, position, rule, find));
  const taken = new Set(held.map(plain));
  const wanted = new Map<string, number>();
  items.forEach((item, index) => {
    const name = plain(names[index]!);
    if (item.name !== names[index]) wanted.set(name, (wanted.get(name) ?? 0) + 1);
  });
  return items.map((item, index) => {
    const to = names[index]!;
    let problem: string | undefined;
    if (item.name !== to) {
      problem = problemWith(to);
      if (!problem && wanted.get(plain(to))! > 1) problem = "Another item here would get this name";
      if (!problem && plain(to) !== plain(item.name) && taken.has(plain(to)))
        problem = "This name is taken";
    }
    return { from: item.name, to, clash: Boolean(problem), ...(problem ? { problem } : {}) };
  });
}

/** The rule for a part of the list that starts at `position`, so its numbers go on from there. */
export function ruleFrom(
  rule: RenameRule,
  position: number,
  paths: ReadonlySet<string>,
): RenameRule {
  if (rule.kind === "format") return { ...rule, start: rule.start + position };
  const { number } = rule.steps;
  return {
    ...rule,
    steps: {
      ...rule.steps,
      number: number && { ...number, start: number.start + number.step * position },
    },
    typed: rule.typed.filter(({ path }) => paths.has(path)),
  };
}
