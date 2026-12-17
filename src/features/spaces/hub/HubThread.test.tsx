import { cleanup, render, screen } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import HubThread from "./HubThread";
import { HubTerminalPane } from "./HubTerminalPane";
import type { SpaceHub } from "./hub_api";

const base = vi.hoisted(() => {
  const scope = JSON.stringify(["person", "space", "channel", "thread"]);
  const state = {
    accountId: "person",
    query: "",
    queryScope: "",
    threadDrafts: {} as Record<string, string>,
  };
  const store = Object.assign((select: (input: typeof state) => unknown) => select(state), {
    getState: () => state,
    setState: vi.fn((patch: object) => Object.assign(state, patch)),
  });
  return {
    store,
    state,
    scope,
    accountId: "person",
    agentId: "agent",
    open: vi.fn(),
    load: vi.fn(),
    create: vi.fn(),
    send: vi.fn(),
    loaded: true,
    failed: false,
  };
});
vi.mock("@/features/account/core", () => ({
  useUserStore: (select: (input: unknown) => unknown) => select({ me: { id: base.accountId } }),
}));
vi.mock("@/features/agents", () => ({
  usePersonalAgentsStore: Object.assign(
    (select: (input: unknown) => unknown) =>
      select({ agents: [{ id: base.agentId }], loading: false }),
    { getState: () => ({ load: base.load }) },
  ),
  useThreadStore: (select: (input: unknown) => unknown) =>
    select({
      channels: { channel: { threads: [{ id: "thread", main: true }] } },
    }),
  useMistyStore: base.store,
  loadAgentChannel: base.load,
  createThread: base.create,
  sendThreadMessage: base.send,
  useChatFolder: () => ({ folder: "", loaded: base.loaded, failed: base.failed }),
  useTerminalLive: (select: (input: unknown) => unknown) => select({ byId: {} }),
  ModeTerminal: ({ scope }: { scope: string }) => <div data-testid="scoped-terminal">{scope}</div>,
  TerminalView: base.open,
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: base.store,
}));
vi.mock("@/features/agents/channel-threads/AgentThreadConversation", () => ({
  AgentThreadConversation: () => <div>Composer</div>,
}));

const hub = {
  space_id: "space",
  agent_id: "agent",
  conversation_id: "channel",
  name: "Scout",
} as SpaceHub;
beforeEach(() => {
  base.loaded = true;
  base.failed = false;
  base.accountId = "person";
  base.agentId = "agent";
  Object.assign(base.state, {
    query: "",
    queryScope: "",
    accountId: "person",
    threadDrafts: { [base.scope]: "Existing", another: "Other" },
  });
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

it("adds the dashboard question to the right draft once without sending it", () => {
  const done = vi.fn();
  render(
    <StrictMode>
      <HubThread spaceId="space" hub={hub} askDraft="My question" onDraftReady={done} />
    </StrictMode>,
  );
  expect(screen.getByText("Composer")).toBeTruthy();
  expect(base.state.threadDrafts).toEqual({
    [base.scope]: "Existing\n\nMy question",
    another: "Other",
  });
  expect(base.store.setState).toHaveBeenCalledOnce();
  expect(done).toHaveBeenCalledOnce();
  expect(base.create).not.toHaveBeenCalled();
  expect(base.send).not.toHaveBeenCalled();
});

it("keeps the question in the dashboard if the supplied account, Space or agent no longer matches", () => {
  const done = vi.fn();
  const view = (spaceId: string) => (
    <HubThread spaceId={spaceId} hub={hub} askDraft="Private" onDraftReady={done} />
  );
  base.accountId = "other";
  const { rerender } = render(view("space"));
  base.accountId = "person";
  rerender(view("other-space"));
  base.agentId = "someone-else";
  rerender(view("space"));
  expect(done).not.toHaveBeenCalled();
  expect(base.store.setState).not.toHaveBeenCalled();
  expect(base.send).not.toHaveBeenCalled();
});

it.each([false, true])(
  "offers this Space’s terminal launcher without a folder (lookup failed: %s)",
  (failed) => {
    base.loaded = !failed;
    base.failed = failed;
    render(
      <HubTerminalPane
        paneKey="p"
        scope="account-window-space"
        conversationId="channel"
        terminals={[
          { id: "other", folder: "/outside", title: "Elsewhere", running: true, shown: true },
        ]}
        onTerminalsChanged={vi.fn()}
      />,
    );
    expect(screen.getByTestId("scoped-terminal").textContent).toBe("account-window-space");
    expect(base.open).not.toHaveBeenCalled();
  },
);
