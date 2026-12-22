import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { ProjectSessionImport } from "@/features/agents/ProjectSessionImport";
import type { SessionAccess } from "@/features/agents/session_import";

const CODEX_ID = "a".repeat(64);
const PI_ID = "b".repeat(64);

const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  stored: new Map<string, { ids: string[] }>(),
  allowed: true,
  personal: true,
  ownerUserId: "person",
  deviceId: "dev-mac",
  agents: [] as Record<string, unknown>[],
  conversations: [] as Record<string, unknown>[],
  threads: [] as Record<string, unknown>[],
  openRoute: vi.fn(),
  loadChannel: vi.fn(),
  spaceSwitchListeners: new Set<() => void>(),
  bindReply: undefined as Record<string, unknown> | undefined,
  onBind: undefined as (() => void) | undefined,
  onValidate: undefined as (() => void) | undefined,
  validateReject: false,
  scanBound: undefined as Record<string, unknown> | undefined,
  prepareBound: undefined as Record<string, unknown> | undefined,
  discoverCount: 0,
}));

vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/features/agents/personal/use_agents_store", () => ({
  thisComputerDeviceId: async () => host.deviceId,
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: {
    getState: () => ({
      accountId: "person",
      agents: host.agents,
      error: "",
      load: async () => undefined,
    }),
  },
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: {
    get: () => ({
      store: {
        getState: () => ({
          snapshotReady: true,
          referenceOnly: false,
          spaces: [{ id: "mine", is_personal: host.personal, owner_user_id: host.ownerUserId }],
        }),
      },
      conversations: async () => ({ conversations: host.conversations }),
      chatPath: (spaceId: string, query: URLSearchParams) => `/spaces/${spaceId}/chat?${query}`,
    }),
  },
}));
vi.mock("@/features/agents/channel-threads/thread_api", () => ({
  threadAPI: {
    list: async (_spaceId: string, channelId: string) => ({
      threads: host.threads.filter((row) => row.conversation_id === channelId),
    }),
  },
}));
vi.mock("@/features/agents/channel-threads/thread_store", () => ({
  loadChannel: host.loadChannel,
}));
vi.mock("@/shared/lib/open_route", () => ({
  requestOpenRoute: host.openRoute,
}));
vi.mock("@/features/app-windows", () => ({
  onSpaceWindowSwitch: (fn: () => void) => {
    host.spaceSwitchListeners.add(fn);
    return () => host.spaceSwitchListeners.delete(fn);
  },
}));
vi.mock("@/api/client/session", () => ({
  apiSessionInvalidEvent: "test:session-invalid",
}));

const providers = ["claude", "codex", "pi"].map((id) => ({
  id,
  scopedSessionImportVersion: 1,
  supportsSessionImport: true,
}));

function makeAccess(): SessionAccess & { name: string } {
  return {
    name: "Notes",
    project: "app",
    checkout: {
      account: "person",
      profile: "personal",
      windowId: "window-2",
      spaceId: "mine",
      folder: "/work/local",
      remoteKey: "github.com/owner/repository",
    },
    current: () => host.allowed,
  };
}

function renderDialog(close = vi.fn()) {
  render(
    <TooltipProvider>
      <ProjectSessionImport access={makeAccess()} close={close} />
    </TooltipProvider>,
  );
  return { close };
}

async function scanAndReview(title: string) {
  fireEvent.click(screen.getByRole("button", { name: "Scan checkout" }));
  const reviewBtn = await screen.findByRole("button", { name: `Review ${title}` });
  fireEvent.click(reviewBtn);
  await screen.findByText("Recent local transcript");
}

async function pickAgent(name: string) {
  fireEvent.click(screen.getByRole("button", { name: "Private agent" }));
  const option = await screen.findByText(name);
  fireEvent.click(option);
}

