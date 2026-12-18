import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { SetupSessionImport } from "./SetupSessionImport";

const CODEX_ID = "c".repeat(64);

const env = vi.hoisted(() => ({
  tauri: true,
  account: "person",
  profile: "personal",
  windowId: "window-2",
  windowSpaceId: "mine" as string | null,
  sessionGen: 1,
  personal: true,
  ownerUserId: "person",
  repoGeneration: 1,
  repoOwned: true,
  byProjectId: { p1: "/work/local" } as Record<string, string>,
  projects: [] as Record<string, unknown>[],
  agents: [] as Record<string, unknown>[],
  conversations: [] as Record<string, unknown>[],
  threads: [] as Record<string, unknown>[],
  invoke: vi.fn(),
  openRoute: vi.fn(),
  loadChannel: vi.fn(),
  bindReply: undefined as Record<string, unknown> | undefined,
  scanBound: undefined as Record<string, unknown> | undefined,
  validateReject: false,
  onBind: undefined as (() => void) | undefined,
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => env.tauri }));
vi.mock("@/native/invoke", () => ({ invoke: env.invoke }));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: env.openRoute }));
vi.mock("@/api/client/session", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  apiSessionInvalidEvent: "test:session-invalid",
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.sessionGen,
  isAPISignedOut: () => false,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => env.account,
  useAgentAccountId: () => env.account,
}));
vi.mock("@/features/agents/personal/use_agents_store", () => ({
  thisComputerDeviceId: async () => "dev-mac",
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: {
    getState: () => ({
      accountId: env.account,
      agents: env.agents,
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
          spaces: [{ id: "mine", is_personal: env.personal, owner_user_id: env.ownerUserId }],
        }),
      },
      conversations: async () => ({ conversations: env.conversations }),
      chatPath: (spaceId: string, query: URLSearchParams) => `/spaces/${spaceId}/chat?${query}`,
    }),
  },
}));
vi.mock("@/features/agents/channel-threads/thread_api", () => ({
  threadAPI: {
    list: async (_spaceId: string, channelId: string) => ({
      threads: env.threads.filter((row) => row.conversation_id === channelId),
    }),
  },
}));
vi.mock("@/features/agents/channel-threads/thread_store", () => ({
  loadChannel: env.loadChannel,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: env.profile }),
  currentWindowId: () => env.windowId,
  spaceWindow: () => ({ key: env.windowSpaceId ?? "none", spaceId: env.windowSpaceId }),
  onSpaceWindowSwitch: () => () => undefined,
  useProfileWindowStore: (sel: (s: { profile: { id: string }; windowId: string }) => unknown) =>
    sel({ profile: { id: env.profile }, windowId: env.windowId }),
  useSpaceWindowStore: (sel: (s: { identity: { spaceId: string | null } }) => unknown) =>
    sel({ identity: { spaceId: env.windowSpaceId } }),
}));
vi.mock("@/features/spaces", () => ({
  useSpacesStore: Object.assign(
    (sel: (s: unknown) => unknown) =>
      sel({
        snapshotReady: true,
        referenceOnly: false,
        spaces: [{ id: "mine", is_personal: env.personal, owner_user_id: env.ownerUserId }],
      }),
    {
      getState: () => ({
        snapshotReady: true,
        referenceOnly: false,
        spaces: [{ id: "mine", is_personal: env.personal, owner_user_id: env.ownerUserId }],
      }),
    },
  ),
  useProjectListResource: () => ({ data: env.projects }),
  useProjectRepositoryStore: Object.assign(
    () => ({
      generation: env.repoGeneration,
      byProjectId: env.byProjectId,
      owns: () => env.repoOwned,
    }),
    {
      getState: () => ({
        generation: env.repoGeneration,
        byProjectId: env.byProjectId,
        owns: () => env.repoOwned,
      }),
    },
  ),
}));

const providers = ["claude", "codex"].map((id) => ({
  id,
  scopedSessionImportVersion: 1,
  supportsSessionImport: true,
}));

function renderSection(onOpenThread = vi.fn(), ready = true) {
  render(
    <TooltipProvider>
      <SetupSessionImport ready={ready} disabled={false} onOpenThread={onOpenThread} />
    </TooltipProvider>,
  );
  return { onOpenThread };
}

