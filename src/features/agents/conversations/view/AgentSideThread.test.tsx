import { cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ cancel: vi.fn(), submit: vi.fn() }));
vi.mock("@/features/agents/runs/markdown/MistyMarkdown", () => ({
  MistyMarkdown: (props: { children: string }) => <div>{props.children}</div>,
}));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { cancelInvocation: m.cancel },
}));
vi.mock("@/features/agents/tutor/cursor/companion_state", () => ({
  useCompanionState: { getState: () => ({ presentation: "shown" }) },
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({ conversations: [] as unknown[] })) };
});
vi.mock("./AgentConversationView", () => ({
  AgentConversationView: (props: {
    conversation: { messages: { content: string }[] };
    onRetry(p: string): void;
  }) => (
    <div>
      {props.conversation.messages.map((message, index) => (
        <p key={index}>{message.content}</p>
      ))}
      <button type="button" onClick={() => props.onRetry("again please")}>
        Retry turn
      </button>
    </div>
  ),
}));
vi.mock("./conversation_send", () => ({ submitWorkspaceMessage: m.submit }));
vi.mock("./side_thread", async () => {
  const { create } = await import("zustand");
  const useSideThread = create<{ open: unknown; close(): void }>((set) => ({
    open: null,
    close: () => set({ open: null }),
  }));
  return {
    useSideThread,
    sideThreadKey: (thread: { kind: string; threadId?: string; helperId?: string }) =>
      `${thread.kind}:${thread.threadId ?? thread.helperId}`,
  };
});
vi.mock("./engine/engine_turn_store", async () => {
  const { create } = await import("zustand");
  return {
    useEngineTurnStore: create(() => ({ byRun: {} as Record<string, unknown> })),
    endedState: (state: string) => state === "done" || state === "failed" || state === "stopped",
  };
});

import { NoticeViewport } from "@misty/ui";
import { useAgentSideColumn } from "./AgentSideThread";
import { useSideThread } from "./side_thread";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useEngineTurnStore } from "./engine/engine_turn_store";

const setStore = (store: unknown, state: object) =>
  (store as { setState(s: object): void }).setState(state);
const agent = { id: "a1", name: "Scout", enabled: true } as never;

function Column(props: { agent?: unknown }) {
  const column = useAgentSideColumn("c1", (props.agent ?? agent) as never);
  return (
    <>
      {column ? column.content : <p>No column</p>}
      <NoticeViewport />
    </>
  );
}

beforeEach(() => {
  m.cancel.mockReset().mockResolvedValue(undefined);
  m.submit.mockReset().mockResolvedValue(undefined);
  setStore(useMistyStore, { conversations: [] });
  setStore(useEngineTurnStore, { byRun: {} });
  setStore(useSideThread, { open: null });
});
afterEach(cleanup);

