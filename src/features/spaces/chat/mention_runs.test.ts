import { beforeEach, describe, it, expect, vi } from "vitest";
import { useBotsStore } from "@/features/sessions/bots_store";
import {
  beginTeamHandoff,
  openBotHandoff,
  runPrivateRequest,
  usePrivateRequests,
  editRequest,
  currentOwner,
} from "./mention_runs";
import { mentionedAgents } from "./mentioned_agents";

const m = vi.hoisted(() => ({
  session: 1,
  user: "me",
  space: "s1",
  profile: "profile",
  window: "window",
  engines: vi.fn(),
  kit: vi.fn(),
  open: vi.fn(),
  notify: vi.fn(),
  missing: vi.fn(),
  agentReply: vi.fn(),
}));
vi.mock("@misty/ui", () => ({ notify: m.notify }));
vi.mock("@/api/client/session", () => ({ readAPISessionGeneration: () => m.session }));
vi.mock("@/features/app-windows", () => ({
  spaceWindow: () => ({ spaceId: m.space }),
  useProfileWindowStore: { getState: () => ({ profile: { id: m.profile }, windowId: m.window }) },
}));
vi.mock("@/features/spaces/list/use_spaces_store", () => ({
  useSpacesStore: { getState: () => ({ spaces: [{ id: "s1" }] }) },
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: m.open }));
vi.mock("@/features/spaces/api/api", () => ({ spacesAPI: { agentReply: m.agentReply } }));
vi.mock("@/features/agents", () => ({
  agentAccountId: () => m.user,
  runOnEngine: m.engines,
  watchTurnItems: vi.fn(),
  usePersonalAgentsStore: {
    getState: () => ({
      accountId: m.user,
      agents: [{ id: "scout", enabled: true, space_id: "s1", engine: "claude" }],
    }),
  },
  computerKit: m.kit,
  missingKit: m.missing,
  kitOf: () => ({}),
  missingKitLine: () => "Needs Linear on this device",
}));

const scout = { agent_id: "scout", agent_name: "Scout", owner_user_id: "bo" };
const input = {
  agent: scout,
  sender: "me",
  spaceId: "s1",
  channelName: "#general",
  conversationId: "channel",
  text: "@Scout summarize launch",
};
const draft = () => Object.values(usePrivateRequests.getState().entries)[0]!;
beforeEach(() => {
  vi.clearAllMocks();
  Object.assign(m, { session: 1, user: "me", space: "s1", profile: "profile", window: "window" });
  m.engines.mockResolvedValue({ text: "@Scout finished!", runId: "run" });
  m.missing.mockReturnValue([]);
  m.kit.mockResolvedValue({});
  useBotsStore.setState({
    account: "me",
    hydrated: true,
    botsById: {
      "bot-1": {
        botId: "bot-1",
        account: "me",
        name: "BuildBot",
        avatar: null,
        deviceId: "dev-1",
        deviceName: "mac-mini",
        locationOverride: null,
        provider: "claude",
        model: "",
        instructions: "",
        sessionId: "sess-1",
        archived: false,
        createdAt: 1,
        updatedAt: 10,
      },
    },
  });
  usePrivateRequests.setState({ entries: {} });
});
describe("private Team mention", () => {
  it("deduplicates agents and offers at most three deliberate choices", () => {
    const many = ["a", "b", "c", "d"].map((id) => ({ agent_id: id, agent_name: id }));
    const spans = [...many, many[0]].map((item) => ({
      type: "mention" as const,
      agent_id: item.agent_id,
      label: item.agent_name,
    }));
    expect(mentionedAgents(spans, many).map((a) => a.agent_id)).toEqual(["a", "b", "c"]);
  });
  it("never runs on realtime echo, route load or draft creation", async () => {
    beginTeamHandoff(input);
    const row = draft();
    const detail = {
      event: {
        type: "message.created",
        payload: {
          message: {
            id: "m1",
            space_id: "s1",
            sender_user_id: "me",
            client_nonce: "client_1",
            content: [{ type: "mention", ...scout }],
          },
        },
      },
    };
    window.dispatchEvent(new CustomEvent("misty:space-message-event", { detail }));
    beginTeamHandoff(input);
    expect(Object.values(usePrivateRequests.getState().entries)).toHaveLength(1);
    expect(m.open).toHaveBeenCalledWith(`/work?handoff=${row.id}&space=s1`, false);
    expect(m.engines).not.toHaveBeenCalled();
    expect(m.agentReply).not.toHaveBeenCalled();
  });
  it("stages Bot mentions for review and routes by stable botId via useBotsStore on confirmation", () => {
    beginTeamHandoff({
      ...input,
      agent: { agent_id: "bot-1", agent_name: "BuildBot", kind: "bot" },
      text: "@BuildBot deploy staging",
    });
    const row = draft();
    expect(row).toMatchObject({
      status: "draft",
      prompt: "@BuildBot deploy staging",
      agent: { agent_id: "bot-1", agent_name: "BuildBot", kind: "bot" },
    });
    expect(m.open).toHaveBeenCalledWith(`/work?handoff=${row.id}&space=s1`, false);
    expect(m.engines).not.toHaveBeenCalled();

    expect(openBotHandoff(row)).toBe(true);
    expect(m.open).toHaveBeenLastCalledWith("/work?workspace=bot%3Abot-1", false);
  });
  it("uses only reviewed text on one local run and leaves the answer private even with another mention", async () => {
    beginTeamHandoff(input);
    editRequest(draft(), "prompt", "only this");
    await Promise.all([runPrivateRequest(draft().id), runPrivateRequest(draft().id)]);
    await runPrivateRequest(draft().id);
    expect(m.engines).toHaveBeenCalledTimes(1);
    expect(m.engines.mock.calls[0][0]).toMatchObject({
      prompt: "only this",
      spaceId: "s1",
      agent: { id: "scout", engine: "claude" },
    });
    expect(JSON.stringify(m.engines.mock.calls[0][0])).not.toContain("summarize launch");
    expect(m.engines.mock.calls[0][0]).not.toHaveProperty("conversationId");
    expect(draft()).toMatchObject({ result: "@Scout finished!", status: "review" });
    expect(m.agentReply).not.toHaveBeenCalled();
  });
  it.each([{ profile: "elsewhere" }, { window: "other" }, { user: "other" }, { session: 2 }])(
    "won’t resume in another scope %s",
    async (other) => {
      beginTeamHandoff(input);
      Object.assign(m, other);
      expect(currentOwner(draft())).toBe(false);
      await runPrivateRequest(draft().id);
      expect(m.engines).not.toHaveBeenCalled();
    },
  );
  it("rechecks identity when computer kit returns", async () => {
    beginTeamHandoff(input);
    m.kit.mockImplementationOnce(async () => {
      m.user = "other";
      return {};
    });
    await runPrivateRequest(draft().id);
    expect(m.engines).not.toHaveBeenCalled();
  });
  it("refuses missing dependencies before running", async () => {
    beginTeamHandoff(input);
    m.missing.mockReturnValue([{}]);
    await runPrivateRequest(draft().id);
    expect(draft().error).toContain("Needs Linear");
    expect(m.engines).not.toHaveBeenCalled();
  });
  it("keeps the prompt on failure and never posts an error to the chat", async () => {
    beginTeamHandoff(input);
    m.engines.mockRejectedValueOnce("No engine");
    await runPrivateRequest(draft().id);
    expect(draft()).toMatchObject({ status: "draft", error: "No engine", prompt: input.text });
    expect(m.agentReply).not.toHaveBeenCalled();
  });
});