beforeEach(() => {
  if (!Element.prototype.scrollIntoView) {
    Element.prototype.scrollIntoView = vi.fn();
  }
  host.stored.clear();
  host.allowed = true;
  host.personal = true;
  host.ownerUserId = "person";
  host.deviceId = "dev-mac";
  host.openRoute.mockReset();
  host.loadChannel.mockReset().mockResolvedValue(undefined);
  host.spaceSwitchListeners.clear();
  host.bindReply = undefined;
  host.onBind = undefined;
  host.onValidate = undefined;
  host.validateReject = false;
  host.scanBound = undefined;
  host.prepareBound = undefined;
  host.discoverCount = 0;
  host.agents = [
    {
      id: "agent-codex-a",
      name: "Codex Alpha",
      engine: "codex",
      enabled: true,
      space_id: "mine",
      owner_user_id: "person",
    },
    {
      id: "agent-codex-b",
      name: "Codex Beta",
      engine: "codex",
      enabled: true,
      space_id: "mine",
      owner_user_id: "person",
    },
  ];
  host.conversations = [
    {
      id: "ch-codex-a",
      space_id: "mine",
      agent_id: "agent-codex-a",
      kind: "agent",
      audience: "single",
      created_by_user_id: "person",
      readable: true,
      permissions: ["messages.write"],
      participants: [{ user_id: "person" }],
    },
    {
      id: "ch-codex-b",
      space_id: "mine",
      agent_id: "agent-codex-b",
      kind: "agent",
      audience: "single",
      created_by_user_id: "person",
      readable: true,
      permissions: ["messages.write"],
      participants: [{ user_id: "person" }],
    },
  ];
  host.threads = [
    {
      id: "thread-1",
      space_id: "mine",
      conversation_id: "ch-codex-a",
      maker_user_id: "person",
      imported: false,
      importing: false,
      members: ["person"],
    },
    {
      id: "thread-2",
      space_id: "mine",
      conversation_id: "ch-codex-b",
      maker_user_id: "person",
      imported: false,
      importing: false,
      members: ["person"],
    },
  ];
  host.invoke.mockReset();
  host.invoke.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    if (command === "engine_providers_list") return providers;
    if (command === "engine_sessions_discover") {
      if (args.validateOnly) {
        host.onValidate?.();
        if (host.validateReject) throw Error("Revoked");
        return { version: 1, sessions: [] };
      }
      host.discoverCount += 1;
      const bound =
        host.discoverCount === 1 ? host.scanBound : (host.prepareBound ?? host.scanBound);
      return {
        version: 1,
        sessions: [
          {
            engine: "codex",
            id: CODEX_ID,
            title: "Codex session",
            modifiedMs: 120,
            ...(bound ? { bound } : {}),
          },
          { engine: "pi", id: PI_ID, title: "Pi session", modifiedMs: 121 },
        ],
      };
    }
    if (command === "settings_session_state")
      return { revision: 1, state: host.stored.get(String(args.scope)) ?? null };
    if (command === "settings_session_commit") {
      host.stored.set(String(args.scope), args.document as { ids: string[] });
      return {};
    }
    if (command === "engine_session_import") {
      const id = String(args.id ?? args.sessionId ?? "");
      if (id === PI_ID) {
        return {
          engine: "pi",
          id: PI_ID,
          title: "Pi session",
          messages: [{ role: "user", text: "local note" }],
          canResume: true,
        };
      }
      return {
        engine: "codex",
        id: CODEX_ID,
        title: "Codex session",
        messages: [{ role: "user", text: "local work" }],
        canResume: true,
      };
    }
    if (command === "thread_workspace_bind_session") {
      host.onBind?.();
      const req = args.request as { channelId: string; agentId: string };
      return (
        host.bindReply ?? {
          threadId: "thread-1",
          channelId: req.channelId,
          agentId: req.agentId,
          created: true,
        }
      );
    }
    throw Error(`Unexpected command: ${command}`);
  });
});

afterEach(() => {
  cleanup();
});

