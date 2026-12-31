// @vitest-environment jsdom
// The files the app and the agents' program (`misty-canvas-model`, `src/page`) exchange. Each side
// makes one and reads the other's, so neither can change the format alone. After a wanted change,
// MISTY_CANVAS_UPDATE_FIXTURES=1 writes this side's anew.
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, it } from "vitest";
import * as Y from "yjs";
import {
  markdownToRows,
  newPage,
  pageDocSchema,
  pageFromState,
  pageJSON,
  startPage,
} from "@misty-ui/desktop/page/engine";
import { readPageFile, savePage } from "./pageCodec";

const fixtures = resolve(
  import.meta.dirname,
  "../../../../../packages/canvas/crates/misty-canvas-model/tests/fixtures",
);
const markdown = readFileSync(`${fixtures}/page.md`, "utf8");

const read = (name: string) =>
  pageFromState(readPageFile(readFileSync(`${fixtures}/${name}`, "utf8")));

function kept(name: string, made: Y.Doc): Y.Doc {
  if (process.env.MISTY_CANVAS_UPDATE_FIXTURES)
    writeFileSync(`${fixtures}/${name}`, savePage(made));
  return read(name);
}

it("writes the page the agents' program reads", async () => {
  const made = newPage("Launch", await markdownToRows(markdown));
  const page = kept("app.page", made);
  expect(page.getMap("meta").get("title")).toBe("Launch");
  expect(pageJSON(page)).toEqual(pageJSON(made));
});

it("starts an empty page with the very change the agents' program makes", () => {
  const made = new Y.Doc();
  startPage(made);
  expect(savePage(kept("app-empty.page", made))).toBe(savePage(made));
});

it("reads a page the agents' program made, with the rows its own Markdown gives", async () => {
  const doc = read("host.page");
  expect(doc.getMap("meta").get("title")).toBe("Launch");
  const page = pageJSON(doc);
  pageDocSchema().nodeFromJSON(page).check();
  const todos = page.content!.splice(-2).map((row) => row.content![0]!);
  expect(
    todos.map((line) => [line.attrs!.kind, line.attrs!.checked, line.content![0]!.text]),
  ).toEqual([
    ["todo", true, "Ask Ada"],
    ["todo", false, "Ask Grace"],
  ]);
  // Pasted code keeps an empty last line that the fence stands on.
  const ours = JSON.stringify(pageJSON(newPage("Launch", await markdownToRows(markdown))));
  expect(page).toEqual(JSON.parse(ours.replace("const b = 2;\\n", "const b = 2;")));
});
