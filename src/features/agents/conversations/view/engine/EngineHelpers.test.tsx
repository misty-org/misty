import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { EngineHelpers, helpersForRun, helperTarget, mistyHelper } from "./EngineHelpers";
import type { TurnHelper } from "@/features/agents/turns/turn_items";

const native: TurnHelper = {
  id: "native",
  kind: "agent",
  title: "Review",
  state: "working",
  steps: [{ id: "s", name: "Read", state: "running" }],
  told: false,
};
const delegated = {
  invocationId: "child",
  goal: "Implement",
  state: "running",
  engine: "codex",
  model: "gpt-5.4",
};

afterEach(cleanup);
it("preserves provider step counts alongside the delegated engine and model", () => {
  const helpers = helpersForRun([native], [delegated]);
  const onOpen = vi.fn();
  render(<EngineHelpers helpers={helpers} onOpen={onOpen} />);
  expect(screen.getByRole("button", { name: /Review.*1 step/ })).toBeTruthy();
  const child = screen.getByRole("button", { name: /Implement.*Codex \/ gpt-5.4/ });
  fireEvent.click(child);
  expect(onOpen).toHaveBeenCalledWith(expect.objectContaining({ id: "child", delegated: true }));
  fireEvent.click(child, { ctrlKey: true, metaKey: true });
  expect(onOpen).toHaveBeenLastCalledWith(helpers[1], true);
  expect(fireEvent.keyDown(child, { key: "Enter", ctrlKey: true, metaKey: true })).toBe(false);
  expect(fireEvent.mouseDown(child, { button: 1 })).toBe(false);
  fireEvent(child, new MouseEvent("auxclick", { button: 1, bubbles: true, cancelable: true }));
  expect(onOpen.mock.calls.slice(2)).toEqual([
    [helpers[1], true],
    [helpers[1], true],
  ]);
});

it("preserves the current target after completion and does not infer an absent engine", () => {
  const child = mistyHelper({ ...delegated, engine: "agy", model: "gemini", state: "completed" });
  expect(child.state).toBe("done");
  expect(helperTarget(child)).toBe("Antigravity / gemini");
  expect(helperTarget({ ...child, engine: undefined })).toBe("gemini");
  expect(helperTarget({ ...child, engine: "claude", model: undefined })).toBe("Claude Code");
  expect(helperTarget(native)).toBe("");
});

it("never turns a matching native helper into a stoppable delegated run", () => {
  const helpers = helpersForRun([native], [{ ...delegated, invocationId: "native" }]);
  expect(helpers).toEqual([native]);
});
