import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { carryChange, countChanges, mergeTextThreeWay } from "./three_way_merge";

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

describe("repeated lines", () => {
  it("keeps every line when both sides change text that repeats", () => {
    const base = "}\n}\nfn b\n}\n";
    const local = "}\nfn b\n}\n";
    const incoming = "}\n}\n}\nfn b\n}\n";
    expect(mergeTextThreeWay(base, local, incoming).kind).toBe("conflict");
  });

  it("asks when a change sits right beside another one", () => {
    expect(mergeTextThreeWay("a\nb\nc\n", "A\nb\nc\n", "a\nB\nc\n").kind).toBe("conflict");
  });

  it("asks when both sides add to a file without a final line break", () => {
    expect(mergeTextThreeWay("a\nb", "a\nb\nmine", "a\nb\ntheirs").kind).toBe("conflict");
  });
});

describe("large files", () => {
  it("merges 200,000 lines without running out of stack", () => {
    const lines = Array.from({ length: 200_000 }, (_, i) => `line ${i % 90_000} ${i}`);
    const local = ["mine", ...lines, ""].join("\n");
    const incoming = [...lines, "theirs", ""].join("\n");
    const result = mergeTextThreeWay([...lines, ""].join("\n"), local, incoming);
    expect(result).toMatchObject({ kind: "clean" });
    if (result.kind === "clean")
      expect(result.merged === ["mine", ...lines, "theirs", ""].join("\n")).toBe(true);
  });

  it("merges changes at both ends of a long file on one side", () => {
    const lines = Array.from({ length: 6000 }, (_, i) => (i % 3 ? `line ${i}` : "}"));
    const mine = lines.with(10, "mine top").with(5990, "mine bottom");
    const theirs = lines.with(3001, "theirs");
    const result = mergeTextThreeWay(lines.join("\n"), mine.join("\n"), theirs.join("\n"));
    expect(result.kind === "clean" && result.merged).toBe(mine.with(3001, "theirs").join("\n"));
  });
});

describe("compared with git merge-file", () => {
  it("only calls a merge clean when git does too, with the same text", () => {
    let seed = 20261223;
    const random = (below: number) => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      return Math.floor((seed / 2 ** 32) * below);
    };
    const folder = mkdtempSync(join(tmpdir(), "misty-merge-"));
    const git = (base: string, local: string, incoming: string) => {
      const files = [local, base, incoming].map((text, i) => {
        const path = join(folder, String(i));
        writeFileSync(path, text);
        return path;
      });
      const run = spawnSync("git", ["merge-file", "-p", ...files], { encoding: "utf8" });
      return run.status === 0 ? run.stdout : null;
    };
    let clean = 0;
    let bothClean = 0;
    try {
      for (let round = 0; round < 250; round++) {
        // Few different lines, so most of them repeat.
        const alphabet = 2 + random(12);
        const line = () => `${"abcdefghijklmn"[random(alphabet)]}\n`;
        const base = Array.from({ length: random(14) }, line);
        const edit = () => {
          const next = [...base];
          for (let n = 1 + random(2); n > 0; n--)
            next.splice(
              random(next.length + 1),
              random(3),
              ...Array.from({ length: random(3) }, line),
            );
          const text = next.join("");
          return random(8) ? text : text.replace(/\n$/, "");
        };
        const [b, l, i] = [base.join(""), edit(), edit()];
        const ours = mergeTextThreeWay(b, l, i);
        const theirs = git(b, l, i);
        if (theirs !== null) bothClean++;
        if (ours.kind !== "clean") continue;
        clean++;
        expect({ b, l, i, merged: ours.merged }).toEqual({ b, l, i, merged: theirs });
      }
    } finally {
      rmSync(folder, { recursive: true, force: true });
    }
    expect(clean).toBeGreaterThan(bothClean * 0.4);
  }, 60_000);
});

describe("carryChange", () => {
  it("moves later typing into the text an agent started from", () => {
    const before = "one\ntwo\nthree\n";
    const agent = "one\nadded\ntwo\nthree\n";
    const typed = "one\nadded\ntwo\nthree\nmine\n";
    expect(carryChange(before, agent, typed)).toBe("one\ntwo\nthree\nmine\n");
  });

  it("keeps typing right beside an agent's change", () => {
    expect(carryChange("one\ntwo\n", "one\nadded\ntwo\n", "one\nadded\nmine\ntwo\n")).toBe(
      "one\nmine\ntwo\n",
    );
  });

  it("leaves lines alone that the agent changed too", () => {
    expect(carryChange("one\ntwo\n", "one\nagent\n", "one\nagent!\n")).toBe("one\ntwo\n");
    expect(countChanges("one\ntwo\n", "one\nagent!\n")).toBe(1);
  });
});
