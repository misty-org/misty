import { describe, expect, it } from "vitest";
import { noteText, noteTitle, savedNotes, withNoteText, withoutNote } from "./workspace_notes";

const kept = "---\nname: run-tests\n---\n\n# Run tests before committing\n\nAlways.\n";

describe("workspace notes", () => {
  it("hides the lines the agent keeps at the top and puts them back", () => {
    expect(noteText(kept)).toBe("# Run tests before committing\n\nAlways.\n");
    expect(withNoteText(kept, "Never.")).toBe("---\nname: run-tests\n---\n\nNever.");
    expect(withNoteText("Plain", "Changed")).toBe("Changed");
  });

  it("names a note by the agent's line about it, its heading, then its file", () => {
    const note = { path: "/m/run-tests.md", content: kept, saved: true };
    expect(noteTitle(note)).toBe("Run tests before committing");
    expect(noteTitle({ ...note, content: "Always." })).toBe("Run tests");
    const described = (line: string) =>
      noteTitle({ ...note, content: `---\ndescription: ${line}\n---\n\n# Tests\n` });
    expect(described("Tests run before a commit")).toBe("Tests run before a commit");
    expect(described('"Say \\"done\\" last"')).toBe('Say "done" last');
    expect(described(">")).toBe("Tests");
    expect(noteTitle({ path: "/p/AGENTS.md", content: "# Harbor", saved: false })).toBe(
      "AGENTS.md",
    );
  });

  it("lists the newest first and leaves out the index", () => {
    const note = (file: string, at: number, saved = true) => ({
      id: `file:/m/${file}`,
      path: `/m/${file}`,
      content: "",
      saved,
      editable: saved,
      at,
    });
    const index = note("MEMORY.md", 9);
    const files = (notes: ReturnType<typeof note>[]) =>
      savedNotes(notes).map((found) => found.path);
    expect(files([index, note("a.md", 1), note("b.md", 2), note("AGENTS.md", 3, false)])).toEqual([
      "/m/b.md",
      "/m/a.md",
    ]);
    expect(files([index])).toEqual(["/m/MEMORY.md"]);
  });

  it("takes a note's line out of the index", () => {
    expect(withoutNote("- [A](a.md) — one\n- [B](b.md) — two\n", "a.md")).toBe(
      "- [B](b.md) — two\n",
    );
  });
});
