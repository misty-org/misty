import { expect, it } from "vitest";
import * as Y from "yjs";
import { newPage } from "@misty-ui/desktop/page/engine";
import { blocksOf, markPlaced, reconcileNotebook } from "./notebookBlocks";

const stays = () => false;

it("gives each page one block, and leaves out one somebody took out", () => {
  const doc = newPage("Launch", []);
  reconcileNotebook(doc, ["a", "b"], stays);
  expect([...blocksOf(doc)].sort()).toEqual(["a", "b"]);
  const page = doc.getXmlFragment("page");
  const first = page
    .toArray()
    .findIndex((row) => (row as Y.XmlElement).getAttribute("id") === "page-a");
  page.delete(first, 1);
  reconcileNotebook(doc, ["a", "b"], stays);
  expect([...blocksOf(doc)]).toEqual(["b"]);
});

it("takes the block away when its page leaves, and adds it when it comes back", () => {
  const doc = newPage("Launch", []);
  reconcileNotebook(doc, ["a"], stays);
  reconcileNotebook(doc, [], (id) => id === "a");
  expect(blocksOf(doc).size).toBe(0);
  reconcileNotebook(doc, ["a"], stays);
  expect([...blocksOf(doc)]).toEqual(["a"]);
});

it("keeps one block when two people add the same one at once", () => {
  const ada = newPage("Launch", []);
  const bo = new Y.Doc();
  Y.applyUpdate(bo, Y.encodeStateAsUpdate(ada));
  for (const doc of [ada, bo]) reconcileNotebook(doc, ["a"], stays);
  Y.applyUpdate(bo, Y.encodeStateAsUpdate(ada));
  reconcileNotebook(bo, ["a"], stays);
  Y.applyUpdate(ada, Y.encodeStateAsUpdate(bo));
  const rows = ada.getXmlFragment("page").toArray() as Y.XmlElement[];
  expect(rows.filter((row) => row.getAttribute("id") === "page-a")).toHaveLength(1);
});

it("doesn't add a second block for a page that was made from the page itself", () => {
  const doc = newPage("Launch", []);
  markPlaced(doc, "a");
  reconcileNotebook(doc, ["a"], stays);
  expect(blocksOf(doc).size).toBe(0);
});
