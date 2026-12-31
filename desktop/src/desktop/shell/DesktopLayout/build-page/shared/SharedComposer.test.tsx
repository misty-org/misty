import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createRef } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";
import { SharedComposer } from "./SharedComposer";
import { testMember, testTurn } from "./shared.testFixtures";
import type { Sent } from "./useSharedChat";

vi.mock("@/features/agents/composerControls", async (original) => ({
  ...(await original<object>()),
  ComposerUsage: () => null,
}));

afterEach(cleanup);

let chats = 0;
function show(more: Partial<Parameters<typeof SharedComposer>[0]> = {}) {
  const calls = {
    onSend: vi.fn(async (): Promise<Sent> => "sent"),
    onNotReady: vi.fn(),
  };
  render(
    <TooltipProvider>
      <SharedComposer
        scope="scope"
        target={`chat-${++chats}`}
        textareaRef={createRef()}
        agentName="Claude Code"
        engine="claude"
        me={testMember()}
        deviceId="mac"
        queue={[]}
        {...calls}
        {...more}
      />
    </TooltipProvider>,
  );
  return calls;
}
const box = () => screen.getByRole<HTMLTextAreaElement>("textbox");
const send = (words: string) => {
  fireEvent.change(box(), { target: { value: words } });
  fireEvent.keyDown(box(), { key: "Enter" });
};

it("sends what was typed and empties the box", async () => {
  const { onSend } = show();
  send("  Fix the header  ");
  await waitFor(() => expect(onSend).toHaveBeenCalledWith("Fix the header"));
  expect(box().value).toBe("");
});

it("gives the words back when they didn't go out, and opens the steps that are left", async () => {
  const onSend = vi.fn(async (): Promise<Sent> => "not_ready");
  const { onNotReady } = show({ onSend });
  send("Fix the header");
  await waitFor(() => expect(onNotReady).toHaveBeenCalled());
  expect(box().value).toBe("Fix the header");
});

it("says that it queues while someone's turn runs", () => {
  show({ queue: [testTurn("t", { state: "running", user_id: "bo" })] });
  expect(box().placeholder).toMatch(/^Queue a message/);
});

it("warns that messages are skipped while this person's own computer is off", () => {
  show({ me: testMember({ device_id: "tower", device_name: "Tower", online: false }) });
  expect(screen.getByText(/Your Tower is offline, so your messages are skipped/)).toBeTruthy();
});
