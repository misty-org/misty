import { beforeEach, expect, it, vi } from "vitest";
import type { MentionableAgent } from "@misty/live/spaces/messageList";
import { useBotsStore, type StoredBotRecord } from "@features/agents/sessions";
import type { SpaceMessage } from "@features/spaces/api/dto/entities";
import { startBotMentions } from "./mentionRuns";
import { mentionedAgents } from "./mentionedAgents";

const mocks = vi.hoisted(() => ({ ask: vi.fn(), notify: vi.fn(), open: vi.fn() }));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));
vi.mock("@misty/agent-kit/bots/botMentions", () => ({ askBotAboutMention: mocks.ask }));
vi.mock("@shared/lib/openRoute", () => ({ requestOpenRoute: mocks.open }));

const agent = (agent_id: string, owner_user_id = "me") =>
  ({ agent_id, agent_name: agent_id, owner_user_id }) as MentionableAgent;
const mention = (agent_id: string) => ({ type: "mention" as const, agent_id, label: agent_id });
const message = (...content: SpaceMessage["content"]) =>
  ({
    id: "m1",
    space_id: "s1",
    conversation_id: "c1",
    thread_root_id: "root",
    content,
  }) as SpaceMessage;
const place = {
  channel: "#general",
  agents: [agent("scout"), agent("theirs", "ada")],
  userId: "me",
};

beforeEach(() => {
  vi.clearAllMocks();
  const scout = { botId: "scout", name: "Scout", defaultDeviceId: "mini" };
  useBotsStore.setState({ botsById: { scout: scout as StoredBotRecord } });
  mocks.ask.mockResolvedValue({ chatId: "chat1" });
});

it("names each agent once, and three at most", () => {
  const many = ["a", "b", "c", "d"].map((id) => agent(id));
  const spans = [...many, many[0]!].map((item) => mention(item.agent_id));
  expect(mentionedAgents(spans, many).map((item) => item.agent_id)).toEqual(["a", "b", "c"]);
});

it("has the person's own Bot prepare an answer to the message that was sent", async () => {
  await startBotMentions(
    message(mention("scout"), { type: "text", text: " what changed?" }),
    place,
  );
  expect(mocks.ask).toHaveBeenCalledTimes(1);
  expect(mocks.ask.mock.calls[0]!.slice(2)).toEqual([
    { id: "scout", name: "Scout", default_device_id: "mini" },
    {
      spaceId: "s1",
      channel: "#general",
      messageId: "m1",
      conversationId: "c1",
      threadOf: "root",
      text: "@scout what changed?",
    },
  ]);
  mocks.notify.mock.calls[0]![0].action.onSelect();
  expect(mocks.open).toHaveBeenCalledWith("/bots?bot=scout&chat=chat1");
});

it("never starts anyone else's Bot, or anything for a message that names none", async () => {
  await startBotMentions(message(mention("theirs")), place);
  await startBotMentions(message({ type: "text", text: "@scout" }), place);
  expect(mocks.ask).not.toHaveBeenCalled();
});

it("says so when a Bot couldn't start", async () => {
  mocks.ask.mockRejectedValue(new Error("Scout has no computer. Choose one in its settings."));
  await startBotMentions(message(mention("scout")), place);
  expect(mocks.notify).toHaveBeenCalledWith(
    expect.objectContaining({ tone: "error", message: expect.stringContaining("no computer") }),
  );
});
