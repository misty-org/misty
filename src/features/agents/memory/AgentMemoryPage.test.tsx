import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type * as AgentMemoryApiModule from "./agent_memory_api";

const mocks = vi.hoisted(() => ({ list: vi.fn(), remove: vi.fn() }));

vi.mock("./agent_memory_api", async (importOriginal) => ({
  ...(await importOriginal<typeof AgentMemoryApiModule>()),
  agentMemoryAPI: { list: mocks.list, delete: mocks.remove },
}));

import { AgentMemoryPage } from "./AgentMemoryPage";

const note = (id: string, over: Record<string, unknown> = {}) => ({
  id,
  title: `Note ${id}`,
  source: "Claude Code memory",
  content: `What ${id} says`,
  deletable: true,
  ...over,
});

const ui = () =>
  render(
    <TooltipProvider>
      <AgentMemoryPage accountId="acc" agentId="a1" agentName="Scout" projectId="s1" />
    </TooltipProvider>,
  );

beforeEach(() => {
  mocks.list.mockReset().mockResolvedValue({
    notes: [note("n1"), note("n2", { source: "Space memory" }), note("n3", { deletable: false })],
    errors: [],
  });
  mocks.remove.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("AgentMemoryPage", () => {
  it("lists the agent's notes and opens one", async () => {
    ui();
    fireEvent.click(await screen.findByText("Note n1"));
    const dialog = await screen.findByRole("dialog", { name: "Note n1" });
    expect(within(dialog).getByText("What n1 says")).toBeTruthy();
    expect(mocks.list).toHaveBeenCalledWith({
      accountId: "acc",
      agentId: "a1",
      engine: "",
      conversationId: undefined,
      projectId: "s1",
    });
    expect(screen.queryByRole("button", { name: "Delete Note n3" })).toBeNull();
  });

  it("deletes a Space memory note after saying it leaves for everyone", async () => {
    ui();
    fireEvent.click(await screen.findByRole("button", { name: "Delete Note n2" }));
    const ask = await screen.findByRole("alertdialog");
    expect(
      within(ask).getByText(/leaves this agent's memory for everyone in the Space/),
    ).toBeTruthy();
    fireEvent.click(within(ask).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByText("Note n2")).toBeNull());
    expect(mocks.remove).toHaveBeenCalledWith(expect.objectContaining({ agentId: "a1" }), "n2");
  });

  it("says when a note can't be deleted", async () => {
    mocks.remove.mockRejectedValue(new Error("Note is locked"));
    ui();
    fireEvent.click(await screen.findByRole("button", { name: "Delete Note n1" }));
    const ask = await screen.findByRole("alertdialog");
    expect(within(ask).getByText(/removed from the engine's own memory/)).toBeTruthy();
    fireEvent.click(within(ask).getByRole("button", { name: "Delete" }));
    expect(await screen.findByText("Note is locked")).toBeTruthy();
    expect(screen.getByText("Note n1")).toBeTruthy();
  });

  it("shows read errors beside the notes it could read", async () => {
    mocks.list.mockResolvedValue({ notes: [note("n1")], errors: ["Codex memory is unreadable."] });
    ui();
    expect(await screen.findByText("Codex memory is unreadable.")).toBeTruthy();
    expect(screen.getByText("Note n1")).toBeTruthy();
  });

  it("says when there are no notes yet", async () => {
    mocks.list.mockResolvedValue({ notes: [], errors: [] });
    ui();
    expect(await screen.findByText("No saved notes")).toBeTruthy();
  });

  it("offers Try again when nothing could be read", async () => {
    mocks.list
      .mockResolvedValueOnce({ notes: [], errors: ["Disk is gone."] })
      .mockRejectedValueOnce(new Error("Still gone"))
      .mockResolvedValue({ notes: [note("n1")], errors: [] });
    ui();
    expect(await screen.findByText("Disk is gone.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Still gone")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Note n1")).toBeTruthy();
  });
});
