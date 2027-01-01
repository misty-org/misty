import * as Y from "yjs";
import { noteFragment } from "@features/spaces/note/noteEngine";

/** What this notebook's note already got a block for, so one that somebody took out stays out. */
const placedIn = (doc: Y.Doc) => doc.getMap<boolean>("placed");

const fileOf = (row: unknown): string => {
  const lead = row instanceof Y.XmlElement ? row.get(0) : null;
  return lead instanceof Y.XmlElement && lead.nodeName === "file"
    ? String(lead.getAttribute("fileId") ?? "")
    : "";
};

function eachRow(
  inside: Y.XmlFragment | Y.XmlElement,
  visit: (row: Y.XmlElement, parent: Y.XmlFragment | Y.XmlElement, at: number) => void,
) {
  // From the end, so taking one out leaves the others where they were counted.
  for (let at = inside.length - 1; at >= 0; at -= 1) {
    const node = inside.get(at);
    if (!(node instanceof Y.XmlElement)) continue;
    eachRow(node, visit);
    if (node.nodeName === "row") visit(node, inside, at);
  }
}

/** The notes that have a block anywhere on this note. */
export function blocksOf(doc: Y.Doc): Set<string> {
  const found = new Set<string>();
  eachRow(noteFragment(doc), (row) => {
    const id = fileOf(row);
    if (id) found.add(id);
  });
  return found;
}

export const markPlaced = (doc: Y.Doc, id: string) =>
  doc.transact(() => placedIn(doc).set(id, true), "notebook");

function takeOut(parent: Y.XmlFragment | Y.XmlElement, row: Y.XmlElement, at: number) {
  // What was nested under the block stays, in its place.
  const below = row
    .toArray()
    .slice(1)
    .map((node) => (node as Y.XmlElement).clone());
  parent.delete(at, 1);
  if (below.length) parent.insert(at, below);
  else if (parent.length === 0) parent.insert(at, [blankRow()]);
}

function blankRow() {
  const row = new Y.XmlElement("row");
  row.insert(0, [new Y.XmlElement("line")]);
  return row;
}

function fileRow(id: string) {
  const row = new Y.XmlElement("row");
  const file = new Y.XmlElement("file");
  row.setAttribute("id", `page-${id}`);
  file.setAttribute("fileId", id);
  row.insert(0, [file]);
  return row;
}

/** Gives every note of a notebook a block on the notebook's own note, and takes away the block of
 *  one that left. Two people who open the notebook at once may both add the same block; the
 *  second is taken out again. */
export function reconcileNotebook(
  doc: Y.Doc,
  /** In order. Someone's private notes are left out: the others must not learn of them. */
  open: readonly string[],
  /** Whether this note left the notebook, or left the Library. */
  left: (id: string) => boolean,
) {
  const placed = placedIn(doc);
  const missing = open.filter((id) => !placed.has(id));
  const gone = [...placed.keys()].filter(left);
  const seen = new Map<string, number>();
  eachRow(noteFragment(doc), (row) => {
    const id = String(row.getAttribute("id") ?? "");
    if (id.startsWith("page-") && fileOf(row)) seen.set(id, (seen.get(id) ?? 0) + 1);
  });
  const twice = new Set([...seen].filter(([, count]) => count > 1).map(([id]) => id));
  if (!missing.length && !gone.length && !twice.size) return;
  doc.transact(() => {
    const note = noteFragment(doc);
    if (gone.length || twice.size) {
      const out = new Set(gone);
      const left = new Map(seen);
      eachRow(note, (row, parent, at) => {
        const file = fileOf(row);
        if (!file) return;
        const id = String(row.getAttribute("id") ?? "");
        const count = left.get(id) ?? 0;
        if (out.has(file)) takeOut(parent, row, at);
        else if (twice.has(id) && count > 1) {
          left.set(id, count - 1);
          takeOut(parent, row, at);
        }
      });
      for (const id of gone) placed.delete(id);
    }
    if (!missing.length) return;
    const there = blocksOf(doc);
    const rows = missing.filter((id) => !there.has(id)).map(fileRow);
    if (rows.length) {
      const last = note.length ? note.get(note.length - 1) : null;
      // A last empty line stays the last line, to write on.
      const blank =
        last instanceof Y.XmlElement &&
        last.length === 1 &&
        last.get(0) instanceof Y.XmlElement &&
        (last.get(0) as Y.XmlElement).nodeName === "line" &&
        !(last.get(0) as Y.XmlElement).toArray().some((text) => String(text));
      note.insert(blank ? note.length - 1 : note.length, rows);
    }
    for (const id of missing) placed.set(id, true);
  }, "notebook");
}
