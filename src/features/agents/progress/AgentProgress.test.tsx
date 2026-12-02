import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { AgentProgress, runningOutput } from "./AgentProgress";
import type { AiProgressItem } from "@/features/agents/runs/invocations/invocation_types";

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

  it("folds each run of steps behind one line naming how many it took, with notes between", async () => {
    show([
      tool("1", "Bash", { args: { command: "npm test" } }),
      { type: "note", text: "Tests pass. Now the docs." } as AiProgressItem,
      tool("2", "Bash", { args: { command: "ls" } }),
      tool("3", "Bash", { args: { command: "pwd" } }),
    ]);
    expect(fold(/^1 step/)).toBeTruthy();
    expect(fold(/^2 steps/)).toBeTruthy();
    expect(
      await screen.findByText("Tests pass. Now the docs.", {}, { timeout: 5000 }),
    ).toBeTruthy();
    const steps = screen.getAllByRole("list", { name: "Steps", hidden: true });
    expect(fold(/^1 step/).getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(fold(/^1 step/));
    expect(fold(/^1 step/).getAttribute("aria-expanded")).toBe("true");
    expect(within(steps[0]!).getByText(/npm test/)).toBeTruthy();
  });

  it("gathers a run of reads and searches into one Explored row", () => {
    show([
      tool("1", "Read", { args: { file_path: "/repo/a.ts" } }),
      tool("2", "Read", { args: { file_path: "/repo/b.ts" } }),
      tool("3", "Grep", { args: { pattern: "TODO" } }),
    ]);
    fireEvent.click(fold(/^3 steps/));
    expect(screen.getByText("Explored")).toBeTruthy();
    expect(screen.getByText("2 files, 1 search")).toBeTruthy();
  });

  it("leaves a running step out until it ends, as the status line names it", () => {
    show([
      tool("1", "Bash", { args: { command: "ls" } }),
      tool("2", "Bash", { state: "running", args: { command: "sleep 9" } }),
    ]);
    expect(fold(/^1 step/)).toBeTruthy();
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
    fireEvent.click(fold(/^2 steps/));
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
    fireEvent.click(fold(/^1 step/));
    expect(screen.getByText("Failed 2×")).toBeTruthy();
  });

  it("counts the lines an edit added and removed, and opens to its diff", () => {
    show([
      tool("1", "Edit", {
        args: { file_path: "/repo/src/workers.rs", old_string: "a\nb", new_string: "a\nc\nd" },
      }),
    ]);
    fireEvent.click(fold(/^1 step/));
    const row = screen.getByRole("list", { name: "Steps" }).querySelector("li")!;
    expect(row.textContent).toContain("workers.rs");
    expect(row.textContent).toMatch(/\+2/);
    expect(row.textContent).toMatch(/[-−]1/);
  });

  it("opens a command's output", () => {
    show([tool("1", "Bash", { args: { command: "echo hi" }, activity: { output: "hi there" } })]);
    fireEvent.click(fold(/^1 step/));
    const toggles = screen
      .getAllByRole("button")
      .filter((button) => button.getAttribute("aria-controls"));
    fireEvent.click(toggles.at(-1)!);
    expect(screen.getAllByText(/echo hi/).length).toBeGreaterThan(0);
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
