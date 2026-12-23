import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { WorkbenchRequest } from "./WorkbenchRequest";

const model = vi.hoisted(() => ({
  request: {
    id: "private",
    spaceId: "design",
    conversationId: "launch",
    threadId: "",
    channelName: "#launch",
    agent: { agent_id: "scout-1", agent_name: "Scout", kind: "bot" },
    text: "@Scout summarize the change",
    prompt: "Summarize the change",
    result: "A reviewable draft",
    status: "review" as "draft" | "running" | "review",
  },
  channel: { id: "launch", space_id: "design", kind: "text", readable: true },
  owner: true,
  writable: true,
  setText: vi.fn(),
  draft: vi.fn(),
  navigate: vi.fn(),
  openBot: vi.fn(),
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: model.navigate }));
vi.mock("./composer/use_space_chat_draft", () => ({ useSpaceChatDraft: model.draft }));
vi.mock("./hooks/use_space_chat_access", () => ({
  useSpaceChatAccess: () => ({ canWriteMessages: model.writable }),
}));
vi.mock("./space_conversations_resource", () => ({
  useSpaceConversationList: () => ({ data: [model.channel] }),
}));
vi.mock("./mention_runs", () => ({
  usePrivateRequests: (select: (state: unknown) => unknown) =>
    select({ entries: { private: model.request } }),
  currentOwner: () => model.owner,
  openRequestedBot: model.openBot,
}));

beforeEach(() => {
  model.writable = true;
  model.owner = true;
  model.request.threadId = "";
  model.request.status = "review";
  model.request.agent = { agent_id: "scout-1", agent_name: "Scout", kind: "bot" };
  Object.assign(model.channel, {
    readable: true,
    kind: "text",
    left_at: "",
    space_id: "design",
  });
  model.draft.mockReturnValue({ text: model.request.text, setText: model.setText });
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

it.each(["", "thread-1"])(
  "puts only a reviewed reply back in the original composer %s",
  (threadId) => {
    model.request.threadId = threadId;
    render(<WorkbenchRequest id="private" spaceId="design" />);
    expect(model.draft).toHaveBeenCalledWith("design", threadId ? "thread:thread-1" : "launch");
    expect(model.setText).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Send" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Use draft in chat" }));
    expect(model.setText).toHaveBeenCalledWith("A reviewable draft");
    expect(model.navigate).toHaveBeenCalledWith(
      "/spaces/design/social/misty?conversation=launch" + (threadId ? "&thread=thread-1" : ""),
    );
  },
);

it.each([{ readable: false }, { space_id: "other" }, { left_at: "2026-12-15" }, { kind: "voice" }])(
  "does not write back into an unavailable destination %s",
  (change) => {
    Object.assign(model.channel, change);
    render(<WorkbenchRequest id="private" spaceId="design" />);
    fireEvent.click(screen.getByRole("button", { name: "Use draft in chat" }));
    expect(model.setText).not.toHaveBeenCalled();
    expect(model.navigate).not.toHaveBeenCalled();
  },
);

it("does not overwrite a newer human draft", () => {
  model.draft.mockReturnValue({ text: "Wait, this changed", setText: model.setText });
  render(<WorkbenchRequest id="private" spaceId="design" />);
  expect(screen.getByText(/A newer draft/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Use draft in chat" }));
  expect(model.setText).not.toHaveBeenCalled();
});

it("checks ownership again at click time", () => {
  render(<WorkbenchRequest id="private" spaceId="design" />);
  model.owner = false;
  fireEvent.click(screen.getByRole("button", { name: "Use draft in chat" }));
  expect(model.setText).not.toHaveBeenCalled();
  expect(model.navigate).not.toHaveBeenCalled();
});

it("hands a draft request to the Bot only on confirmation", () => {
  model.request.status = "draft";
  render(<WorkbenchRequest id="private" spaceId="design" />);
  expect(model.openBot).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: /Run|Ask|Continue/i }));
  expect(model.openBot).toHaveBeenCalledWith(model.request);
});
