import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { NoticeViewport } from "@misty-ui/desktop";
import { replyDetails } from "@misty/agent-kit/conversation/replyDetails";
import { AgentMessageFrame, type AgentMessageToolProps } from "./AgentMessageActions";

const reply = (extra: Record<string, unknown> = {}) =>
  ({
    id: "m1",
    role: "assistant",
    content: "Done",
    invocationId: "r1",
    state: "completed",
    ...extra,
  }) as never;

function view(props: Partial<AgentMessageToolProps> & { live?: boolean } = {}) {
  const onRetry = vi.fn();
  render(
    <>
      <AgentMessageFrame
        conversationId="c1"
        engine="claude"
        message={reply()}
        text="**Done** with `code`"
        working={false}
        onRetry={onRetry}
        {...props}
        render={(bar, active) => (
          <div data-message-id="m1" data-active={String(active)}>
            message body{bar}
          </div>
        )}
      />
      <NoticeViewport />
    </>,
  );
  return { onRetry };
}

const openMenu = () => fireEvent.contextMenu(screen.getByText("message body"));
const pick = async (name: RegExp | string) =>
  fireEvent.click(await screen.findByRole("menuitem", { name }));

beforeEach(() => {
  Object.assign(navigator, { clipboard: { writeText: vi.fn().mockResolvedValue(undefined) } });
});
afterEach(cleanup);

describe("AgentMessageFrame", () => {
  it("shows no tools while the reply is still coming", () => {
    view({ message: reply({ state: "streaming" }) });
    expect(screen.getByText("message body")).toBeTruthy();
    expect(screen.queryAllByRole("button")).toHaveLength(0);
  });

  it("copies a prompt link with only the user text", async () => {
    view({ message: reply({ role: "user" }), text: "two + three" });
    openMenu();
    await pick("Copy prompt link");
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith(
      "misty://new?prompt=two%20%2B%20three",
    );
  });

  it("offers a person's message to reply to, edit and ask again", async () => {
    const onReply = vi.fn();
    const onEdit = vi.fn();
    const { onRetry } = view({
      message: { id: "m1", role: "user", content: "hi", state: "completed" } as never,
      text: "hi",
      onReply,
      onEdit,
      resendable: true,
    });
    fireEvent.click(screen.getByRole("button", { name: "Edit and send again" }));
    expect(onEdit).toHaveBeenCalledWith("hi");
    openMenu();
    await pick("Reply");
    expect(onReply).toHaveBeenCalledWith("hi", true);
    openMenu();
    await pick("Ask again");
    expect(onRetry).toHaveBeenCalledWith("hi");
  });

  it("leaves trying again to the failure's own button", () => {
    view({ message: reply({ state: "failed", retryable: true }) });
    expect(screen.getByRole("button", { name: "Copy text" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  });

  it("has no ⋯ when its buttons are every tool", () => {
    view();
    expect(screen.queryByRole("button", { name: "More" })).toBeNull();
  });

  it("offers a reply to answer, take to a new thread, ask again and scroll to its start", async () => {
    const onReply = vi.fn();
    const onNewThread = vi.fn();
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    const { onRetry } = view({ onReply, onNewThread, retryPrompt: "do it" });
    fireEvent.click(screen.getByRole("button", { name: "Reply" }));
    expect(onReply).toHaveBeenCalledWith("**Done** with `code`", false);
    fireEvent.click(screen.getByRole("button", { name: "New thread from this" }));
    expect(onNewThread).toHaveBeenCalledWith("**Done** with `code`");
    fireEvent.click(screen.getByRole("button", { name: "Scroll to its start" }));
    expect(scroll).toHaveBeenCalled();
    openMenu();
    await pick("Ask again");
    expect(onRetry).toHaveBeenCalledWith("do it");
  });

  it("offers an empty message nothing", () => {
    view({ text: "", message: reply({ invocationId: undefined }) });
    expect(screen.queryAllByRole("button")).toHaveLength(0);
  });
});

describe("replyDetails", () => {
  it("says when, how long, the tokens and the cost", () => {
    expect(
      replyDetails(
        {
          durationMs: 65000,
          usage: { input: 1200, output: 300, reasoning: 50, cacheRead: 900, costUsd: 0.02 },
        } as never,
        "Today",
      ),
    ).toMatch(/^Today, worked for .+, 1\.2k in, 300 out, 50 reasoning, 900 cached, \$0\.02$/);
    expect(replyDetails({} as never, "Now")).toBe("Now");
  });
});
