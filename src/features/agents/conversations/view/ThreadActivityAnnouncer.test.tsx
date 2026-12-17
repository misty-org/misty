import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { announcementText, ThreadActivityAnnouncer } from "./ThreadActivityAnnouncer";
import { lastOwnPrompt, visibleActivity, visibleSegments } from "./chat_activity";
import type { TurnSegment } from "@/features/agents/turns/turn_items";
const progress: NonNullable<GlobalAiMessage["progress"]> = [
  { type: "note", text: "Checking" },
  { type: "tool", id: "a", name: "read_file", state: "completed" },
  { type: "tool", id: "b", name: "read_file", state: "failed" },
  { type: "tool", id: "c", name: "read_file", state: "completed", error: "Failed to read" },
  { type: "tool", id: "d", name: "list_files", state: "running", args: { path: "private-path" } },
];
const reply: GlobalAiMessage = {
  id: "reply",
  mode: "ask",
  role: "assistant",
  state: "completed",
  content: "Final reply",
  createdAt: "2026-01-01T00:00:00Z",
};
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it("keeps failures, errors, approvals outside step groups, and all original history", () => {
  expect(visibleActivity(progress, "showAll")).toBe(progress);
  expect(visibleActivity(progress, "hideSuccessful")).toEqual([
    progress[0],
    progress[2],
    progress[3],
    progress[4],
  ]);
  expect(visibleActivity(progress, "hideAll")).toEqual([progress[0], progress[2], progress[3]]);
  expect(visibleActivity(progress, "zen")).toEqual([progress[2], progress[3]]);
  const segments: TurnSegment[] = [
    { kind: "text", key: "1", text: "Early commentary" },
    { kind: "steps", key: "2", steps: progress.filter((item) => item.type === "tool") },
    { kind: "said", key: "3", text: "Steering prompt" },
    { kind: "text", key: "4", text: "Final reply" },
  ];
  const visible = visibleSegments(segments, "zen", true);
  expect(visible.map((item) => item.key)).toEqual(["2", "3", "4"]);
  expect(visible[0].steps).toEqual([progress[2], progress[3]]);
  expect(visibleSegments(segments, "zen", false).map((item) => item.key)).toEqual([
    "1",
    "2",
    "3",
    "4",
  ]);
  expect(visibleSegments(segments, "showAll", true)).toBe(segments);
  expect(segments[1].steps).toHaveLength(4);
});
it("targets only the current person's prompt, excluding other people and automated continuations", () => {
  const own: GlobalAiMessage = {
    ...reply,
    id: "mine",
    role: "user",
    author: { id: "me", name: "Me", mine: true },
  };
  const person: GlobalAiMessage = {
    ...own,
    id: "other",
    author: { id: "other", name: "Other", mine: false },
  };
  expect(lastOwnPrompt([person, reply])).toBeUndefined();
  expect(
    lastOwnPrompt([own, { ...own, id: "system", source: "goal_continuation" }, person, reply]),
  ).toBe("mine");
});
it("does not announce loaded history, hidden activity or tool arguments", () => {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  const view = render(
    <ThreadActivityAnnouncer mode="everything" working={false} messages={[reply]} />,
  );
  const live = view.container.querySelector<HTMLElement>('[aria-live="polite"]')!;
  expect(live.textContent).toBe("");
  const running: GlobalAiMessage = { ...reply, id: "new", state: "streaming", progress };
  view.rerender(<ThreadActivityAnnouncer mode="everything" working messages={[running]} />);
  expect(live.textContent).toBe("");
  vi.spyOn(live, "getClientRects").mockReturnValue({ length: 1 } as DOMRectList);
  view.rerender(
    <ThreadActivityAnnouncer
      mode="messages"
      working={false}
      messages={[{ ...reply, id: "new" }]}
    />,
  );
  expect(live.textContent).toContain("Final reply");
  view.rerender(
    <ThreadActivityAnnouncer mode="everything" working messages={[{ ...running, id: "next" }]} />,
  );
  expect(live.textContent).toContain("list_files");
  expect(live.textContent).not.toContain("private-path");
  view.rerender(
    <ThreadActivityAnnouncer mode="status" working={false} messages={[{ ...reply, id: "next" }]} />,
  );
  expect(live.textContent).toBe("Reply complete.");
  view.rerender(
    <ThreadActivityAnnouncer mode="status" working awaitingApproval messages={[running]} />,
  );
  expect(live.textContent).toBe("Needs approval.");
  expect(announcementText("Test 👨‍👩‍👧‍👧", 6)).toBe("Test ");
});
