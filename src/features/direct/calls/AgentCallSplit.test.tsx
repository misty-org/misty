import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const transcript = vi.hoisted(() => ({ inCall: false, shown: false }));
vi.mock("./agent_call_store", () => ({
  useAgentCallTranscript: () => ({ ...transcript, toggle: vi.fn() }),
}));
vi.mock("./CallView", () => ({ CallStageView: () => <p>call stage</p> }));

import { AgentCallSplit } from "./AgentCallSplit";

afterEach(() => {
  cleanup();
  transcript.inCall = false;
  transcript.shown = false;
});

it("shows only the chat when its agent isn't in a call", () => {
  render(
    <AgentCallSplit conversationId="c1">
      <p>chat</p>
    </AgentCallSplit>,
  );
  expect(screen.getByText("chat")).toBeTruthy();
  expect(screen.queryByText("call stage")).toBeNull();
});

it("shows only the call while the transcript is hidden", () => {
  transcript.inCall = true;
  render(
    <AgentCallSplit conversationId="c1">
      <p>chat</p>
    </AgentCallSplit>,
  );
  expect(screen.getByText("call stage")).toBeTruthy();
  expect(screen.queryByText("chat")).toBeNull();
});

it("shows the call over the chat while the transcript is shown", () => {
  transcript.inCall = true;
  transcript.shown = true;
  render(
    <AgentCallSplit conversationId="c1">
      <p>chat</p>
    </AgentCallSplit>,
  );
  expect(screen.getByText("call stage")).toBeTruthy();
  expect(screen.getByText("chat")).toBeTruthy();
});
