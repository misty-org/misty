import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";

const native = vi.hoisted(() => ({
  steps: {} as Record<string, unknown>,
  calls: [] as Array<[string, Record<string, unknown>]>,
}));

vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => true,
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ label: "main", listen: async () => () => undefined }),
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    native.calls.push([command, args]);
    if (command === "agent_run_steps") {
      const steps = native.steps[args.runId as string];
      if (steps instanceof Error) throw steps;
      return steps ?? [];
    }
    if (command === "agent_run_step_picture") return `asset://${args.picture}`;
    return undefined;
  }),
}));

import { RunSteps } from "./RunSteps";
import { forgetStepPictures, useRunSteps } from "./use_run_steps";
import { publishLocalRunEvent } from "@/features/agents/runs/local-run/local_run_events";
import { clearCachedResources } from "@/api/cache/cached_resource";
import type { RunStep } from "./activity_api";

let seq = 0;
const step = (tool: string, more: Partial<RunStep> = {}): RunStep => ({
  seq: (seq += 1),
  at: 1_000 * seq,
  tool,
  target: "",
  title: "",
  state: "completed",
  durationMs: 10,
  nested: false,
  picture: "",
  ...more,
});

function show(steps: RunStep[], extra: Partial<Parameters<typeof RunSteps>[0]> = {}) {
  return render(
    <TooltipProvider>
      <RunSteps runId="run1" steps={steps} startedAt={0} folder="/repo" {...extra} />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  Element.prototype.scrollIntoView ??= () => undefined;
  seq = 0;
  native.steps = {};
  native.calls.length = 0;
  clearCachedResources();
  forgetStepPictures();
});

afterEach(() => {
  vi.useRealTimers();
  cleanup();
});

const picture = () => document.querySelector("img")?.getAttribute("src");

describe("a run's steps", () => {
  it("lists each step in a sentence with when it happened", () => {
    show([
      step("Read", { target: "/repo/src/app.ts", at: 65_000 }),
      step("Bash", { state: "failed" }),
    ]);
    const rows = screen.getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(rows[0]!.textContent).toContain("src/app.ts");
    expect(rows[0]!.textContent).toContain("1:05");
    expect(rows[1]!.textContent).toContain("which didn't work");
  });

  it("says when there are no steps yet", () => {
    show([]);
    expect(screen.getByText("No steps yet.")).toBeTruthy();
  });

  it("keeps behind-the-scenes steps out of the way until asked for", () => {
    show([step("Read", { target: "/repo/a.ts" }), step("misty_wait")]);
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    expect(screen.getByText("1 behind-the-scenes step")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Show them" }));
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
    fireEvent.click(screen.getByRole("button", { name: "Hide them" }));
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
  });

  it("shows the picture of the step picked, and plays the pictures back", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    const steps = [
      step("mcp__misty__browser_navigate", { target: "https://a.example", picture: "p1.png" }),
      step("mcp__misty__browser_click", { target: "Sign in", picture: "p2.png" }),
    ];
    show(steps, { pictures: true });
    await waitFor(() => expect(picture()).toBe("asset://p2.png"));
    expect(screen.getByText("2 of 2")).toBeTruthy();

    fireEvent.click(screen.getAllByRole("button")[1]!);
    await waitFor(() => expect(picture()).toBe("asset://p1.png"));
    expect(screen.getByText("1 of 2")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Play back" }));
    expect(screen.getByRole("button", { name: "Pause" })).toBeTruthy();
    act(() => vi.advanceTimersByTime(1200));
    await waitFor(() => expect(screen.getByText("2 of 2")).toBeTruthy());
    act(() => vi.advanceTimersByTime(1200));
    expect(screen.getByRole("button", { name: "Play back" })).toBeTruthy();
  });

  it("opens a browser step in the browser log", () => {
    const onOpenBrowserLog = vi.fn();
    show(
      [step("mcp__misty__browser_navigate", { target: "https://a.example", callId: "call-7" })],
      { onOpenBrowserLog },
    );
    fireEvent.click(screen.getByRole("button", { name: "Open in browser log" }));
    expect(onOpenBrowserLog).toHaveBeenCalledWith("call-7");
  });
});

describe("reading runs' steps", () => {
  it("reads each run's steps, keeping the last good read when one fails", async () => {
    native.steps = { a: [step("Read")], b: new Error("gone") };
    const { result } = renderHook(() => useRunSteps(["a", "b"]));
    await waitFor(() => expect(result.current).not.toBeNull());
    expect(result.current!.a).toHaveLength(1);
    expect(result.current!.b).toEqual([]);
  });

  it("reads them again shortly after a step of a watched run changes", async () => {
    native.steps = { a: [step("Read")] };
    const { result } = renderHook(() => useRunSteps(["a"]));
    await waitFor(() => expect(result.current?.a).toHaveLength(1));
    native.steps = { a: [step("Read"), step("Bash")] };
    publishLocalRunEvent("other", { id: "x", type: "tool.completed" } as AiInvocationEvent);
    publishLocalRunEvent("a", { id: "y", type: "assistant.status" } as AiInvocationEvent);
    publishLocalRunEvent("a", { id: "z", type: "tool.completed" } as AiInvocationEvent);
    await waitFor(() => expect(result.current?.a).toHaveLength(2), { timeout: 2000 });
  });
});
