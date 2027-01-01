import type { Item } from "@misty/agent-kit/turns/turnItemTypes";
import { describe, expect, it } from "vitest";
import { commandChanges, editedPaths, pathInFolder } from "./agentEditItems";

const item = (body: object) => body as unknown as Item;

describe("which files an agent's step changes", () => {
  it.each([
    [
      {
        type: "file_change",
        path: "a.ts",
        changes: [{ path: "a.ts", kind: "move", moveTo: "b.ts" }],
      },
      ["a.ts", "b.ts"],
    ],
    [{ type: "tool", name: "Edit", input: { file_path: "/w/a.ts" } }, ["/w/a.ts"]],
    [{ type: "tool", name: "NotebookEdit", input: { notebook_path: "n.ipynb" } }, ["n.ipynb"]],
    [
      { type: "tool", name: "Change it", input: { kind: "edit", locations: [{ path: "a.ts" }] } },
      ["a.ts"],
    ],
    [{ type: "tool", name: "Read", input: { file_path: "/w/a.ts" } }, []],
    [{ type: "tool", name: "write", server: "notes", input: { path: "a.ts" } }, []],
    [{ type: "file_read", path: "a.ts" }, []],
  ])("%j", (body, paths) => {
    expect(editedPaths(item(body))).toEqual(paths);
  });

  it("only takes paths inside the run's folder", () => {
    expect(pathInFolder("/w", "/w/src/../a.ts")).toBe("a.ts");
    expect(pathInFolder("/w", "./src/a.ts")).toBe("src/a.ts");
    expect(pathInFolder("/w", "a.ts", "/w/src")).toBe("src/a.ts");
    expect(pathInFolder("/w", "/work/a.ts")).toBeUndefined();
    expect(pathInFolder("/w", "../a.ts")).toBeUndefined();
    const remote = "device:mac:/w";
    expect(pathInFolder(remote, "device:mac:/w/src/a.ts")).toBe("src/a.ts");
    expect(pathInFolder(remote, "src/a.ts")).toBe("src/a.ts");
    for (const [folder, path] of [
      [remote, "/w/a.ts"],
      [remote, "ssh:mac:/w/a.ts"],
      ["/w", "device:mac:/w/a.ts"],
    ])
      expect(pathInFolder(folder!, path!)).toBeUndefined();
    expect(pathInFolder("C:\\w", "C:\\w\\src\\a.ts")).toBe("src/a.ts");
  });
});

describe("which files an agent's command changes", () => {
  const file = { absolute: "/w/src/a.ts", relative: "src/a.ts", gone: false };
  it.each([
    "rm src/a.ts",
    "cd src && rm -f a.ts",
    "cat > src/a.ts <<'EOF'\nx\nEOF",
    "echo hi >> /w/src/a.ts",
    "sed -i '' 's/a/b/' src/a.ts",
    "mv src/old.ts src/a.ts",
    "python3 - <<'EOF'\nopen('src/a.ts','w').write('x')\nEOF",
  ])("%s", (command) => {
    expect(commandChanges(command, file)).toBe(true);
  });
  it.each([
    "git checkout -- src/a.ts",
    "npx prettier --write src/a.ts",
    "cargo fmt -- src/a.ts",
    "cat src/a.ts",
    "npm test src/a.ts 2>/dev/null",
    "grep x src/a.ts > out.txt",
    "rm src/b.ts",
    "rm -rf src",
  ])("not %s", (command) => {
    expect(commandChanges(command, file)).toBe(false);
  });
  it("counts what was in a folder it removed", () => {
    expect(commandChanges("rm -rf src", { ...file, gone: true })).toBe(true);
  });
});
