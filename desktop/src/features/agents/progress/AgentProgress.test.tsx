import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { AgentProgress, runningOutput } from "./AgentProgress";
import type { AiProgressItem } from "@misty/work/runs/invocation_types";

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

  it("folds each run of steps behind one line saying what it did, the run being worked on open", async () => {
    show([
      tool("1", "Bash", { args: { command: "npm test" } }),
      { type: "note", text: "Tests pass. Now the docs." } as AiProgressItem,
      tool("2", "Bash", { args: { command: "ls" } }),
      tool("3", "Bash", { args: { command: "pwd" } }),
    ]);
    expect(fold(/^Ran a command/)).toBeTruthy();
    expect(fold(/^Ran 2 commands/).getAttribute("aria-expanded")).toBe("true");
    expect(
      await screen.findByText("Tests pass. Now the docs.", {}, { timeout: 5000 }),
    ).toBeTruthy();
    const steps = screen.getAllByRole("list", { name: "Steps", hidden: true });
    expect(fold(/^Ran a command/).getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(fold(/^Ran a command/));
    expect(fold(/^Ran a command/).getAttribute("aria-expanded")).toBe("true");
    // In its row, and again in what the row opens to.
    expect(within(steps[0]!).getAllByText(/npm test/)).toHaveLength(2);
  });

  it("gathers a run of reads and searches into one Explored row", () => {
    show([
      tool("1", "Read", { args: { file_path: "/repo/a.ts" } }),
      tool("2", "Read", { args: { file_path: "/repo/b.ts" } }),
      tool("3", "Grep", { args: { pattern: "TODO" } }),
    ]);
    expect(fold(/^Read 2 files, searched the code/)).toBeTruthy();
    expect(screen.getByText("Explored")).toBeTruthy();
    expect(screen.getByText("2 files, 1 search")).toBeTruthy();
  });

  it("leaves a running step out until it ends, as the status line names it", () => {
    show([
      tool("1", "Bash", { args: { command: "ls" } }),
      tool("2", "Bash", { state: "running", args: { command: "sleep 9" } }),
    ]);
    expect(fold(/^Ran a command$/)).toBeTruthy();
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
    fireEvent.click(fold(/^Ran a command, read a file, 2 failed/));
    expect(screen.getAllByText("Failed").length).toBe(2);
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
    fireEvent.click(fold(/^Ran a command, 1 failed/));
    expect(screen.getByText("Failed 2×")).toBeTruthy();
  });

  it("counts the lines an edit added and removed, and opens to its diff", () => {
    show([
      tool("1", "Edit", {
        args: { file_path: "/repo/src/workers.rs", old_string: "a\nb", new_string: "a\nc\nd" },
      }),
    ]);
    expect(fold(/^Edited a file/).getAttribute("aria-expanded")).toBe("true");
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
