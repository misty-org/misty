import type * as SpacesAPIModule from "@/features/spaces/api/api";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { forgetSpaceResources } from "@/features/spaces/api/space_resource";
import { SpaceChatButton } from "./SpaceChatButton";

const api = vi.hoisted(() => ({ conversations: vi.fn() }));
const preload = vi.hoisted(() => vi.fn(async () => undefined));

vi.mock("@/features/spaces/api/api", async (importOriginal) => ({
  ...(await importOriginal<typeof SpacesAPIModule>()),
  spacesAPI: api,
}));
vi.mock("@/features/spaces/overview/SpaceSectionView", () => ({ preloadSpaceSection: preload }));

function Where() {
  return <span data-testid="where">{useLocation().pathname}</span>;
}

let count = 0;

beforeEach(() => {
  forgetSpaceResources();
  count += 1;
  useMessageNotices.getState().set((current) => ({ ...current, muted: [] }));
});

afterEach(cleanup);

function show(spaceId: string) {
  render(
    <TooltipProvider>
      <MemoryRouter initialEntries={["/"]}>
        <Routes>
          <Route
            path="*"
            element={
              <>
                <SpaceChatButton spaceId={spaceId} />
                <Where />
              </>
            }
          />
        </Routes>
      </MemoryRouter>
    </TooltipProvider>,
  );
}

describe("the Space's chat button", () => {
  it("counts unread messages across the Space chat and its conversations, and opens the chat", async () => {
    const spaceId = `button-${count}`;
    api.conversations.mockResolvedValue({
      conversations: [{ id: "c1", unread_count: 2 }, { id: "c2" }],
      everyone_unread_count: 3,
    });
    show(spaceId);
    const button = await screen.findByRole("button", { name: "Chat, 5 unread" });
    fireEvent.pointerEnter(button);
    expect(preload).toHaveBeenCalledWith("chat");
    fireEvent.click(button);
    expect(screen.getByTestId("where").textContent).toBe(`/spaces/${spaceId}/social/misty`);
  });

  it("leaves muted chats out of the count and caps it", async () => {
    const spaceId = `button-${count}`;
    api.conversations.mockResolvedValue({
      conversations: [
        { id: "c1", unread_count: 150 },
        { id: "c2", unread_count: 4 },
      ],
      everyone_unread_count: 3,
    });
    useMessageNotices
      .getState()
      .set((current) => ({ ...current, muted: [`${spaceId}/everyone`, `${spaceId}/c2`] }));
    show(spaceId);
    await screen.findByRole("button", { name: "Chat, 99+ unread" });
  });

  it("is plain with nothing unread", async () => {
    const spaceId = `button-${count}`;
    api.conversations.mockResolvedValue({ conversations: [] });
    show(spaceId);
    await waitFor(() => expect(api.conversations).toHaveBeenCalled());
    expect(screen.getByRole("button", { name: "Chat" })).toBeTruthy();
  });
});
