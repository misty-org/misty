import { describe, expect, it } from "vitest";
import { keptNotePath, noteText, noteTitle, withNoteText } from "./workspace_notes";

const kept = "---\nname: run-tests\n---\n\n# Run tests before committing\n\nAlways.\n";

describe("workspace notes", () => {
  it("hides the lines the agent keeps at the top and puts them back", () => {
    expect(noteText(kept)).toBe("# Run tests before committing\n\nAlways.\n");
    expect(withNoteText(kept, "Never.")).toBe("---\nname: run-tests\n---\n\nNever.");
    expect(withNoteText("Plain", "Changed")).toBe("Changed");
  });

  it("names a note by its heading, then its file", () => {
    const note = { path: "/m/run-tests.md", content: kept, saved: true };
    expect(noteTitle(note)).toBe("Run tests before committing");
    expect(noteTitle({ ...note, content: "Always." })).toBe("Run tests");
    expect(noteTitle({ path: "/p/AGENTS.md", content: "# Harbor", saved: false })).toBe("AGENTS.md");
    expect(keptNotePath(note)).toBe("how-tos/run-tests-before-committing.md");
  });
});
