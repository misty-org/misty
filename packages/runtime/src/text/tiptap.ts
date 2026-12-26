import { Fragment, Slice } from "prosemirror-model";
import type { Mark, Node as PMNode, Schema } from "prosemirror-model";
import { Transform } from "prosemirror-transform";
import {
  absolutePositionToRelativePosition,
  initProseMirrorDoc,
  relativePositionToAbsolutePosition,
  updateYFragment,
  yXmlFragmentToProseMirrorRootNode,
} from "@tiptap/y-tiptap";
import * as Y from "yjs";
import type { AgentInRoom } from "../agents.js";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type RichTextJSON = Record<string, any>;

export interface RichTextKit {
  schema: Schema;
  parse(markdown: string): RichTextJSON;
  serialize(json: RichTextJSON): string;
}

export interface RichTextPace {
  every: number;
  steps: number;
  chars: number;
}

export const RICH_TEXT_PACE: RichTextPace = { every: 28, steps: 40, chars: 3 };

export type RichTextRejection = "invalid_request" | "not_found" | "ambiguous";

export class RichTextEditRejected extends Error {
  constructor(
    readonly code: RichTextRejection,
    message: string,
  ) {
    super(message);
    this.name = "RichTextEditRejected";
  }
}

export interface RichTextTypistOptions {
  field: string;
  kit: RichTextKit;
  user: { name: string; color: string };
  pace?: RichTextPace;
  linger?: number;
  review?: (tr: Transform) => void;
}

export interface RichTextTypist {
  read(): string;
  replace(find: string, replacement: string, options?: { all?: boolean }): Promise<number>;
  append(markdown: string): Promise<void>;
  write(markdown: string): void;
  undo(): boolean;
  leave(): Promise<void>;
}

export function richTextNode(markdown: string, kit: RichTextKit): PMNode {
  return kit.schema.nodeFromJSON(kit.parse(markdown));
}

export function richTextMarkdown(fragment: Y.XmlFragment, kit: RichTextKit): string {
  return kit.serialize(yXmlFragmentToProseMirrorRootNode(fragment, kit.schema).toJSON() as RichTextJSON);
}

interface TextIndex {
  text: string;
  at: number[];
  size: number[];
}

const BLOCK_GAP = "\n\n";

function indexText(doc: PMNode): TextIndex {
  const index: TextIndex = { text: "", at: [], size: [] };
  let started = false;
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    if (started) {
      index.text += BLOCK_GAP;
      for (let i = 0; i < BLOCK_GAP.length; i += 1) {
        index.at.push(-1);
        index.size.push(0);
      }
    }
    started = true;
    node.forEach((child, offset) => {
      const start = pos + 1 + offset;
      if (child.isText) {
        const text = child.text ?? "";
        for (let i = 0; i < text.length; i += 1) {
          index.text += text[i];
          index.at.push(start + i);
          index.size.push(1);
        }
      } else {
        index.text += child.type.name === "hardBreak" || child.type.name === "hard_break" ? "\n" : "￼";
        index.at.push(start);
        index.size.push(child.nodeSize);
      }
    });
    return false;
  });
  return index;
}

function findAll(doc: PMNode, needle: string): { from: number; to: number }[] {
  if (!needle) return [];
  const index = indexText(doc);
  const hits: { from: number; to: number }[] = [];
  for (let at = index.text.indexOf(needle); at >= 0; at = index.text.indexOf(needle, at + needle.length)) {
    const first = index.at[at];
    const last = index.at[at + needle.length - 1];
    if (first === undefined || last === undefined || first < 0 || last < 0) continue;
    hits.push({ from: first, to: last + (index.size[at + needle.length - 1] ?? 1) });
  }
  return hits;
}

function plainOf(markdown: string, kit: RichTextKit): string {
  try {
    const node = richTextNode(markdown, kit);
    return node.textBetween(0, node.content.size, BLOCK_GAP, "\n");
  } catch {
    return markdown;
  }
}

interface Piece {
  text?: string;
  marks: readonly Mark[];
  node?: PMNode;
}

function piecesOf(nodes: readonly PMNode[]): Piece[] {
  const pieces: Piece[] = [];
  for (const node of nodes) {
    if (node.isText) pieces.push({ text: node.text ?? "", marks: node.marks });
    else pieces.push({ node, marks: node.marks });
  }
  return pieces;
}

function inlineOnly(block: PMNode): boolean {
  if (!block.isTextblock) return false;
  let plain = true;
  block.forEach((child) => {
    if (!child.isInline) plain = false;
  });
  return plain;
}

/** The words of a block that holds one line of text, however deep it sits: a paragraph itself, or the
 *  line inside a page's row. `depth` is how many positions in its text starts. */
