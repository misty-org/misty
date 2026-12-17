// Shared mock host for private CLI request and worktree tests.
import { beforeEach, vi } from "vitest";
import { threadDraftKey } from "@/features/agents/conversations/composer/prompt_stash";
const host = vi.hoisted(() => ({
  history: vi.fn(),
  account: "me",
  window: "w",
  profile: "p",
  generation: 4,
  space: "s",
  device: "local",
  installed: true,
  images: true,
  capability: true as boolean | undefined,
  comparisonFiles: true as boolean | undefined,
  agent: {
    id: "a",
    enabled: true,
    engine: "codex",
    owner_user_id: "me",
    space_id: "s",
    project_id: "project",
    instructions: "Be brief.",
    name: "Ada",
  },
  target: {
    id: "other",
    enabled: true,
    engine: "claude",
    owner_user_id: "me",
    space_id: "s",
    project_id: "p",
    instructions: "Check the result.",
    name: "Kit",
  },
  list: vi.fn(),
  channels: vi.fn(),
  launch: vi.fn(),
  worktree: vi.fn(),
  models: vi.fn(),
  nativeModels: vi.fn(),
  routing: vi.fn(),
  claudeEnabled: true,
  editsOnly: false,
  checkout: vi.fn(),
  revision: vi.fn(),
  branches: vi.fn(),
  requirements: vi.fn(),
  cancel: vi.fn(),
  follow: vi.fn(),
  detach: vi.fn(),
  documents: new Map<string, string>(),
  active: { accountId: "me", conversations: [], threadDrafts: {} as Record<string, string> },
}));
vi.mock("@/api/client/session", () => ({
  readAPISessionGeneration: () => host.generation,
  isAPISessionTransitioning: () => false,
  apiSessionInvalidEvent: "mock-session-invalid",
}));
vi.mock("@/shared/platform/mobile", () => ({ isMobileApp: () => false }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/app-windows", () => ({
  spaceWindow: () => ({ spaceId: host.space, key: host.window }),
  currentWindowId: () => host.window,
  currentProfile: () => ({ id: host.profile }),
  onSpaceWindowSwitch: () => () => {},
  useProfileWindowStore: { subscribe: () => () => {} },
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => host.account,
  isSignedIn: () => true,
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: {
    getState: () => ({ accountId: "me", agents: [host.agent, host.target] }),
  },
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: { getState: () => host.active },
}));
vi.mock("@/features/agents/conversations/state/local_chats", () => ({
  localDocuments: {
    swap: (account: string, kind: string, id: string, _old: unknown, row: string) =>
      host.documents.set([account, kind, id].join("/"), row),
    get: (account: string, kind: string, id: string) =>
      host.documents.get([account, kind, id].join("/")),
  },
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: { get: () => ({ conversations: host.channels }) },
  spaceProjects: async () => ({
    projects: [
      { id: "p", space_id: "s", role: "member", repository_url: "https://github.com/org/repo" },
    ],
  }),
}));
vi.mock("./thread_store", () => ({ useThreadStore: { getState: host.history } }));
vi.mock("./thread_api", () => ({ threadAPI: { list: host.list } }));
vi.mock("@/api/client/device_headers", () => ({
  readDeviceHeaders: async () => ({ "X-Misty-Device": "local" }),
}));
vi.mock("./channel_hosting", () => ({
  channelHostingAPI: { devices: host.routing },
  resolveChannelDevice: (result: { devices: unknown[] }) => ({
    status: "selected",
    device: result.devices[0],
  }),
  useChannelDevicesStore: {
    getState: () => ({
      pickedByChannel: { c: host.device },
      byChannel: {},
      localDeviceId: "local",
    }),
  },
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: vi.fn() }));
vi.mock("@/features/agents/engines/engine_run", () => ({ defaultEngineId: async () => "claude" }));
vi.mock("@/features/agents/engines/engines_api", () => ({
  mistyEngine: "misty",
  listEngines: async () =>
    ["claude", "codex"].map((id) => ({
      id,
      installed: host.installed,
      supportsImages: host.images,
      supportsPrivateAttachments: host.capability,
      supportsPrivateWorktrees: host.capability,
      supportsPrivateComparisonFiles: host.comparisonFiles,
      supportsPrivateScratch: host.capability,
      modes:
        host.editsOnly && id === "claude"
          ? [{ id: "auto", kind: "edits" }]
          : [
              { id: "manual", kind: "asks" },
              { id: "auto", kind: "edits" },
              { id: "plan", kind: "plans" },
            ],
    })),
  engineModels: async () => [],
  listEngineModels: host.models,
  usablePick: (_engine: string, _models: unknown, id: string) => id,
  modelNamed: () => undefined,
}));
vi.mock("@/features/agents/local_run", () => ({
  rememberRun: vi.fn(),
  readConversationState: async () => ({ permissionMode: "full-access" }),
  collaborationOf: () => ({ mode: "act" }),
  computerName: () => "Test Mac",
}));
vi.mock("@/features/agents/conversations/composer/controls/composer_choices", () => ({
  choicesForTurn: () => ({}),
  useChatChoices: () => ({ model: "one", effort: "low" }),
  takeBrowserAttachment: () => true,
}));
vi.mock("@/features/agents/conversations/composer/controls/engine_options", () => ({
  effectiveEffort: () => "",
}));
vi.mock("@/features/agents/runs/local-run/artifacts", () => ({ rememberArtifactRequest: vi.fn() }));
vi.mock("@/features/agents/runs/local-run/resolved_context", () => ({ resolveContext: () => [] }));
vi.mock("@/features/agents/runs/local-run/run_space", () => ({ runHomeSpace: vi.fn() }));
vi.mock("@/features/agents/runs/invocations/device_run_grants", () => ({
  withDeviceRunGrants: () => [],
}));
vi.mock("@/features/agents/personal/agent_home_space", () => ({ homeSpaceOf: () => "s" }));
vi.mock("@/features/agents/personal/project_names", () => ({ projectNames: {} }));
vi.mock("@/features/agents/plans/permission_mode", () => ({
  DEFAULT_PERMISSION_MODE: "full-access",
}));
vi.mock("@/features/agents/kit/agent_kit", () => ({
  kitOf: () => ({ mcp_servers: ["personal"] }),
}));
vi.mock("@/features/agents/now/teammates", () => ({ teammateClaimsNote: () => "private" }));
vi.mock("@/features/settings", () => ({ useSettingsStore: { getState: () => ({}) } }));
vi.mock("@/features/account/core", () => ({ useUserStore: { getState: () => ({}) } }));
vi.mock("@/features/computer-use/computer_use_attachment", () => ({
  takeComputerUseAttachment: () => true,
}));
vi.mock("@/native/invoke", () => ({
  invoke: async (command: string, args: unknown) => {
    if (command === "direct_apps_list") return [];
    if (command === "repository_pick_clone") return host.checkout(args);
    if (command === "repository_requirements") return host.requirements(args);
    if (command === "repo_git_branches") return host.branches(args);
    if (command === "repo_git_commits") return host.revision(args);
    if (command === "engine_models") return host.nativeModels(args);
    if (command === "engine_channels_list")
      return [
        { engine: "codex", enabled: true },
        { engine: "claude", enabled: host.claudeEnabled },
      ];
    if (command === "repository_thread_worktree") return host.worktree(args);
    if (command === "agent_run_start") return host.launch(args);
    throw new Error("Unexpected command " + command);
  },
}));
vi.mock("@/features/agents/agents_runtime", async () => {
  const { startLocalRun } = await import("@/features/agents/runs/local-run/start_run");
  return {
    runtimeAiAPI: { createInvocation: startLocalRun, cancelInvocation: host.cancel },
    subscribeAgentsInvocation: host.follow,
  };
});
const place = { agentId: "a", channelId: "c", spaceId: "s", projectId: "p", threadId: "t" };
const scope = threadDraftKey("me", place);
const channel = {
  id: "c",
  project_id: "p",
  kind: "agent",
  audience: "single",
  space_id: "s",
  agent_id: "a",
  created_by_user_id: "me",
  readable: true,
  permissions: ["messages.write"],
  participants: [{ user_id: "me" }],
};
const thread = { id: "t", space_id: "s", conversation_id: "c", maker_user_id: "me", members: [] };
beforeEach(() => {
  vi.resetAllMocks();
  host.documents.clear();
  Object.assign(host, {
    account: "me",
    space: "s",
    window: "w",
    profile: "p",
    generation: 4,
    installed: true,
    images: true,
    capability: true,
    comparisonFiles: true,
    device: "local",
  });
  host.claudeEnabled = true;
  host.editsOnly = false;
  host.agent.project_id = "project";
  host.target.instructions = "Check the result.";
  host.agent.engine = "codex";
  host.agent.owner_user_id = "me";
  host.list.mockResolvedValue({ threads: [thread] });
  host.channels.mockResolvedValue({ conversations: [channel] });
  host.requirements.mockResolvedValue({ git: true, clone: "/linked" });
  host.follow.mockReturnValue(host.detach);
});

export { host, place, scope, channel, thread };
