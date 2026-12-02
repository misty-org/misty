import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as EngineHistoryModule from "./engine_history";

const m = vi.hoisted(() => ({
  resource: { data: undefined as unknown, loading: false, error: undefined as unknown },
  search: vi.fn(),
  rename: vi.fn(),
  resume: vi.fn(),
  loadFolder: vi.fn(),
  sync: vi.fn(),
  resumeInNewChat: vi.fn(),
  defaultAgent: vi.fn(),
}));

vi.mock("@/api/cache/cached_resource", async () => {
  const { useState: state } = await import("react");
  return {
    useCachedResource: (key: string | null) => {
      const [data, setData] = state(m.resource.data);
      return {
        data: key ? data : undefined,
        loading: key ? m.resource.loading : false,
        error: m.resource.error,
        set: (change: (current: unknown) => unknown) =>
          setData((current: unknown) => change(current)),
      };
    },
  };
});
vi.mock("./engine_history", async (actual) => ({
  ...(await actual<typeof EngineHistoryModule>()),
  listEngineSessions: vi.fn(),
  searchEngineSessions: m.search,
  renameEngineSession: m.rename,
  resumeEngineSession: m.resume,
}));
vi.mock("@/features/agents/shared-folders/chat_folder", () => ({
  useChatFolders: { getState: () => ({ load: m.loadFolder }) },
}));
vi.mock("./engine_session_import", () => ({ syncEngineSession: m.sync }));
vi.mock("@/features/agents/conversations/start_chat", () => ({
  resumeInNewChat: m.resumeInNewChat,
}));
vi.mock("@/features/agents/engines/default_engine", () => ({ defaultEngineAgent: m.defaultAgent }));
vi.mock("@/features/agents/engines/engines_api", () => ({
  folderName: (path: string) => path.split("/").filter(Boolean).pop() ?? path,
}));

import { EngineHistoryDialog } from "./EngineHistoryDialog";

const sessions = [
  {
    engine: "claude",
    sessionId: "s1",
    workspacePath: "/work/site",
    title: "Fix header",
    preview: "",
    updatedAt: 3,
    messageCount: 4,
  },
  {
    engine: "claude",
    sessionId: "s2",
    workspacePath: "/work/site",
    title: "",
    customTitle: "Pricing page",
    preview: "",
    updatedAt: 5,
    messageCount: 2,
  },
  {
    engine: "claude",
    sessionId: "s3",
    workspacePath: "/work/api",
    title: "  ",
    preview: "",
    updatedAt: null,
    messageCount: 1,
  },
  {
    engine: "codex",
    sessionId: "s4",
    workspacePath: "/work/api",
    title: "Other engine",
    preview: "",
    messageCount: 1,
  },
];

function Where() {
  const location = useLocation();
  return <div data-testid="where">{location.pathname + location.search}</div>;
}

function Harness(props: { conversationId?: string; agentId?: string; onResumed?(): void }) {
  const [open, setOpen] = useState(true);
  return (
    <MemoryRouter>
      <EngineHistoryDialog open={open} onOpenChange={setOpen} engine="claude" {...props} />
      <button type="button" onClick={() => setOpen(true)}>
        Reopen
      </button>
      <Routes>
        <Route path="*" element={<Where />} />
      </Routes>
    </MemoryRouter>
  );
}

