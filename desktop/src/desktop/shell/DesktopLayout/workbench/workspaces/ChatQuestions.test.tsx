import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const view = vi.hoisted(() => ({ shown: true }));
vi.mock("@/features/app-windows", () => ({ useWorkspaceViewShown: () => view.shown }));
vi.mock("@/desktop/shell/DesktopLayout/bots/bot_chats", () => ({
  refreshWaiting: async () => undefined,
  useBotChats: (pick: (state: { waiting: never[] }) => unknown) => pick({ waiting: [] }),
}));
vi.mock("@/features/agents", async () => {
  const { create } = await import("zustand");
  return {
    OwnerQuestion: () => null,
    useActionQuestions: create(() => ({ openChat: "" })),
    useOpenQuestions: (questions: unknown[]) => questions,
  };
});

const { useActionQuestions } = await import("@/features/agents");
const { ChatQuestions } = await import("./ChatQuestions");
const openChat = () => useActionQuestions.getState().openChat;

beforeEach(() => {
  view.shown = true;
  useActionQuestions.setState({ openChat: "" });
});
afterEach(cleanup);

it("leaves a chat's questions to the panel over the window while Work is behind another page", () => {
  const chat = <ChatQuestions conversationId="chat1" name="Claude" />;
  const { rerender, unmount } = render(chat);
  expect(openChat()).toBe("chat1");

  view.shown = false;
  rerender(<ChatQuestions conversationId="chat1" name="Claude" />);
  expect(openChat()).toBe("");

  view.shown = true;
  rerender(<ChatQuestions conversationId="chat1" name="Claude" />);
  expect(openChat()).toBe("chat1");
  unmount();
  expect(openChat()).toBe("");
});

it("closes only its own chat", () => {
  const { unmount } = render(<ChatQuestions conversationId="chat1" name="Claude" />);
  act(() => useActionQuestions.setState({ openChat: "chat2" }));
  unmount();
  expect(openChat()).toBe("chat2");
});
