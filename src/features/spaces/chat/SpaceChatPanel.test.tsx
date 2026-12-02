import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { SpaceChatPanel } from "./SpaceChatPanel";
import type * as UseOpenSpaceChatModule from "./use_open_space_chat";

const conversations = vi.hoisted(() => ({
  value: { conversations: [] as SpaceConversation[], loading: false, error: undefined as unknown },
}));
const openFullChat = vi.hoisted(() => vi.fn());

vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("./sidebar/use_space_conversations", () => ({
  useSpaceConversations: () => conversations.value,
}));
vi.mock("./use_open_space_chat", async (importOriginal) => ({
  ...(await importOriginal<typeof UseOpenSpaceChatModule>()),
  useOpenSpaceChat: () => openFullChat,
}));
vi.mock("./SpaceChat", () => ({
  SpaceChat: (props: {
    spaceName: string;
    conversationId: string;
    onBack: () => void;
    header: unknown;
  }) => (
    <div>
      {props.header as never}
      <span data-testid="chat">{`${props.spaceName}:${props.conversationId || "everyone"}`}</span>
      <button type="button" onClick={props.onBack}>
        Back to everyone
      </button>
    </div>
  ),
}));

const home = { id: "home", name: "Home", is_default: true, role: "owner" } as Space;
const design = {
  id: "design",
  kind: "channel",
  title: "design",
  updated_at: "2026-11-01",
  participants: [],
} as unknown as SpaceConversation;

beforeEach(() => {
  Element.prototype.scrollIntoView ??= function scrollIntoView() {};
  openFullChat.mockReset();
  conversations.value = { conversations: [design], loading: false, error: undefined };
});

afterEach(cleanup);

function panel() {
  const onClose = vi.fn();
  render(
    <TooltipProvider>
      <SpaceChatPanel side="right" onClose={onClose} />
    </TooltipProvider>,
  );
  return onClose;
}

describe("the chat side panel", () => {
  it("shows the home chat, switches conversations and goes back", async () => {
    useSpacesStore.setState({ spaces: [home] });
    panel();
    expect((await screen.findByTestId("chat")).textContent).toBe("Home:everyone");
    fireEvent.click(screen.getAllByRole("button", { name: /Chats/ })[0]);
    fireEvent.click(await screen.findByRole("option", { name: /design/ }));
    expect((await screen.findByTestId("chat")).textContent).toBe("Home:design");
    fireEvent.click(screen.getAllByRole("button", { name: "Open full chat" })[0]);
    expect(openFullChat).toHaveBeenCalledWith("design");
    fireEvent.click(screen.getByRole("button", { name: "Back to everyone" }));
    expect(screen.getByTestId("chat").textContent).toBe("Home:everyone");
  });

  it("falls back to everyone when the saved conversation is gone", async () => {
    useSpacesStore.setState({ spaces: [home] });
    panel();
    fireEvent.click(screen.getAllByRole("button", { name: /Chats/ })[0]);
    fireEvent.click(await screen.findByRole("option", { name: /design/ }));
    await screen.findByText("Home:design");
    cleanup();
    conversations.value = { conversations: [], loading: false, error: undefined };
    panel();
    expect((await screen.findByTestId("chat")).textContent).toBe("Home:everyone");
  });

  it("closes from its button or Escape", () => {
    useSpacesStore.setState({ spaces: [] });
    const onClose = panel();
    expect(screen.queryByTestId("chat")).toBeNull();
    fireEvent.click(screen.getAllByRole("button", { name: "Close chat" })[0]);
    expect(onClose).toHaveBeenCalledTimes(1);
    act(() => {
      fireEvent.keyDown(screen.getByRole("complementary", { name: "Chat" }), { key: "Escape" });
    });
    expect(onClose).toHaveBeenCalledTimes(2);
    fireEvent.keyDown(screen.getByRole("complementary", { name: "Chat" }), { key: "Enter" });
    expect(onClose).toHaveBeenCalledTimes(2);
  });
});
