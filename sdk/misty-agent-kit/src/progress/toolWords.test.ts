import { describe, expect, it } from "vitest";
import { runSummary, stepSaid, type ProgressStep } from "./progressTimeline";
import { stepView } from "./stepView";
import { projectPath, shortPath, toolKind, toolLabel } from "./toolWords";

const step = (name: string, args?: unknown, more: Partial<ProgressStep> = {}): ProgressStep => ({
  type: "tool",
  id: `${name} ${JSON.stringify(args)}`,
  name,
  args,
  state: "completed",
  attempts: 1,
  ...more,
});

describe("what a step says it did", () => {
  it("names what each engine's own tools acted on", () => {
    const calls: [name: string, args: unknown, label: string][] = [
      ["Read", { file_path: "/w/cart.ts" }, "Read /w/cart.ts"],
      ["read_file", { absolute_path: "/w/cart.ts" }, "Read /w/cart.ts"],
      ["edit", { filePath: "cart.ts" }, "Edited cart.ts"],
      ["replace", { file_path: "cart.ts" }, "Edited cart.ts"],
      ["apply_patch", { input: "*** Begin Patch\n*** Update File: a/z.ts\n" }, "Edited a/z.ts"],
      ["Grep", { pattern: "total|sum", path: "/w/src" }, "Searched total|sum in src"],
      ["Glob", { pattern: "**/*.ts" }, "Searched **/*.ts"],
      ["list_directory", { path: "src/cart" }, "Listed cart"],
      ["WebSearch", { query: "stockfish tests" }, "Searched stockfish tests"],
      ["WebFetch", { url: "https://www.a.dev/docs/?key=1" }, "Read a.dev/docs"],
      ["Skill", { skill: "pdf" }, "Used the pdf skill"],
      ["ToolSearch", { query: "select:mcp__misty__files" }, "Loaded files tool"],
      [
        "AskUserQuestion",
        { questions: [{ question: "I found two menus. Which one is it?" }] },
        "Asked Which one is it?",
      ],
    ];
    for (const [name, args, label] of calls) expect(toolLabel(name, false, args)).toBe(label);
  });

  it("names what Misty's own tools and connectors acted on", () => {
    expect(toolLabel("mcp__misty__files", false, { action: "grep", pattern: "menu" })).toBe(
      "Searched menu",
    );
    expect(toolLabel("mcp__misty__browser", false, { action: "snapshot", tabId: "1" })).toBe(
      "Looked at a page",
    );
    expect(toolLabel("mcp__notion__notion-search", false, { query: "roadmap" })).toBe(
      "Searched roadmap in Notion",
    );
    // What someone wrote never becomes a label.
    expect(toolLabel("mcp__misty__spaces", false, { action: "message_send", text: "hi" })).toBe(
      "Sent a message",
    );
  });

  it("names what a command given to Misty's one tool did", () => {
    const did = (run: string) => toolLabel("mcp__misty__misty", false, { run });
    expect(did("open https://www.a.dev/docs && read")).toBe("Opened a.dev/docs");
    expect(did("misty workflows run --workflow-id w1")).toBe("Ran a workflow");
    expect(did("misty tabs open --page files")).toBe("Opened tabs");
    expect(did('misty search "best ramen in LA"')).toBe("Searched best ramen in LA");
    expect(did('task create "Fix the login" --team Web')).toBe("Created a task");
    expect(did('spaces message-send general "hi"')).toBe("Sent a message");
    expect(did("help teams")).toBe("Looked up Misty's commands");
    expect(toolKind("mcp__misty__misty", { run: "click a" })).toBe("browser");
  });

  it("shows a command without the shell or the folder it was run through", () => {
    const ran = (command: unknown) => stepView(step("Bash", { command })).target;
    expect(ran("/bin/zsh -lc 'python3 -c \"print(2+3)\"'")).toBe('python3 -c "print(2+3)"');
    expect(ran('/bin/bash -lc "rg \\"foo\\" src"')).toBe('rg "foo" src');
    expect(ran(["bash", "-lc", "git status"])).toBe("git status");
    expect(ran("cd /w && npm test")).toBe("npm test");
    expect(ran("# why\nls -la")).toBe("ls -la");
    expect(ran("bash -c 'a' && echo 'b'")).toBe("bash -c 'a' && echo 'b'");
  });

  it("uses the engine's own title only for a call that names nothing", () => {
    expect(stepSaid(step("search", null, { title: "`foo` within src" }))).toBe("foo within src");
    expect(stepSaid(step("read", { path: "a.ts" }, { title: "Read a.ts" }))).toBe("");
    expect(stepSaid(step("Write `a.ts`"))).toBe("Write a.ts");
    expect(toolKind("Write `a.ts`")).toBe("edit");
    expect(toolLabel("constructor", false, {})).toBe("Used constructor");
  });

  it("tells a file from the project's folder, or by its last folder outside it", () => {
    expect(projectPath("/private/tmp/shop/src/a.ts", "/tmp/shop/")).toBe("src/a.ts");
    expect(projectPath("./src/a.ts", "/tmp/shop")).toBe("src/a.ts");
    expect(projectPath("C:\\shop\\a.ts", "C:\\shop")).toBe("a.ts");
    expect(shortPath("/shop/a/b/c/d.ts", "/shop")).toBe("b/c/d.ts");
    expect(shortPath("/Users/ana/notes/plan.md", "/shop")).toBe("notes/plan.md");
  });
});

describe("a run's one line", () => {
  it("names the one thing of a kind and counts several", () => {
    expect(
      runSummary([
        step("Read", { file_path: "/w/a.ts" }),
        step("Read", { file_path: "/w/b.ts" }),
        step("Edit", { file_path: "/w/src/c.ts", old_string: "1" }),
        step("Edit", { file_path: "/w/src/c.ts", old_string: "2" }),
        step("Bash", { command: "npm test" }),
      ]),
    ).toBe("Read 2 files, edited c.ts, ran npm test");
  });

  it("keeps a long run to what it changed and ran, and always what failed", () => {
    expect(
      runSummary([
        step("Read", { file_path: "/w/a.ts" }),
        step("Grep", { pattern: "x" }),
        step("WebSearch", { query: "x" }),
        step("Skill", { skill: "pdf" }),
        step("Edit", { file_path: "/w/a.ts" }),
        step("Bash", { command: "npm test" }, { state: "failed" }),
      ]),
    ).toBe("Read a.ts, edited a.ts, ran npm test, and more, 1 failed");
  });

  it("counts a connector by its name, not as files or code", () => {
    expect(
      runSummary([
        step("mcp__notion__search", { query: "a" }),
        step("mcp__notion__fetch_page", { query: "b" }),
      ]),
    ).toBe("Used Notion 2 times");
  });
});