beforeEach(() => {
  if (!Element.prototype.scrollIntoView) Element.prototype.scrollIntoView = vi.fn();
  env.tauri = true;
  env.account = "person";
  env.profile = "personal";
  env.windowId = "window-2";
  env.windowSpaceId = "mine";
  env.sessionGen = 1;
  env.personal = true;
  env.ownerUserId = "person";
  env.repoGeneration = 1;
  env.repoOwned = true;
  env.byProjectId = { p1: "/work/local" };
  env.projects = [
    {
      id: "p1",
      name: "Notes",
      space_id: "mine",
      owner_user_id: "person",
      revision: 1,
      repository_url: "git@github.com:owner/notes.git",
    },
  ];
  env.agents = [
    {
      id: "agent-a",
      name: "Codex Alpha",
      engine: "codex",
      enabled: true,
      space_id: "mine",
      owner_user_id: "person",
    },
    {
      id: "agent-b",
      name: "Codex Beta",
      engine: "codex",
      enabled: true,
      space_id: "mine",
      owner_user_id: "person",
    },
  ];
  env.conversations = [
    {
      id: "ch-a",
      space_id: "mine",
      agent_id: "agent-a",
      kind: "agent",
      audience: "single",
      created_by_user_id: "person",
      readable: true,
      permissions: ["messages.write"],
      participants: [{ user_id: "person" }],
    },
    {
      id: "ch-b",
      space_id: "mine",
      agent_id: "agent-b",
      kind: "agent",
      audience: "single",
      created_by_user_id: "person",
      readable: true,
      permissions: ["messages.write"],
      participants: [{ user_id: "person" }],
    },
  ];
  env.threads = [
    {
      id: "thread-1",
      space_id: "mine",
      conversation_id: "ch-a",
      maker_user_id: "person",
      imported: false,
      importing: false,
      members: ["person"],
    },
    {
      id: "thread-2",
      space_id: "mine",
      conversation_id: "ch-b",
      maker_user_id: "person",
      imported: false,
      importing: false,
      members: ["person"],
    },
  ];
  env.bindReply = undefined;
  env.scanBound = undefined;
  env.validateReject = false;
  env.onBind = undefined;
  env.openRoute.mockReset();
  env.loadChannel.mockReset().mockResolvedValue(undefined);
  env.invoke.mockReset();
  env.invoke.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    if (command === "engine_providers_list") return providers;
    if (command === "engine_sessions_discover") {
      if (args.validateOnly) {
        if (env.validateReject) throw Error("Revoked");
        return { version: 1, sessions: [] };
      }
      return {
        version: 1,
        sessions: [
          {
            engine: "codex",
            id: CODEX_ID,
            title: "Local work",
            modifiedMs: 120,
            ...(env.scanBound ? { bound: env.scanBound } : {}),
          },
        ],
      };
    }
    if (command === "settings_session_state") return { revision: 1, state: null };
    if (command === "engine_session_import") {
      return {
        engine: "codex",
        id: CODEX_ID,
        title: "Local work",
        messages: [{ role: "user", text: "local" }],
        canResume: true,
      };
    }
    if (command === "thread_workspace_bind_session") {
      env.onBind?.();
      const req = args.request as { channelId: string; agentId: string };
      return (
        env.bindReply ?? {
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

it("stays hidden when unlinked, shared, non-desktop, or mismatched window Space, and never auto-scans", () => {
  env.byProjectId = {};
  const { container } = render(
    <TooltipProvider>
      <SetupSessionImport ready disabled={false} onOpenThread={vi.fn()} />
    </TooltipProvider>,
  );
  expect(container.textContent).toBe("");
  expect(env.invoke).not.toHaveBeenCalled();

  cleanup();
  env.byProjectId = { p1: "/work/local" };
  env.personal = false;
  renderSection();
  expect(screen.queryByRole("button", { name: "Import sessions" })).toBeNull();

  cleanup();
  env.personal = true;
  env.windowSpaceId = "other";
  renderSection();
  expect(screen.queryByRole("button", { name: "Import sessions" })).toBeNull();

  cleanup();
  env.windowSpaceId = "mine";
  env.tauri = false;
  renderSection();
  expect(screen.queryByRole("button", { name: "Import sessions" })).toBeNull();
  expect(env.invoke).not.toHaveBeenCalled();
});

it("skips without scanning when closed, and imports via onOpenThread instead of openRouteEvent", async () => {
  const { onOpenThread } = renderSection();
  fireEvent.click(screen.getByRole("button", { name: "Import sessions" }));
  fireEvent.click(screen.getAllByRole("button", { name: "Close" })[0]!);
  expect(env.invoke).not.toHaveBeenCalled();
  expect(onOpenThread).not.toHaveBeenCalled();

  fireEvent.click(screen.getByRole("button", { name: "Import sessions" }));
  fireEvent.click(screen.getByRole("button", { name: "Scan checkout" }));
  fireEvent.click(await screen.findByRole("button", { name: "Review Local work" }));
  fireEvent.click(await screen.findByRole("button", { name: "Continue in Misty" }));
  fireEvent.click(await screen.findByRole("button", { name: "Private agent" }));
  fireEvent.click(await screen.findByText("Codex Alpha"));
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));

  await waitFor(() => {
    expect(onOpenThread).toHaveBeenCalledTimes(1);
    expect(onOpenThread).toHaveBeenCalledWith(
      "/spaces/mine/chat?conversation=ch-a&thread=thread-1",
    );
  });
  expect(env.openRoute).not.toHaveBeenCalled();
});

it("handles reopen of already-linked session and duplicate competing bind without extra creation", async () => {
  env.scanBound = { threadId: "thread-1", channelId: "ch-a", agentId: "agent-a" };
  const first = renderSection();
  fireEvent.click(screen.getByRole("button", { name: "Import sessions" }));
  fireEvent.click(screen.getByRole("button", { name: "Scan checkout" }));
  fireEvent.click(await screen.findByRole("button", { name: "Open thread" }));
  await waitFor(() =>
    expect(first.onOpenThread).toHaveBeenCalledWith(
      "/spaces/mine/chat?conversation=ch-a&thread=thread-1",
    ),
  );
  expect(env.invoke.mock.calls.filter(([c]) => c === "thread_workspace_bind_session")).toHaveLength(
    0,
  );

  cleanup();
  env.scanBound = undefined;
  env.bindReply = {
    threadId: "thread-2",
    channelId: "ch-b",
    agentId: "agent-b",
    created: false,
  };
  const second = renderSection();
  fireEvent.click(screen.getByRole("button", { name: "Import sessions" }));
  fireEvent.click(screen.getByRole("button", { name: "Scan checkout" }));
  fireEvent.click(await screen.findByRole("button", { name: "Review Local work" }));
  fireEvent.click(await screen.findByRole("button", { name: "Continue in Misty" }));
  fireEvent.click(await screen.findByRole("button", { name: "Private agent" }));
  fireEvent.click(await screen.findByText("Codex Alpha"));
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));

  await screen.findByText(
    "This session already has a private thread with Codex Beta. Open it to continue.",
  );
  fireEvent.click(screen.getByRole("button", { name: "Open thread" }));
  await waitFor(() =>
    expect(second.onOpenThread).toHaveBeenCalledWith(
      "/spaces/mine/chat?conversation=ch-b&thread=thread-2",
    ),
  );
  expect(env.invoke.mock.calls.filter(([c]) => c === "thread_workspace_bind_session")).toHaveLength(
    1,
  );
});

it("refuses navigation on revoked access or mid-flight checkout unlink", async () => {
  env.validateReject = true;
  const first = renderSection();
  fireEvent.click(screen.getByRole("button", { name: "Import sessions" }));
  fireEvent.click(screen.getByRole("button", { name: "Scan checkout" }));
  fireEvent.click(await screen.findByRole("button", { name: "Review Local work" }));
  fireEvent.click(await screen.findByRole("button", { name: "Continue in Misty" }));
  fireEvent.click(await screen.findByRole("button", { name: "Private agent" }));
  fireEvent.click(await screen.findByText("Codex Alpha"));
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));
  await screen.findByRole("alert");
  expect(first.onOpenThread).not.toHaveBeenCalled();

  cleanup();
  env.validateReject = false;
  env.onBind = () => {
    env.byProjectId = {};
  };
  const second = renderSection();
  fireEvent.click(screen.getByRole("button", { name: "Import sessions" }));
  fireEvent.click(screen.getByRole("button", { name: "Scan checkout" }));
  fireEvent.click(await screen.findByRole("button", { name: "Review Local work" }));
  fireEvent.click(await screen.findByRole("button", { name: "Continue in Misty" }));
  fireEvent.click(await screen.findByRole("button", { name: "Private agent" }));
  fireEvent.click(await screen.findByText("Codex Alpha"));
  fireEvent.click(screen.getByRole("button", { name: "Import into Personal" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(second.onOpenThread).not.toHaveBeenCalled();
});