function lineOf(block: PMNode): { line: PMNode; depth: number } | null {
  let line = block;
  let depth = 1;
  while (!line.isTextblock) {
    if (line.childCount !== 1) return null;
    line = line.child(0);
    depth += 1;
  }
  return inlineOnly(line) ? { line, depth } : null;
}

/** The same block without its words. */
const emptied = (block: PMNode): PMNode =>
  block.type.create(block.attrs, block.isTextblock ? null : emptied(block.child(0)), block.marks);

const isBlank = (block: PMNode | null): boolean => {
  const found = block && lineOf(block);
  return Boolean(found && found.line.content.size === 0);
};

/** How far a run of blocks can be opened at one end to join the text beside it. */
function openTo(block: PMNode, end: "firstChild" | "lastChild"): number {
  let depth = 0;
  for (let node: PMNode | null = block; node; node = node[end]) {
    if (node.isAtom || node.isText) return 0;
    depth += 1;
    if (node.isTextblock) return depth;
  }
  return 0;
}

const pause = (ms: number) =>
  ms > 0 ? new Promise<void>((resolve) => setTimeout(resolve, ms)) : Promise.resolve();

/** The block around an emptied line that these blocks can stand in for. */
function emptyPlace(doc: PMNode, at: number, blocks: PMNode[]): { from: number; to: number } | null {
  const $at = doc.resolve(at);
  if (!$at.parent.isTextblock || $at.parent.content.size) return null;
  for (let depth = $at.depth; depth > 0; depth -= 1) {
    const parent = $at.node(depth - 1);
    const index = $at.index(depth - 1);
    if (parent.canReplace(index, index + 1, Fragment.fromArray(blocks)))
      return { from: $at.before(depth), to: $at.after(depth) };
    if (parent.childCount !== 1) return null;
  }
  return null;
}

