import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as PickUpModule from "./pick_up";

const mocks = vi.hoisted(() => ({
  draft: vi.fn(),
  send: vi.fn(),
  folder: { kind: "project", folder: "/w/site" } as { kind: string; folder: string },
}));

vi.mock("./pick_up", async (importOriginal) => ({
  ...(await importOriginal<typeof PickUpModule>()),
  draftPickUp: mocks.draft,
  sendPickUp: mocks.send,
}));
vi.mock("@/features/agents/engines/engines_api", () => ({
  mistyEngine: "misty",
  folderName: (path: string) => path.split("/").pop(),
  useEnginesList: () => ({ data: [{ id: "codex", name: "Codex" }] }),
}));
vi.mock("@/features/agents/shared-folders/chat_folder", () => ({
  useChatFolder: () => mocks.folder,
}));

import { PickUpDialog } from "./PickUpDialog";

const props = {
  spaceId: "s1",
  conversationId: "c1",
  chatTitle: "Fix the  pricing page",
  agent: { id: "a1", name: "Scout", engine: "codex" } as never,
};

beforeEach(() => {
  mocks.folder = { kind: "project", folder: "/w/site" };
  mocks.draft
    .mockReset()
    .mockImplementation(async (_id: string, partial: (text: string) => void) => {
      partial("## Done");
      return "## Done\nPrices fixed";
    });
  mocks.send.mockReset().mockResolvedValue({ id: "note-1" });
});
afterEach(cleanup);

describe("PickUpDialog", () => {
  it("drafts a pick-up note and sends it to a shared Space", async () => {
    const onSent = vi.fn();
    const onOpenChange = vi.fn();
    render(
      <PickUpDialog {...props} open solo={false} onSent={onSent} onOpenChange={onOpenChange} />,
    );
    expect(
      screen.getByText("Saved as a doc everyone in the Space can see and pick up."),
    ).toBeTruthy();
    const note = (await screen.findByLabelText("Note")) as HTMLTextAreaElement;
    await waitFor(() => expect(note.value).toBe("## Done\nPrices fixed"));
    expect((screen.getByLabelText("Title") as HTMLInputElement).value).toBe(
      "Pick up: Fix the pricing page",
    );
    fireEvent.change(screen.getByLabelText("Title"), { target: { value: "  " } });
    fireEvent.click(screen.getByRole("button", { name: "Send to Space" }));
    await waitFor(() => expect(onSent).toHaveBeenCalledWith("note-1"));
    const [space, title, markdown] = mocks.send.mock.calls[0]!;
    expect(space).toBe("s1");
    expect(title).toBe("Pick up: Untitled work");
    expect(markdown).toContain("Prices fixed");
    expect(markdown).toContain("From Scout on Codex in site");
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("says a solo Space's note stays private and that a failed send can be retried", async () => {
    mocks.send.mockRejectedValue(new Error("offline"));
    mocks.folder = { kind: "scratch", folder: "/tmp/x" };
    render(<PickUpDialog {...props} agent={undefined} open solo onOpenChange={vi.fn()} />);
    expect(screen.getByText("Saved as a doc only you can see.")).toBeTruthy();
    await waitFor(() =>
      expect((screen.getByLabelText("Note") as HTMLTextAreaElement).value).toContain("Prices"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Send to Space" }));
    expect(await screen.findByText("That couldn't be sent. Try again.")).toBeTruthy();
    expect(mocks.send.mock.calls[0]![2]).toContain("From Agent,");
  });

  it("offers Try again when the draft fails, and drafts again", async () => {
    mocks.draft.mockRejectedValueOnce(new Error("Engine is busy"));
    render(<PickUpDialog {...props} open solo={false} onOpenChange={vi.fn()} />);
    expect(await screen.findByText("Engine is busy")).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Try again" })));
    await waitFor(() =>
      expect((screen.getByLabelText("Note") as HTMLTextAreaElement).value).toContain("Prices"),
    );
    expect(mocks.draft).toHaveBeenCalledTimes(2);
  });

  it("can't send an empty note and closes on Cancel", async () => {
    mocks.draft.mockResolvedValue("");
    const onOpenChange = vi.fn();
    render(<PickUpDialog {...props} open solo={false} onOpenChange={onOpenChange} />);
    await waitFor(() => expect(mocks.draft).toHaveBeenCalled());
    await waitFor(() =>
      expect(
        (screen.getByRole("button", { name: "Send to Space" }) as HTMLButtonElement).disabled,
      ).toBe(true),
    );
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});
