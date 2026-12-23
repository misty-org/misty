import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty/ui";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@/shared/platform/native_invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/shared/lib/live_agents_port", () => ({
  liveAgents: () => [],
  liveAgentName: (id: string) => ({ a1: "Scout", a2: "Atlas" })[id] ?? "",
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ useAgentAccountId: () => "me" }));

import { clearCachedResources } from "@/api/cache/cached_resource";
import { FoldersSection } from "./FoldersSection";

const folder = (over: Record<string, unknown> = {}) => ({
  agentId: "a1",
  path: "/Users/ana/Budget",
  allowed: "ask",
  computer: null,
  computerName: null,
  ...over,
});
let folders: unknown[] = [];

const ui = () =>
  render(
    <TooltipProvider>
      <FoldersSection />
      <NoticeViewport />
    </TooltipProvider>,
  );

beforeEach(() => {
  Element.prototype.scrollIntoView = () => undefined;
  folders = [folder(), folder({ agentId: "a2", path: "/Users/ana/Notes", allowed: "nothing" })];
  mocks.invoke
    .mockReset()
    .mockImplementation(async (name: string) =>
      name === "agent_folder_access_list" ? folders : undefined,
    );
});
afterEach(() => {
  cleanup();
  clearCachedResources();
});

describe("FoldersSection", () => {
  it("lists each agent's folders with what it may do, a no included", async () => {
    ui();
    const budget = await screen.findByRole("combobox", { name: "What Scout can do in Budget" });
    expect(budget.textContent).toContain("Read, ask to change");
    const notes = screen.getByRole("combobox", { name: "What Atlas can do in Notes" });
    expect(notes.textContent).toContain("Not allowed");
    expect(screen.getByText("/Users/ana/Budget")).toBeTruthy();
    const text = document.body.textContent ?? "";
    expect(text.indexOf("Atlas")).toBeLessThan(text.indexOf("Scout"));
  });

  it("removes an answer and reads the list again", async () => {
    ui();
    const remove = await screen.findByRole("button", { name: "Remove Budget from Scout" });
    folders = [];
    fireEvent.click(remove);
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("agent_folder_access_remove", {
        agentId: "a1",
        path: "/Users/ana/Budget",
        computer: null,
      }),
    );
    expect(await screen.findByText("No folders yet")).toBeTruthy();
  });

  it("changes an answer", async () => {
    ui();
    const pick = await screen.findByRole("combobox", { name: "What Scout can do in Budget" });
    fireEvent.keyDown(pick, { key: "ArrowDown" });
    const option = await screen.findByRole("option", { name: "Not allowed" });
    expect(screen.queryByRole("option", { name: "Ask to read, never change" })).toBeNull();
    fireEvent.keyDown(option, { key: "Enter" });
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("agent_folder_access_set", {
        agentId: "a1",
        path: "/Users/ana/Budget",
        allowed: "nothing",
      }),
    );
  });

  it("shows a folder on another computer without offering to change it from here", async () => {
    folders = [folder({ allowed: "nothing", computer: "d2", computerName: "Studio" })];
    ui();
    expect(await screen.findByText("/Users/ana/Budget on Studio")).toBeTruthy();
    expect(screen.queryByRole("combobox")).toBeNull();
    expect(screen.getByRole("button", { name: "Remove Budget from Scout" })).toBeTruthy();
  });

  it("says what went wrong and keeps the list", async () => {
    mocks.invoke.mockImplementation(async (name: string) => {
      if (name === "agent_folder_access_list") return folders;
      throw "That folder isn't in the list any more.";
    });
    ui();
    fireEvent.click(await screen.findByRole("button", { name: "Remove Budget from Scout" }));
    expect(await screen.findByText("That folder isn't in the list any more.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Remove Budget from Scout" })).toBeTruthy();
  });

  it("lists the folders the person works in, and forgets one", async () => {
    let linked = ["/Users/ana/Site"];
    mocks.invoke.mockImplementation(async (name: string) => {
      if (name === "agent_folder_access_list") return [];
      if (name === "space_folders_linked") return linked;
      linked = [];
    });
    ui();
    const remove = await screen.findByRole("button", {
      name: "Remove Site from the folders you work in",
    });
    fireEvent.click(remove);
    await waitFor(() => expect(screen.queryByText("/Users/ana/Site")).toBeNull());
    expect(mocks.invoke).toHaveBeenCalledWith("space_folder_forget", {
      account: "me",
      path: "/Users/ana/Site",
    });
  });

  it("says so when the list can't be read", async () => {
    mocks.invoke.mockRejectedValue("Misty's data couldn't be opened.");
    ui();
    expect(await screen.findByText("Misty's data couldn't be opened.")).toBeTruthy();
    expect(screen.queryByText("No folders yet")).toBeNull();
  });
});
