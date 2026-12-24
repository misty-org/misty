import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TerminalAgentPane } from "./TerminalAgentPane";

const f = vi.hoisted(() => ({ paste: vi.fn(), show: vi.fn(), notify: vi.fn() }));
vi.mock("@/features/agents", () => ({ pasteIntoTerminal: f.paste }));
vi.mock("./agent_terminal", () => ({ showAgentTerminal: f.show }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: f.notify }));

beforeEach(() => vi.clearAllMocks());
afterEach(cleanup);

function show(prompt?: string) {
  const onDone = vi.fn();
  render(<TerminalAgentPane name="Qwen Code" target="t" prompt={prompt} onDone={onDone} />);
  return onDone;
}

it("points to the agent's terminal", () => {
  show();
  fireEvent.click(screen.getByRole("button", { name: "Open terminal" }));
  expect(f.show).toHaveBeenCalledOnce();
  expect(screen.queryByRole("button", { name: "Paste" })).toBeNull();
});

it("keeps the first message until the agent takes it", () => {
  const onDone = show("Fix the tests");
  const paste = () => fireEvent.click(screen.getByRole("button", { name: "Paste" }));
  f.paste.mockReturnValueOnce(false);
  paste();
  expect(onDone).not.toHaveBeenCalled();
  expect(f.notify).toHaveBeenCalledOnce();
  f.paste.mockReturnValueOnce(true);
  paste();
  expect(f.paste).toHaveBeenLastCalledWith("t", "Fix the tests");
  expect(onDone).toHaveBeenCalledOnce();
});
