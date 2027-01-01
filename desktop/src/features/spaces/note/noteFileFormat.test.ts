// @vitest-environment jsdom
// The files the app and the agents' program (`misty-office`, `src/notes/model`) exchange. Each side
// makes one and reads the other's, so neither can change the format alone. After a wanted change,
// MISTY_NOTES_UPDATE_FIXTURES=1 writes this side's anew.
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, it } from "vitest";
import * as Y from "yjs";
import {
  markdownToRows,
  newNote,
  noteDocSchema,
  noteFromState,
  noteJSON,
  startNote,
} from "@features/spaces/note/noteEngine";
import { readNoteFile, saveNote } from "./noteCodec";

const fixtures = resolve(
  import.meta.dirname,
  "../../../../src-tauri/crates/misty-office/tests/notes/model/fixtures",
);
const markdown = readFileSync(`${fixtures}/page.md`, "utf8");

const read = (name: string) =>
  noteFromState(readNoteFile(readFileSync(`${fixtures}/${name}`, "utf8")));

function kept(name: string, made: Y.Doc): Y.Doc {
  if (process.env.MISTY_NOTES_UPDATE_FIXTURES) writeFileSync(`${fixtures}/${name}`, saveNote(made));
  return read(name);
}

it("writes the note the agents' program reads", async () => {
  const made = newNote("Launch", await markdownToRows(markdown));
  const note = kept("app.page", made);
  expect(note.getMap("meta").get("title")).toBe("Launch");
  expect(noteJSON(note)).toEqual(noteJSON(made));
});

it("starts an empty note with the very change the agents' program makes", () => {
  const made = new Y.Doc();
  startNote(made);
  expect(saveNote(kept("app-empty.page", made))).toBe(saveNote(made));
});

it("reads a note the agents' program made, with the rows its own Markdown gives", async () => {
  const doc = read("host.page");
  expect(doc.getMap("meta").get("title")).toBe("Launch");
  const note = noteJSON(doc);
  noteDocSchema().nodeFromJSON(note).check();
  const todos = note.content!.splice(-2).map((row) => row.content![0]!);
  expect(
    todos.map((line) => [line.attrs!.kind, line.attrs!.checked, line.content![0]!.text]),
  ).toEqual([
    ["todo", true, "Ask Ada"],
    ["todo", false, "Ask Grace"],
  ]);
  // Pasted code keeps an empty last line that the fence stands on.
  const ours = JSON.stringify(noteJSON(newNote("Launch", await markdownToRows(markdown))));
  expect(note).toEqual(JSON.parse(ours.replace("const b = 2;\\n", "const b = 2;")));
});
