import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { ChatPanelPicker } from "./ChatPanelPicker";

beforeAll(() => {
  Element.prototype.scrollIntoView ??= function scrollIntoView() {};
});

afterEach(cleanup);

const conversations = [
  { id: "design", kind: "channel", title: "design", updated_at: "2026-11-01", participants: [] },
  {
    id: "dm",
    kind: "dm",
    title: "",
    updated_at: "2026-11-20",
    participants: [
      { kind: "person", user_id: "me", name: "Me" },
      { kind: "person", user_id: "ana", name: "Ana" },
    ],
  },
] as unknown as SpaceConversation[];

function picker(selected: string) {
  const onSelect = vi.fn();
  render(
    <TooltipProvider>
      <ChatPanelPicker
        conversations={conversations}
        currentUserId="me"
        selected={selected}
        onSelect={onSelect}
      />
    </TooltipProvider>,
  );
  return onSelect;
}

describe("picking the chat in the side panel", () => {
  it("names the open chat and lists every chat, newest first, after Everyone", async () => {
    picker("dm");
    const trigger = screen.getByRole("button", { name: /Chats/ });
    expect(trigger.textContent).toContain("Ana");
    fireEvent.click(trigger);
    const rows = await screen.findAllByRole("option");
    expect(rows.map((row) => row.textContent)).toEqual(["Everyone", "Ana", "design"]);
  });

  it("switches to the chat picked", async () => {
    const onSelect = picker("");
    expect(screen.getByRole("button", { name: /Chats/ }).textContent).toContain("Everyone");
    fireEvent.click(screen.getByRole("button", { name: /Chats/ }));
    fireEvent.click(await screen.findByRole("option", { name: /design/ }));
    expect(onSelect).toHaveBeenCalledWith("design");
  });
});