describe("useAgentSideColumn", () => {
  it("is empty without a side thread for this chat", () => {
    expect(renderHook(() => useAgentSideColumn("c1", agent)).result.current).toBeNull();
    setStore(useSideThread, { open: { kind: "thread", conversationId: "other", threadId: "t" } });
    expect(renderHook(() => useAgentSideColumn("c1", agent)).result.current).toBeNull();
  });

  it("shows an engine helper's steps and summary", () => {
    setStore(useEngineTurnStore, {
      byRun: {
        r1: {
          helpers: [
            {
              id: "h1",
              kind: "task",
              title: "",
              state: "done",
              summary: "Found three issues.",
              steps: [{ id: "s1", name: "Read", detail: "app.ts", state: "completed" }],
            },
          ],
        },
      },
    });
    setStore(useSideThread, {
      open: { kind: "helper", conversationId: "c1", messageId: "m1", runId: "r1", helperId: "h1" },
    });
    render(<Column />);
    expect(screen.getByText("Background task")).toBeTruthy();
    expect(screen.getByText("Found three issues.")).toBeTruthy();
    expect(screen.getByText("app.ts")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  });

  it("stops a Misty helper that is still working, and says when it can't", async () => {
    setStore(useMistyStore, {
      conversations: [
        {
          id: "c1",
          messages: [
            {
              id: "m1",
              subagents: [{ invocationId: "h2", state: "running", title: "Researcher", steps: [] }],
            },
          ],
        },
      ],
    });
    setStore(useSideThread, {
      open: { kind: "helper", conversationId: "c1", messageId: "m1", helperId: "h2" },
    });
    m.cancel.mockRejectedValueOnce(new Error("no"));
    render(<Column />);
    fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(await screen.findByText("Couldn't stop that helper. Try again.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(m.cancel).toHaveBeenLastCalledWith("h2");
  });

  it("says when a helper is gone or reported nothing", () => {
    setStore(useSideThread, {
      open: { kind: "helper", conversationId: "c1", messageId: "m1", helperId: "zz" },
    });
    const view = render(<Column />);
    expect(screen.getByText("This helper is gone")).toBeTruthy();
    view.unmount();
    setStore(useEngineTurnStore, {
      byRun: {
        r1: { helpers: [{ id: "h1", kind: "agent", title: "Tester", state: "failed", steps: [] }] },
      },
    });
    setStore(useSideThread, {
      open: { kind: "helper", conversationId: "c1", messageId: "m1", runId: "r1", helperId: "h1" },
    });
    render(<Column />);
    expect(screen.getByText("This helper reported nothing back.")).toBeTruthy();
  });

  it("closes the side panel", () => {
    setStore(useSideThread, {
      open: { kind: "helper", conversationId: "c1", messageId: "m1", helperId: "zz" },
    });
    render(<Column />);
    fireEvent.click(screen.getByRole("button", { name: /Close/ }));
    expect(screen.getByText("No column")).toBeTruthy();
  });

  it("shows a branched thread and sends a message in it", async () => {
    setStore(useMistyStore, {
      conversations: [
        {
          id: "t1",
          title: "Pricing (thread)",
          messages: [{ role: "assistant", content: "Earlier answer", state: "completed" }],
        },
      ],
    });
    setStore(useSideThread, { open: { kind: "thread", conversationId: "c1", threadId: "t1" } });
    render(<Column />);
    expect(screen.getByText("Pricing (thread)")).toBeTruthy();
    expect(screen.getByText("Earlier answer")).toBeTruthy();
    const field = screen.getByLabelText("Message");
    expect(field.getAttribute("placeholder")).toBe("Message Scout");
    fireEvent.change(field, { target: { value: "  and the API?  " } });
    fireEvent.keyDown(field, { key: "Enter" });
    await vi.waitFor(() =>
      expect(m.submit).toHaveBeenCalledWith("and the API?", [], "t1", false, "shown"),
    );
    expect((field as HTMLTextAreaElement).value).toBe("");
    fireEvent.click(screen.getByRole("button", { name: "Retry turn" }));
    await vi.waitFor(() =>
      expect(m.submit).toHaveBeenCalledWith("again please", [], "t1", false, "shown"),
    );
  });

  it("shows why a thread message failed, and holds messages while the thread works", async () => {
    m.submit.mockRejectedValueOnce(new Error("Engine is not signed in"));
    setStore(useMistyStore, { conversations: [{ id: "t1", title: "", messages: [] }] });
    setStore(useSideThread, { open: { kind: "thread", conversationId: "c1", threadId: "t1" } });
    render(<Column />);
    fireEvent.change(screen.getByLabelText("Message"), { target: { value: "go" } });
    fireEvent.submit(screen.getByLabelText("Message").closest("form")!);
    expect(await screen.findByText("Engine is not signed in")).toBeTruthy();
    setStore(useMistyStore, {
      conversations: [
        { id: "t1", title: "", messages: [{ role: "assistant", state: "streaming", content: "" }] },
      ],
    });
    fireEvent.change(screen.getByLabelText("Message"), { target: { value: "more" } });
    expect((screen.getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("says when a thread is gone", () => {
    setStore(useSideThread, {
      open: { kind: "thread", conversationId: "c1", threadId: "missing" },
    });
    render(<Column />);
    expect(screen.getByText("This thread is gone")).toBeTruthy();
  });
});
