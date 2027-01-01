import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";
import { AgentProgress, runningOutput } from "./AgentProgress";
import { ProjectFolder } from "./projectFolder";
import type { AiProgressItem } from "@misty/agent-kit/runs/invocationTypes";

const tool = (id: string, name: string, extra: Record<string, unknown> = {}): AiProgressItem =>
  ({ type: "tool", id, name, state: "completed", ...extra }) as AiProgressItem;

function show(items: AiProgressItem[], live = true) {
  return render(
    <TooltipProvider>
      <AgentProgress items={items} live={live} />
    </TooltipProvider>,
  );
}

const fold = (name: RegExp) => screen.getByRole("button", { name });

afterEach(cleanup);

describe("an agent's turn, step by step", () => {
  it("draws nothing for a turn with no steps", () => {
    const { container } = show([]);
    expect(container.textContent).toBe("");
  });

  it("folds a run of steps behind one line saying what it did, and leaves a step on its own as its own line", async () => {
    show([
      tool("1", "Bash", { args: { command: "npm test" } }),
      { type: "note", text: "Tests pass. Now the docs." } as AiProgressItem,
      tool("2", "Bash", { args: { command: "ls" } }),
      tool("3", "Bash", { args: { command: "pwd" } }),
    ]);
    const alone = fold(/^Rannpm test/);
    expect(alone.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(alone);
    // In its row, and again in what the row opens to.
    expect(screen.getAllByText(/npm test/)).toHaveLength(2);
    expect(fold(/^Ran 2 commands/).getAttribute("aria-expanded")).toBe("true");
    expect(
      await screen.findByText("Tests pass. Now the docs.", {}, { timeout: 5000 }),
    ).toBeTruthy();
  });

  it("names every file, search and page a step was about", () => {
    render(
      <ProjectFolder value="/repo">
        <AgentProgress
          items={[
            tool("1", "Read", { args: { file_path: "/repo/src/checkout/order_summary.ts" } }),
            tool("2", "Grep", { args: { pattern: "TODO", path: "/repo/src" } }),
            tool("3", "WebSearch", { args: { query: "stockfish regression tests" } }),
            tool("4", "Read", { args: { file_path: "/repo/b.ts" } }),
          ]}
        />
      </ProjectFolder>,
    );
    expect(fold(/^Read 2 files, searched the code, searched the web/)).toBeTruthy();
    expect(screen.getAllByRole("listitem").map((row) => row.textContent)).toEqual([
      "Readsrc/checkout/order_summary.ts",
      "SearchedTODO in src",
      "Searchedstockfish regression tests",
      "Readb.ts",
    ]);
  });

  it("shows a long run's latest steps while it works, and the rest when asked", () => {
    const steps = Array.from({ length: 8 }, (_, index) =>
      tool(`${index}`, "Read", { args: { file_path: `/repo/${index}.ts` } }),
    );
    show(steps);
    expect(screen.getAllByRole("listitem")).toHaveLength(5);
    fireEvent.click(fold(/^Read 8 files\+3 more/));
    expect(screen.getAllByRole("listitem")).toHaveLength(8);
  });

  it("leaves a running step out until it ends, as the status line names it", () => {
    show([
      tool("1", "Bash", { args: { command: "ls" } }),
      tool("2", "Bash", { state: "running", args: { command: "sleep 9" } }),
    ]);
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    expect(screen.queryByText("sleep 9")).toBeNull();
  });

  it("shows a turn that ended with its unfinished step failed and why", () => {
    show(
      [
        tool("1", "Bash", {
          args: { command: "npm run build" },
          state: "failed",
          error: "exit 1\nmissing module x",
        }),
        tool("2", "Read", { args: { file_path: "/repo/x.ts" }, state: "running" }),
      ],
      false,
    );
    fireEvent.click(fold(/^Ran npm run build, read x.ts, 2 failed/));
    expect(screen.getByText("Failed running")).toBeTruthy();
    expect(screen.getByText("Failed reading")).toBeTruthy();
    expect(screen.getByText("missing module x")).toBeTruthy();
    expect(screen.getAllByText("This step didn't finish.").length).toBeGreaterThan(0);
  });

  it("folds a command retried after failing into one row saying how often it failed", () => {
    show(
      [
        tool("1", "Bash", { args: { command: "npm i" }, state: "failed", error: "offline" }),
        tool("2", "Bash", { args: { command: "npm i" }, state: "failed", error: "offline" }),
      ],
      false,
    );
    expect(screen.getByText("Failed running")).toBeTruthy();
    expect(screen.getByText("Tried 2×")).toBeTruthy();
  });

  it("counts the lines an edit added and removed, and opens to its diff", () => {
    show([
      tool("1", "Edit", {
        args: { file_path: "/repo/src/workers.rs", old_string: "a\nb", new_string: "a\nc\nd" },
      }),
    ]);
    const row = screen.getByRole("list", { name: "Steps" }).querySelector("li")!;
    expect(row.textContent).toContain("workers.rs");
    expect(row.textContent).toMatch(/\+2/);
    expect(row.textContent).toMatch(/[-−]1/);
  });

  it("opens a command's output", () => {
    show([tool("1", "Bash", { args: { command: "echo hi" }, activity: { output: "hi there" } })]);
    const toggles = screen
      .getAllByRole("button")
      .filter((button) => button.getAttribute("aria-controls"));
    fireEvent.click(toggles.at(-1)!);
    expect(screen.getAllByText(/echo hi/).length).toBeGreaterThan(0);
  });

  it("shows a command by the description it came with", () => {
    show([
      tool("1", "Bash", {
        args: { command: "ls ~/Music", description: "Look for the playlist folder" },
      }),
    ]);
    expect(screen.getAllByText("Look for the playlist folder").length).toBeGreaterThan(0);
  });

  it("folds every run once the turn ends", () => {
    show(
      [
        tool("1", "WebSearch", { args: { query: "aespa" } }),
        tool("2", "WebFetch"),
        tool("3", "WebFetch"),
      ],
      false,
    );
    expect(fold(/^Searched the web, read 2 pages$/).getAttribute("aria-expanded")).toBe("false");
  });

  it("says when the engine's usage limit stopped the turn", () => {
    show(
      [tool("1", "Bash", { state: "failed", error: "You've hit your usage limit. Resets at 5pm" })],
      false,
    );
    expect(document.body.textContent).toMatch(/limit/i);
  });

  it("gives the live output of the step running now to the status line", () => {
    expect(
      runningOutput([tool("1", "Bash", { state: "running", activity: { output: "building…" } })]),
    ).not.toBeNull();
    expect(runningOutput([tool("1", "Bash")])).toBeNull();
    expect(runningOutput(undefined)).toBeNull();
  });
});
