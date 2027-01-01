// What this computer and the server hold in the speed page: one account with long chats in Build, with a Bot and
// in a Space. It is the same on every run.
import type { StoredBotRecord } from "@features/agents/sessions";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";

export const account = {
  id: "me",
  username: "me",
  email: "me@example.test",
  lastUsedAt: "2027-01-01T00:00:00Z",
};
export const folder = "/Users/me/shop";
export const spaceId = "space-1";
const day = Date.parse("2026-12-01T09:00:00Z");
const at = (minutes: number) => new Date(day + minutes * 60_000).toISOString();

const turnsInAChat = 100;
const messagesInAChannel = 50;

export const answer = (
  turn: number,
) => `I looked at **step ${turn}** and changed how the cart adds things up.

- \`src/cart/total.ts\` keeps cents, so nothing is rounded twice
- the discount is taken off *before* the tax, as in [the spec](https://example.test/spec)
- a test covers an empty cart

\`\`\`ts
export function total(items: Item[], discount = 0) {
  const sum = items.reduce((cents, item) => cents + item.price * item.count, 0);
  return Math.round((sum - discount) * ${1 + turn / 100});
}
\`\`\`

The suite passes. What is left is the receipt, which still shows the old number until it is opened again.`;

/** A chat's turns, each with a request, two steps and an answer. */
export const turnsOf = (chat: string): ConversationTurn[] =>
  Array.from({ length: turnsInAChat }, (_, turn) => {
    const id = `run_${chat}_${turn}`;
    const event = (seq: number, kind: string, payload: Record<string, unknown>) => ({
      run_id: id,
      seq,
      kind,
      timestamp: at(turn * 10 + seq),
      payload,
    });
    const command = (step: number, line: string) => ({
      item: {
        id: `${id}_${step}`,
        threadId: chat,
        turnId: id,
        ordinal: step,
        status: "completed",
        type: "command",
        command: line,
        cwd: folder,
        output: "ok\n",
        outputTruncated: false,
        exitCode: 0,
        failedOutput: false,
      },
    });
    return {
      run: {
        id,
        owner_user_id: account.id,
        actor_kind: "human",
        session_id: chat,
        workspace_id: chat,
        prompt: `Please look at step ${turn} of the cart and fix what is wrong with it.`,
        created_at: at(turn * 10),
      },
      events: [
        event(1, "accepted", {}),
        event(2, "item", command(1, "npm test -- cart")),
        event(3, "item", command(2, "git diff --stat")),
        event(4, "text_delta", { delta: answer(turn) }),
        event(5, "completed", {}),
      ],
      nextSeq: 6,
      status: "completed",
    } as ConversationTurn;
  });

export const threads = ["bthr_first", "bthr_second", "bthr_third"].map((id, index) => ({
  id,
  folderId: "repo-shop",
  folderPath: folder,
  checkoutPath: folder,
  worktreeMode: "local",
  title: `Chat ${index + 1}`,
  customTitle: true,
  engine: "claude",
  started: true,
  createdAt: day + index,
  updatedAt: day + index,
}));

export const repository = {
  id: "repo-shop",
  name: "shop",
  path: folder,
  isGit: true,
  executionHostId: "local",
  addedAt: day,
};

export const sessions = threads.map((thread) => ({
  sessionId: thread.id,
  account: account.id,
  workspaceId: thread.id,
  workspaceName: thread.title,
  checkoutId: "main",
  activeDeviceId: "local",
  ownerLeaseEpoch: 1,
  agentName: thread.title,
  provider: "claude",
  model: "",
  status: "idle",
  statusDetail: "",
  archived: false,
  createdAt: day,
  lastActivityAt: day,
  bindings: [],
}));

export const bot = {
  botId: "bot_scout",
  account: account.id,
  name: "Scout",
  avatar: null,
  deviceId: "local",
  deviceName: "This computer",
  provider: "claude",
  model: "",
  instructions: "Keep the tests green.",
  sessionId: "bconv_scout",
  archived: false,
  createdAt: day,
  updatedAt: day,
} satisfies Partial<StoredBotRecord>;

export const engines = [
  {
    id: "claude",
    name: "Claude Code",
    installed: true,
    version: "2.0.0",
    supportsImages: true,
    supportsMcp: true,
    supportsWebSearch: true,
    supportsEffort: true,
    modes: [],
  },
];

const person = (index: number) => ({
  id: index % 3 ? "ana" : "me",
  name: index % 3 ? "Ana" : "me",
});

export const messages = Array.from({ length: messagesInAChannel }, (_, index) => ({
  seq: index + 1,
  id: `message-${index}`,
  space_id: spaceId,
  sender_user_id: person(index).id,
  sender_name: person(index).name,
  sender_kind: "person",
  content: [
    {
      type: "text",
      text: `Message ${index}: the **receipt** is next, see \`total.ts\` and say what you think.`,
    },
  ],
  created_at: at(index * 7),
})).reverse();

export const space = {
  id: spaceId,
  owner_user_id: account.id,
  name: "Shop",
  role: "owner",
  member_count: 2,
  pending_count: 0,
  is_shared: true,
  created_at: at(0),
  updated_at: at(0),
};

export const members = ["me", "ana"].map((id) => ({
  user_id: id,
  space_id: spaceId,
  username: id,
  name: id,
  email: `${id}@example.test`,
  role: id === "me" ? "owner" : "member",
  joined_at: at(0),
}));
