import { describe, expect, it } from "vitest";
import { mergeTextThreeWay } from "./three_way_merge";

describe("mergeTextThreeWay", () => {
  it("merges non-overlapping edits at the top and bottom of a file cleanly", () => {
    const base = [
      "import { db } from './db';",
      "",
      "export function signIn(email: string) {",
      "  const user = db.find(email);",
      "  return user;",
      "}",
      "",
      "export function signOut(id: string) {",
      "  db.delete(id);",
      "}",
      "",
    ].join("\n");

    // Person edits signOut at the bottom.
    const local = base.replace("  db.delete(id);", "  db.delete(id);\n  return true;");
    // Agent edits signIn at the top.
    const incoming = base.replace(
      "  const user = db.find(email);",
      "  const user = db.find(email);\n  if (!user) throw new Error('missing');",
    );

    const result = mergeTextThreeWay(base, local, incoming);
    expect(result.kind).toBe("clean");
    if (result.kind === "clean") {
      expect(result.merged).toContain("if (!user) throw new Error('missing');");
      expect(result.merged).toContain("db.delete(id);\n  return true;");
      expect(result.localChanged).toBe(true);
      expect(result.incomingChanged).toBe(true);
    }
  });

  it("reports a conflict when both the person and the agent modify the same line differently", () => {
    const base = "line 1\nconst timeout = 1000;\nline 3\n";
    const local = "line 1\nconst timeout = 2500;\nline 3\n";
    const incoming = "line 1\nconst timeout = 5000;\nline 3\n";

    const result = mergeTextThreeWay(base, local, incoming);
    expect(result.kind).toBe("conflict");
    if (result.kind === "conflict") {
      expect(result.conflicts).toHaveLength(1);
      expect(result.conflicts[0]!.localLines).toEqual(["const timeout = 2500;"]);
      expect(result.conflicts[0]!.incomingLines).toEqual(["const timeout = 5000;"]);
    }
  });

  it("reports a conflict when both sides insert different lines at the exact same position", () => {
    const base = "a\nb\n";
    const local = "a\nlocal insert\nb\n";
    const incoming = "a\nagent insert\nb\n";

    const result = mergeTextThreeWay(base, local, incoming);
    expect(result.kind).toBe("conflict");
  });

  it("merges cleanly when both sides make the exact same edit on the same lines", () => {
    const base = "a\nold\nc\n";
    const local = "a\nfixed\nc\n";
    const incoming = "a\nfixed\nc\n";

    const result = mergeTextThreeWay(base, local, incoming);
    expect(result).toEqual({
      kind: "clean",
      merged: "a\nfixed\nc\n",
      localChanged: true,
      incomingChanged: true,
    });
  });

  it("merges non-overlapping deletion and insertion across multiple hunks", () => {
    const base = "1\n2\n3\n4\n5\n6\n7\n8\n";
    const local = "1\n3\n4\n5\n6\n7\n8\n"; // deleted line 2
    const incoming = "1\n2\n3\n4\n5\n6\n6.5\n7\n8\n"; // inserted 6.5

    const result = mergeTextThreeWay(base, local, incoming);
    expect(result.kind).toBe("clean");
    if (result.kind === "clean") {
      expect(result.merged).toBe("1\n3\n4\n5\n6\n6.5\n7\n8\n");
    }
  });

  it("preserves CRLF line endings when base uses CRLF", () => {
    const base = "one\r\ntwo\r\nthree\r\nfour\r\n";
    const local = "ONE\r\ntwo\r\nthree\r\nfour\r\n";
    const incoming = "one\r\ntwo\r\nthree\r\nFOUR\r\n";

    const result = mergeTextThreeWay(base, local, incoming);
    expect(result.kind).toBe("clean");
    if (result.kind === "clean") {
      expect(result.merged).toBe("ONE\r\ntwo\r\nthree\r\nFOUR\r\n");
    }
  });

  it("handles untouched local or untouched incoming fast paths", () => {
    expect(mergeTextThreeWay("a\n", "a\n", "b\n")).toEqual({
      kind: "clean",
      merged: "b\n",
      localChanged: false,
      incomingChanged: true,
    });
    expect(mergeTextThreeWay("a\n", "b\n", "a\n")).toEqual({
      kind: "clean",
      merged: "b\n",
      localChanged: true,
      incomingChanged: false,
    });
  });

  it("detects overlap when one side deletes a block that the other side edits inside", () => {
    const base = "header\nfn a() {\n  return 1;\n}\nfooter\n";
    const local = "header\nfooter\n"; // deleted fn a
    const incoming = "header\nfn a() {\n  return 2;\n}\nfooter\n"; // modified body of fn a

    const result = mergeTextThreeWay(base, local, incoming);
    expect(result.kind).toBe("conflict");
  });
});