beforeEach(() => {
  m.resource = { data: sessions, loading: false, error: undefined };
  for (const fn of [
    m.search,
    m.rename,
    m.resume,
    m.loadFolder,
    m.sync,
    m.resumeInNewChat,
    m.defaultAgent,
  ])
    fn.mockReset().mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("EngineHistoryDialog", () => {
  it("lists the engine's past chats by folder, newest first", () => {
    render(<Harness />);
    const site = screen.getByRole("region", { name: "site" });
    expect(
      within(site)
        .getAllByText(/Pricing page|Fix header/)
        .map((node) => node.textContent),
    ).toEqual(["Pricing page", "Fix header"]);
    expect(
      within(screen.getByRole("region", { name: "api" })).getByText("Untitled session"),
    ).toBeTruthy();
    expect(screen.queryByText("Other engine")).toBeNull();
  });

  it("shows a placeholder while loading and an empty line when there are none", () => {
    m.resource = { data: undefined, loading: true, error: undefined };
    const view = render(<Harness />);
    expect(screen.getAllByRole("status", { name: "Past chats" }).length).toBeGreaterThan(0);
    view.unmount();
    m.resource = { data: [], loading: false, error: undefined };
    render(<Harness />);
    expect(screen.getByText("No past chats yet")).toBeTruthy();
  });

  it("says why the list couldn't load", () => {
    m.resource = { data: undefined, loading: false, error: "History is unreadable" };
    render(<Harness />);
    expect(screen.getByRole("alert").textContent).toBe("History is unreadable");
  });

  it("narrows the list to chats whose messages match", async () => {
    vi.useFakeTimers();
    m.search.mockResolvedValue({ hits: [{ engine: "claude", sessionId: "s1" }], hasMore: false });
    render(<Harness />);
    fireEvent.change(screen.getByLabelText("Search past chats"), { target: { value: "header" } });
    await act(async () => vi.advanceTimersByTimeAsync(250));
    expect(m.search).toHaveBeenCalledWith("header");
    expect(screen.getByText("Fix header")).toBeTruthy();
    expect(screen.queryByText("Pricing page")).toBeNull();
    m.search.mockRejectedValue(new Error("down"));
    fireEvent.change(screen.getByLabelText("Search past chats"), { target: { value: "zzz" } });
    await act(async () => vi.advanceTimersByTimeAsync(250));
    expect(screen.getByText("No past chats match")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Search past chats"), { target: { value: "" } });
    expect(screen.getByText("Pricing page")).toBeTruthy();
  });

  it("resumes a past chat into this chat", async () => {
    const onResumed = vi.fn();
    render(<Harness conversationId="c1" onResumed={onResumed} />);
    fireEvent.click(screen.getByText("Fix header"));
    await vi.waitFor(() => expect(onResumed).toHaveBeenCalled());
    expect(m.resume).toHaveBeenCalledWith(
      "c1",
      expect.objectContaining({ sessionId: "s1", title: "Fix header" }),
    );
    expect(m.loadFolder).toHaveBeenCalledWith("c1");
    expect(m.sync).toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("resumes a past chat in a new chat with the engine's agent and opens it", async () => {
    m.defaultAgent.mockReturnValue("agent-1");
    m.resumeInNewChat.mockResolvedValue("conv-9");
    render(<Harness />);
    fireEvent.click(screen.getByText("Pricing page"));
    await vi.waitFor(() =>
      expect(screen.getByTestId("where").textContent).toBe(
        "/agents?agent=agent-1&conversation=conv-9",
      ),
    );
    expect(m.resumeInNewChat).toHaveBeenCalledWith(
      "agent-1",
      expect.objectContaining({ title: "Pricing page" }),
    );
  });

  it("opens again with the reason when there is no agent on the engine", async () => {
    m.defaultAgent.mockReturnValue(undefined);
    render(<Harness />);
    fireEvent.click(screen.getByText("Fix header"));
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByRole("alert").textContent).toBe("Set up an agent on this engine first.");
  });

  it("renames a past chat", async () => {
    render(<Harness agentId="agent-1" />);
    fireEvent.contextMenu(screen.getByText("Fix header"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Rename" }));
    const field = await screen.findByDisplayValue("Fix header");
    fireEvent.change(field, { target: { value: "Header work" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await vi.waitFor(() => expect(m.rename).toHaveBeenCalledWith("claude", "s1", "Header work"));
    expect(await screen.findByText("Header work")).toBeTruthy();
  });
});
