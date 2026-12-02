import { beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  files: [] as Array<{ rel: string; isDir: boolean }>,
  reads: 0,
}));
vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string) => {
    if (command === "project_file_index") {
      native.reads += 1;
      return native.files;
    }
    return undefined;
  }),
}));

import { matchMentionEntries, mentionIndex, prefetchMentionIndex } from "./mention_files";
import { useFileIndex } from "@/features/agents/context-panel/files/file_index";

beforeEach(() => {
  native.reads = 0;
  native.files = [
    { rel: "README.md", isDir: false },
    { rel: "src", isDir: true },
    { rel: "src/app.ts", isDir: false },
    { rel: "src/components/AppShell.tsx", isDir: false },
    { rel: "docs/apple.md", isDir: false },
    { rel: "src/deep/nested/map_app.ts", isDir: false },
  ];
  useFileIndex.setState({ byRoot: {} });
});

const names = (query: string, root = "/repo", limit?: number) =>
  mentionIndex(root).then((entries) =>
    matchMentionEntries(entries, root, query, limit).map((entry) => entry.rel),
  );

describe("@-mentioning a file in the chat's folder", () => {
  it("reads the folder's files once and lists them, shallow first, with nothing typed", async () => {
    prefetchMentionIndex("/repo");
    expect(await names("")).toEqual([
      "README.md",
      "src",
      "docs/apple.md",
      "src/app.ts",
      "src/components/AppShell.tsx",
      "src/deep/nested/map_app.ts",
    ]);
    await names("app");
    expect(native.reads).toBe(1);
  });

  it("puts names that start with what was typed first, and skips what doesn't match", async () => {
    const found = await names("app");
    expect(found[0]).toBe("src/app.ts");
    expect(found).toContain("src/components/AppShell.tsx");
    expect(found).not.toContain("README.md");
  });

  it("matches the letters in order even when they're apart", async () => {
    expect(await names("cmpshl")).toEqual(["src/components/AppShell.tsx"]);
  });

  it("takes a full path inside the folder, and nothing outside it", async () => {
    expect(await names("/repo/src/app")).toContain("src/app.ts");
    expect(await names("/repo")).toHaveLength(6);
    expect(await names("/elsewhere/app")).toEqual([]);
    expect(await names("C:\\repo\\src", "C:\\repo")).toContain("src");
  });

  it("shows at most as many as asked", async () => {
    expect(await names("", "/repo", 2)).toHaveLength(2);
  });

  it("waits for a folder still being read", async () => {
    let release: (value: unknown) => void = () => undefined;
    const { invoke } = await import("@/native/invoke");
    vi.mocked(invoke).mockImplementationOnce(
      () => new Promise((resolve) => (release = resolve)) as never,
    );
    const pending = names("readme", "/slow");
    release([{ rel: "README.md", isDir: false }]);
    expect(await pending).toEqual(["README.md"]);
  });
});
