import { describe, expect, it } from "vitest";
import { readQuery } from "./searchQuery";

describe("search prefixes", () => {
  it("narrows to a kind", () => {
    expect(readQuery("> theme")).toEqual({ text: "theme", kind: "commands" });
    expect(readQuery("!launch")).toEqual({ text: "launch", kind: "messages" });
    expect(readQuery("~ invoice")).toEqual({ text: "invoice", kind: "files" });
    expect(readQuery("/theme")).toEqual({ text: "theme", kind: "commands" });
    expect(readQuery("#roadmap")).toEqual({ text: "roadmap", kind: "space" });
  });

  it("reserves workspace search only for Workbench", () => {
    expect(readQuery("w:pick")).toEqual({ text: "w:pick" });
    expect(readQuery("  w: pick", true)).toEqual({ kind: "workspaces", text: "pick" });
  });

  it("reads plain words as a search, never as something to make", () => {
    expect(readQuery("new task: ship search")).toEqual({ text: "new task: ship search" });
    expect(readQuery("  note: ideas")).toEqual({ text: "note: ideas" });
  });
});
