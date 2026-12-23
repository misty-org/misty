import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { ChatPanelScope } from "./ChatPanelScope";
import { useScopedChatPanel } from "./chat_side_panel_store";
import { ChatThreadHeader } from "./components/ChatThreadColumn";

afterEach(cleanup);

function Surface({ name }: { name: string }) {
  const panel = useScopedChatPanel((state) => state);
  return (
    <section aria-label={name}>
      <button onClick={() => panel.openThread(name)}>Open thread</button>
      <button onClick={panel.openPinned}>Open pins</button>
      {panel.threadRootId && <ChatThreadHeader channelName={panel.threadRootId} />}
      {panel.pinnedOpen && <p>Pinned</p>}
    </section>
  );
}

function panes(dockId: string) {
  return (
    <>
      <ChatPanelScope spaceId="space" conversationId="main">
        <Surface name="full" />
      </ChatPanelScope>
      <ChatPanelScope spaceId="space" conversationId={dockId}>
        <Surface name="dock" />
      </ChatPanelScope>
    </>
  );
}

it("keeps full chat and Workbench dock threads independent, even in one channel", () => {
  const { rerender } = render(panes("main"));
  const full = within(screen.getByRole("region", { name: "full" }));
  const dock = within(screen.getByRole("region", { name: "dock" }));
  fireEvent.click(full.getByText("Open thread"));
  fireEvent.click(dock.getByText("Open thread"));
  fireEvent.click(dock.getByRole("button", { name: "Close thread" }));
  expect(full.getByRole("button", { name: "Close thread" })).toBeTruthy();
  expect(dock.queryByRole("button", { name: "Close thread" })).toBeNull();
  fireEvent.click(dock.getByText("Open pins"));
  expect(dock.getByText("Pinned")).toBeTruthy();
  expect(full.queryByText("Pinned")).toBeNull();
  rerender(panes("other"));
  expect(screen.queryByText("Pinned")).toBeNull();
  expect(full.getByRole("button", { name: "Close thread" })).toBeTruthy();
});
