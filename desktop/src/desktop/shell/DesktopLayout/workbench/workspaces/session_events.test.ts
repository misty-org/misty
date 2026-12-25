import { beforeEach, expect, it, vi } from "vitest";
import type { AiInvocationEvent } from "@/features/agents/transcript";
import { handleInvocationEvent } from "./session_events";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";

vi.mock("@/features/sessions", () => ({
  useSessionRegistry: { getState: () => ({ updateStatus: vi.fn() }) },
}));

const thought = (id: string, text: string, status: string) =>
  ({ type: "item_upserted", data: { type: "reasoning", id, text, status } }) as never;
const chunk = (itemId: string, text: string) =>
  ({ type: "item_delta", data: { itemId, field: "reasoning", chunk: text } }) as never;

beforeEach(() => useWorkspaceStructuredSessionStore.getState().resetAll());

it("keeps a thought once when it is streamed and then reported whole", () => {
  useWorkspaceStructuredSessionStore
    .getState()
    .startRun("chat", { id: "run", prompt: "Fix it", session_id: "chat" } as never);
  const report = (output: never) =>
    handleInvocationEvent(
      "chat",
      "run",
      { id: "1", type: "engine.items", output } as AiInvocationEvent,
      "me",
    );
  report(chunk("a", "Look at "));
  report(chunk("a", "the cart."));
  report(thought("a", "Look at the cart.", "completed"));
  report(thought("a", "Look at the cart.", "completed"));
  report(thought("b", "Then checkout.", "completed"));
  const events = useWorkspaceStructuredSessionStore.getState().sessions.chat!.runs[0]!.events;
  expect(
    events.filter((event) => event.kind === "reasoning_delta").map((event) => event.payload.delta),
  ).toEqual(["Look at ", "the cart.", "Then checkout."]);
});