it("opens the new private thread immediately from the real 4-field bind reply and sends no prompt", async () => {
  const { close } = renderDialog();
  await scanAndReview("Codex session");
  fireEvent.click(screen.getByRole("button", { name: "Continue in Misty" }));
  await screen.findByText("Continue in a private thread");
  await pickAgent("Codex Alpha");
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));

  await waitFor(() => {
    expect(host.openRoute).toHaveBeenCalledTimes(1);
    expect(host.openRoute).toHaveBeenCalledWith(
      "/spaces/mine/chat?conversation=ch-codex-a&thread=thread-1",
      true,
    );
    expect(close).toHaveBeenCalledTimes(1);
  });
  expect(screen.queryByRole("alert")).toBeNull();
  const commands = host.invoke.mock.calls.map(([cmd]) => cmd);
  expect(commands.filter((c) => c === "thread_workspace_bind_session")).toHaveLength(1);
  expect(commands.every((c) => !String(c).includes("run") && !String(c).includes("message"))).toBe(
    true,
  );
});

it("shows the verified competing agent name on duplicate bind and opens via 4-field imported review without rebinding", async () => {
  host.bindReply = {
    threadId: "thread-2",
    channelId: "ch-codex-b",
    agentId: "agent-codex-b",
    created: false,
  };
  const { close } = renderDialog();
  await scanAndReview("Codex session");
  fireEvent.click(screen.getByRole("button", { name: "Continue in Misty" }));
  await screen.findByText("Continue in a private thread");
  await pickAgent("Codex Alpha");
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));

  await screen.findByText(
    "This session already has a private thread with Codex Beta. Open it to continue.",
  );
  expect(host.openRoute).not.toHaveBeenCalled();

  fireEvent.click(screen.getByRole("button", { name: "Open thread" }));
  await waitFor(() => {
    expect(host.openRoute).toHaveBeenCalledTimes(1);
    expect(host.openRoute).toHaveBeenCalledWith(
      "/spaces/mine/chat?conversation=ch-codex-b&thread=thread-2",
      true,
    );
    expect(close).toHaveBeenCalledTimes(1);
  });
  expect(
    host.invoke.mock.calls.filter(([cmd]) => cmd === "thread_workspace_bind_session"),
  ).toHaveLength(1);
});

it("falls back to generic agent label when competing bind channel is unverified", async () => {
  host.conversations = host.conversations.filter((c) => c.id !== "ch-codex-b");
  host.bindReply = {
    threadId: "thread-2",
    channelId: "ch-codex-b",
    agentId: "agent-codex-b",
    created: false,
  };
  renderDialog();
  await scanAndReview("Codex session");
  fireEvent.click(screen.getByRole("button", { name: "Continue in Misty" }));
  await screen.findByText("Continue in a private thread");
  await pickAgent("Codex Alpha");
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));

  await screen.findByText(
    "This session already has a private thread with a private agent. Open it to continue.",
  );
});

it("opens already-linked sessions from both prepare review and scanned row without creating a thread", async () => {
  host.prepareBound = {
    threadId: "thread-2",
    channelId: "ch-codex-b",
    agentId: "agent-codex-b",
  };
  const first = renderDialog();
  await scanAndReview("Codex session");
  fireEvent.click(screen.getByRole("button", { name: "Continue in Misty" }));
  await screen.findByText(
    "This session already has a private thread with Codex Beta. Open it to continue.",
  );
  fireEvent.click(screen.getByRole("button", { name: "Open thread" }));
  await waitFor(() => {
    expect(host.openRoute).toHaveBeenCalledWith(
      "/spaces/mine/chat?conversation=ch-codex-b&thread=thread-2",
      true,
    );
    expect(first.close).toHaveBeenCalledTimes(1);
  });
  expect(
    host.invoke.mock.calls.filter(([cmd]) => cmd === "thread_workspace_bind_session"),
  ).toHaveLength(0);

  cleanup();
  host.openRoute.mockReset();
  host.discoverCount = 0;
  host.scanBound = {
    threadId: "thread-1",
    channelId: "ch-codex-a",
    agentId: "agent-codex-a",
  };
  const second = renderDialog();
  fireEvent.click(screen.getByRole("button", { name: "Scan checkout" }));
  const openBtn = await screen.findByRole("button", { name: "Open thread" });
  fireEvent.click(openBtn);
  await waitFor(() => {
    expect(host.openRoute).toHaveBeenCalledWith(
      "/spaces/mine/chat?conversation=ch-codex-a&thread=thread-1",
      true,
    );
    expect(second.close).toHaveBeenCalledTimes(1);
  });
  expect(
    host.invoke.mock.calls.filter(([cmd]) => cmd === "thread_workspace_bind_session"),
  ).toHaveLength(0);
});

