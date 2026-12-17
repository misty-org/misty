import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { HubTaskList } from "./HubTaskList";
import type { SpaceHubMessage } from "./hub_api";

const stop = vi.hoisted(() => vi.fn());
vi.mock("@/features/agents", () => ({
  stopCoreTask: stop,
  useHostedRunsStore: (read: (state: { runs: object }) => unknown) => read({ runs: {} }),
}));
vi.mock("@/features/account/core", () => ({
  useUserStore: (read: (state: object) => unknown) => read({ me: { id: "me", username: "Alex" } }),
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: vi.fn() }));
vi.mock("./hub_api", () => ({ hubAPI: {} }));

afterEach(cleanup);
function message(requestedByUserId: string): SpaceHubMessage {
  return {
    id: "hub-message",
    role: "assistant",
    content: "Started",
    space_id: "space",
    created_at: "",
    meta: {
      tasks: [
        {
          requestedByUserId,
          requestedBy: "Alex",
          channelId: "channel",
          threadId: "thread",
          taskId: "task",
          status: "started",
        },
      ],
    },
  };
}
it("does not grant Stop by matching a display name and routes owned tasks through prompt verification", () => {
  const view = render(<HubTaskList spaceId="space" messages={[message("other")]} />);
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  view.rerender(<HubTaskList spaceId="space" messages={[message("me")]} />);
  fireEvent.click(screen.getByRole("button", { name: "Stop" }));
  expect(stop).toHaveBeenCalledExactlyOnceWith(
    { spaceId: "space", channelId: "channel", threadId: "thread" },
    "task",
    "me",
  );
});
