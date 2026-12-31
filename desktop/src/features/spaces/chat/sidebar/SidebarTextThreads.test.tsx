import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";
import { APIRequestError } from "@/api/client/errors";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceThread } from "@/features/spaces/api/dto/entities";
import { SidebarTextThreads } from "./SidebarTextThreads";
import { useSpaceThreads } from "./useSpaceThreads";

vi.mock("@/features/spaces/api/api", () => ({ spacesAPI: { threads: vi.fn() } }));
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});
function thread(index: number, space = "space"): SpaceThread {
  const date = new Date(2026, 1, index).toISOString();
  return {
    root: {
      id: String(index),
      space_id: space,
      conversation_id: "chat",
      seq: index,
      sender_user_id: "me",
      sender_name: "Me",
      sender_kind: "person",
      content: [{ type: "text", text: "Topic " + index }],
      created_at: date,
    },
    last_reply_at: date,
    reply_count: 1,
    unread_count: 1,
  };
}

it("keeps a deep selected thread visible and counts unread items outside the five-row preview", () => {
  const onOpenThread = vi.fn();
  render(
    <TooltipProvider>
      <SidebarTextThreads
        threads={Array.from({ length: 8 }, (_, i) => thread(i + 1))}
        conversationId="chat"
        onOpenThread={onOpenThread}
        openThread="1"
      />
    </TooltipProvider>,
  );
  expect(screen.getByText("Topic 1").closest("button")?.getAttribute("aria-current")).toBe("page");
  expect(screen.getByLabelText("3 unread in hidden threads")).toBeTruthy();
  expect(screen.queryByText("Topic 4")).toBeNull();
  fireEvent.click(screen.getByText("Show all"));
  fireEvent.click(screen.getByText("Topic 4"));
  expect(onOpenThread.mock.calls[0]?.[0]).toBe("4");
});

it("does not leak thread previews to another Space or restore them after access is lost", async () => {
  const load = vi.mocked(spacesAPI.threads);
  let finish!: () => void;
  load
    .mockResolvedValueOnce({ threads: [thread(1), thread(2, "other")] })
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = () => resolve({ threads: [thread(3)] });
        }),
    )
    .mockRejectedValueOnce(new APIRequestError("denied", 403))
    .mockResolvedValueOnce({ threads: [thread(4, "other")] });
  const view = renderHook((space: string) => useSpaceThreads(space), { initialProps: "space" });
  await waitFor(() => expect(view.result.current).toEqual([thread(1)]));
  await act(async () => {
    window.dispatchEvent(new Event("misty:space-message-event"));
    window.dispatchEvent(new Event("misty:space-message-event"));
  });
  await act(async () => finish());
  expect(view.result.current).toEqual([]);
  view.rerender("other");
  expect(view.result.current).toEqual([]);
  await waitFor(() => expect(view.result.current).toEqual([thread(4, "other")]));
});