it("keeps Pi strictly preview-only even when host returns canResume true", async () => {
  renderDialog();
  await scanAndReview("Pi session");
  expect(
    screen.getByText("Read-only session. You can save a reference on this device."),
  ).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Continue in Misty" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Import into Personal" })).toBeNull();
  expect(host.openRoute).not.toHaveBeenCalled();
});

it("refuses navigation on malformed IDs, revoked access, changed checkout, and Space or account switch", async () => {
  // 1. Malformed bind reply ID
  host.bindReply = {
    threadId: "../escape",
    channelId: "ch-codex-a",
    agentId: "agent-codex-a",
    created: true,
  };
  renderDialog();
  await scanAndReview("Codex session");
  fireEvent.click(screen.getByRole("button", { name: "Continue in Misty" }));
  await screen.findByText("Continue in a private thread");
  await pickAgent("Codex Alpha");
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));
  await screen.findByRole("alert");
  expect(host.openRoute).not.toHaveBeenCalled();

  // 2. Revoked checkout access during open
  cleanup();
  host.bindReply = undefined;
  host.validateReject = true;
  renderDialog();
  await scanAndReview("Codex session");
  fireEvent.click(screen.getByRole("button", { name: "Continue in Misty" }));
  await screen.findByText("Continue in a private thread");
  await pickAgent("Codex Alpha");
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));
  await screen.findByRole("alert");
  expect(host.openRoute).not.toHaveBeenCalled();

  // 3. Checkout changed mid-flight during bind
  cleanup();
  host.validateReject = false;
  host.onBind = () => {
    host.allowed = false;
  };
  const closedOnCheckout = vi.fn();
  renderDialog(closedOnCheckout);
  await scanAndReview("Codex session");
  fireEvent.click(screen.getByRole("button", { name: "Continue in Misty" }));
  await screen.findByText("Continue in a private thread");
  await pickAgent("Codex Alpha");
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));
  await waitFor(() => expect(closedOnCheckout).toHaveBeenCalled());
  expect(host.openRoute).not.toHaveBeenCalled();

  // 4. Space became non-personal before open
  cleanup();
  host.allowed = true;
  host.onBind = () => {
    host.personal = false;
  };
  renderDialog();
  await scanAndReview("Codex session");
  fireEvent.click(screen.getByRole("button", { name: "Continue in Misty" }));
  await screen.findByText("Continue in a private thread");
  await pickAgent("Codex Alpha");
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));
  await screen.findByRole("alert");
  expect(host.openRoute).not.toHaveBeenCalled();

  // 5. Account / Space window switch mid-flight
  cleanup();
  host.personal = true;
  host.onBind = undefined;
  host.onValidate = () => {
    window.dispatchEvent(new Event("test:session-invalid"));
  };
  const closedOnSession = vi.fn();
  renderDialog(closedOnSession);
  await scanAndReview("Codex session");
  fireEvent.click(screen.getByRole("button", { name: "Continue in Misty" }));
  await screen.findByText("Continue in a private thread");
  await pickAgent("Codex Alpha");
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));
  await waitFor(() => expect(closedOnSession).toHaveBeenCalled());
  expect(host.openRoute).not.toHaveBeenCalled();
});