export function typeIntoRichText(agent: AgentInRoom, options: RichTextTypistOptions): RichTextTypist {
  const { field, kit, user } = options;
  const pace = options.pace ?? RICH_TEXT_PACE;
  const linger = options.linger ?? 1_500;
  const schema = kit.schema;
  const fragment = agent.doc.getXmlFragment(field);
  let cursor: Y.RelativePosition | null = null;
  let left = false;

  const current = () => initProseMirrorDoc(fragment, schema);

  const showCursor = (position: number, mapping: ReturnType<typeof current>["mapping"]) => {
    const relative = absolutePositionToRelativePosition(position, fragment, mapping);
    cursor = relative;
    const json = Y.relativePositionToJSON(relative);
    agent.setFields({ user, cursor: { anchor: json, head: json } });
  };

  const change = (build: (tr: Transform) => number | null): number | null => {
    if (left) throw new Error(`${agent.agent.name} has left this document.`);
    const { doc, meta } = current();
    const tr = new Transform(doc);
    const built = build(tr);
    const steps = tr.steps.length;
    if (options.review && tr.docChanged) options.review(tr);
    const end = built === null ? null : tr.mapping.slice(steps).map(built, -1);
    if (tr.docChanged) agent.transact(() => updateYFragment(agent.doc, fragment, tr.doc, meta));
    if (end !== null) showCursor(Math.max(0, Math.min(end, tr.doc.content.size)), meta.mapping);
    return end;
  };

  const resolve = (relative: Y.RelativePosition): number | null => {
    const { mapping } = current();
    return relativePositionToAbsolutePosition(agent.doc, fragment, relative, mapping);
  };

  const here = (fallback: number) => (cursor ? (resolve(cursor) ?? fallback) : fallback);

  const typeInline = async (nodes: readonly PMNode[], start: number, inherit: boolean) => {
    const pieces = piecesOf(nodes);
    const plain = inherit && pieces.every((piece) => !piece.marks.length);
    const total = pieces.reduce((sum, piece) => sum + (piece.text?.length ?? 1), 0);
    const size = Math.max(pace.chars, Math.ceil(total / Math.max(1, pace.steps)));
    let position = start;
    let budget = size;
    const queue = pieces.map((piece) => ({ ...piece }));
    while (queue.length) {
      position = here(position);
      change((tr) => {
        let at = position;
        let room = budget;
        while (queue.length && room > 0) {
          const piece = queue[0]!;
          if (piece.node) {
            tr.insert(at, piece.node);
            at += piece.node.nodeSize;
            room -= 1;
            queue.shift();
            continue;
          }
          const text = piece.text ?? "";
          const chunk = text.slice(0, room);
          if (chunk) {
            const marks = plain ? tr.doc.resolve(at).marks() : piece.marks;
            tr.insert(at, schema.text(chunk, marks));
            at += chunk.length;
            room -= chunk.length;
          }
          if (chunk.length >= text.length) queue.shift();
          else piece.text = text.slice(chunk.length);
        }
        position = at;
        return at;
      });
      budget = size;
      if (queue.length) await pause(pace.every);
    }
    return position;
  };

  return {
    read: () => richTextMarkdown(fragment, kit),

    async replace(find, replacement, replaceOptions = {}) {
      if (!find) throw new RichTextEditRejected("invalid_request", "Say which passage to replace.");
      const { doc, mapping } = current();
      let hits = findAll(doc, find);
      if (!hits.length) {
        const plain = plainOf(find, kit);
        if (plain && plain !== find) hits = findAll(doc, plain);
      }
      if (!hits.length)
        throw new RichTextEditRejected(
          "not_found",
          "That passage isn't in the document. Read the document again and quote its words exactly.",
        );
      if (hits.length > 1 && !replaceOptions.all)
        throw new RichTextEditRejected(
          "ambiguous",
          `That passage appears ${hits.length} times. Include more of the words around it, or replace all of them.`,
        );
      const anchored = hits.map((hit) => ({
        from: absolutePositionToRelativePosition(hit.from, fragment, mapping),
        to: absolutePositionToRelativePosition(hit.to, fragment, mapping),
      }));
      const parsed = replacement ? richTextNode(replacement, kit) : null;
      const blocks: PMNode[] = [];
      parsed?.forEach((block) => blocks.push(block));
      const single = blocks.length === 1 ? lineOf(blocks[0]!)?.line : null;
      const usual = single && lineOf(richTextNode("a", kit).child(0))?.line;
      const plain = Boolean(single && usual && single.type === usual.type && single.hasMarkup(usual.type, usual.attrs));
      let changed = 0;
      for (const hit of anchored.reverse()) {
        const from = resolve(hit.from);
        const to = resolve(hit.to);
        if (from === null || to === null || to < from) continue;
        // Where a whole line went, what comes brings its own kind: a heading, a list, a table.
        let whole: { from: number; to: number } | null = null;
        change((tr) => {
          tr.delete(from, to);
          if (blocks.length && !plain) whole = emptyPlace(tr.doc, from, blocks);
          return from;
        });
        const place = whole as { from: number; to: number } | null;
        if (single) {
          const inline: PMNode[] = [];
          single.forEach((node) => inline.push(node));
          let start = from;
          if (place) {
            change((tr) => {
              tr.replaceWith(place.from, place.to, emptied(blocks[0]!));
              start = place.from + lineOf(blocks[0]!)!.depth;
              return start;
            });
          }
          await typeInline(inline, start, plain);
        } else if (blocks.length) {
          change((tr) => {
            if (place) {
              tr.replaceWith(place.from, place.to, blocks);
              return place.from + Fragment.fromArray(blocks).size;
            }
            const slice = new Slice(
              Fragment.fromArray(blocks),
              openTo(blocks[0]!, "firstChild"),
              openTo(blocks[blocks.length - 1]!, "lastChild"),
            );
            tr.replace(from, from, slice);
            return tr.mapping.map(from, 1);
          });
        }
        changed += 1;
        await pause(pace.every);
      }
      return changed;
    },

    async append(markdown) {
      const parsed = richTextNode(markdown, kit);
      const blocks: PMNode[] = [];
      parsed.forEach((block) => blocks.push(block));
      for (const block of blocks) {
        const { doc } = current();
        // An empty last line is where the writing goes on.
        const end = doc.content.size;
        const at = isBlank(doc.lastChild) ? end - doc.lastChild!.nodeSize : end;
        const found = lineOf(block);
        if (found && found.line.content.size > 0) {
          const start = at + found.depth;
          change((tr) => {
            tr.replaceWith(at, end, emptied(block));
            return start;
          });
          const inline: PMNode[] = [];
          found.line.forEach((node) => inline.push(node));
          await typeInline(inline, start, false);
        } else {
          change((tr) => {
            tr.replaceWith(at, end, block);
            return tr.doc.content.size;
          });
        }
        await pause(pace.every * 4);
      }
    },

    write(markdown) {
      if (left) throw new Error(`${agent.agent.name} has left this document.`);
      const node = richTextNode(markdown, kit);
      if (options.review) {
        change((tr) => {
          tr.replaceWith(0, tr.doc.content.size, node.content);
          return null;
        });
        return;
      }
      agent.transact(() => {
        const { meta } = current();
        updateYFragment(agent.doc, fragment, node, meta);
      });
    },

    undo: () => agent.undo(),

    async leave() {
      if (left) return;
      left = true;
      await pause(linger);
      agent.setFields(null);
    },
  };
}
