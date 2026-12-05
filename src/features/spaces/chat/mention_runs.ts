import { notify } from "@misty/ui";
import { apiRequest } from "@/api/client";
import { spacesAPI } from "@/features/spaces/api/api";
import { readDeviceHeaders } from "@/features/spaces/api/artifacts";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { SpaceEvent } from "@/features/spaces/api/dto/entities";
import {
  agentAccountId,
  aiSurfaceAPI,
  computerKit,
  desktopDeviceGrants,
  followAddress,
  fromSpace,
  getReady,
  kitOf,
  listPersonalAgents,
  missingKit,
  missingKitLine,
  spaceAgentsAPI,
  subscribeToAiInvocation,
  toolParts,
} from "@/features/agents";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { AgentProfile } from "@/shared/schemas";
import {
  buildMessageSpans,
  messageFromSpaceEvent,
  type MentionableAgent,
} from "./use_space_message_spans_store";

const maxAgents = 3;
const rememberedLimit = 500;
const contextMessages = 30;
const contextChars = 24000;
const ranMessages = new Set<string>();
const awaitingEcho = new Map<string, { agents: readonly MentionableAgent[]; senderId: string }>();

function remember<T>(store: Set<T> | Map<T, unknown>, limit: number) {
  if (store.size <= limit) return;
  const oldest = store.keys().next().value;
  if (oldest !== undefined) store.delete(oldest);
}

export function expectOwnMentions(
  clientNonce: string | undefined,
  agents: readonly MentionableAgent[] | undefined,
  senderId: string | undefined,
): void {
  if (!clientNonce || !senderId || !agents?.length) return;
  awaitingEcho.set(clientNonce, { agents, senderId });
  remember(awaitingEcho, rememberedLimit);
}

if (typeof window !== "undefined")
  window.addEventListener("misty:space-message-event", (event) => {
    const detail = (event as CustomEvent<{ event?: SpaceEvent }>).detail;
    if (detail?.event?.type !== "message.created") return;
    const message = messageFromSpaceEvent(detail.event);
    const waiting = message?.client_nonce ? awaitingEcho.get(message.client_nonce) : undefined;
    if (!message || !waiting) return;
    runOwnMentions(message, waiting.agents, waiting.senderId);
  });

type Span = SpaceMessage["content"][number];

const plainText = (spans: Span[]) =>
  spans
    .map((span) => (span.type === "text" ? (span.text ?? "") : span.label ? `@${span.label}` : ""))
    .join("")
    .trim();

export function mentionedAgents(
  spans: Span[],
  agents: readonly MentionableAgent[],
): MentionableAgent[] {
  const ids = [
    ...new Set(
      spans.flatMap((span) =>
        span.type === "mention" && "agent_id" in span && span.agent_id ? [span.agent_id] : [],
      ),
    ),
  ];
  return ids
    .flatMap((id) => {
      const agent = agents.find((item) => item.agent_id === id);
      return agent ? [agent] : [];
    })
    .slice(0, maxAgents);
}

async function agentFor(message: SpaceMessage, agent: MentionableAgent) {
  const mine = await listPersonalAgents(agentAccountId()).catch(() => [] as AgentProfile[]);
  const local = mine.find((item) => item.id === agent.agent_id);
  if (local) return { agent: local, stored: true };
  if (message.conversation_id) {
    const definition = await apiRequest<unknown>(
      `/spaces/${encodeURIComponent(message.space_id)}/conversations/${encodeURIComponent(message.conversation_id)}/agents/${encodeURIComponent(agent.agent_id)}`,
    ).catch(() => null);
    if (definition) {
      const { spaceAgentSchema } = await import("@/features/agents/api/space_agents_schema");
      const parsed = spaceAgentSchema.safeParse(definition);
      if (parsed.success) return { agent: fromSpace(parsed.data), stored: false };
    }
    return null;
  }
  const listed = await spaceAgentsAPI.list(message.space_id).catch(() => ({ agents: [] }));
  const found = listed.agents.find((item) => item.agent_id === agent.agent_id);
  return found ? { agent: fromSpace(found), stored: false } : null;
}

function line(message: SpaceMessage) {
  const who = message.agent?.name || message.sender_name || "Someone";
  return `${who}: ${plainText(message.content)}`;
}

async function conversationSoFar(message: SpaceMessage): Promise<string> {
  const { space_id: spaceId, conversation_id: conversationId, thread_root_id: rootId } = message;
  let earlier: SpaceMessage[] = [];
  let where = "the channel";
  if (rootId) {
    where = "this thread";
    const replies = await spacesAPI
      .threadReplies(spaceId, rootId)
      .then((body) => body.messages)
      .catch(() => [] as SpaceMessage[]);
    const around = await (
      conversationId
        ? spacesAPI.conversationMessages(spaceId, conversationId)
        : spacesAPI.messagesAround(spaceId, rootId)
    )
      .then((body) => body.messages)
      .catch(() => [] as SpaceMessage[]);
    const root = around.find((item) => item.id === rootId);
    earlier = [...(root ? [root] : []), ...replies];
  } else {
    earlier = await (
      conversationId
        ? spacesAPI.conversationMessages(spaceId, conversationId)
        : spacesAPI.messages(spaceId)
    )
      .then((body) => body.messages)
      .catch(() => [] as SpaceMessage[]);
  }
  const before = earlier
    .filter((item) => item.id !== message.id && item.seq <= message.seq)
    .sort((a, b) => a.seq - b.seq)
    .slice(-contextMessages)
    .map(line);
  let text = before.join("\n");
  if (text.length > contextChars) text = text.slice(text.length - contextChars);
  return text ? `Here is ${where} so far:\n${text}` : "";
}

function promptFor(message: SpaceMessage, agent: MentionableAgent, so: string) {
  const asker = message.agent?.name || message.sender_name || "Someone";
  return [
    so,
    `${asker} mentioned you (@${agent.agent_name}) and asked:\n${plainText(message.content)}`,
    "Reply to them as you would in a chat: what you did and what you found. Mention another agent with @ only when you need it to do something.",
  ]
    .filter(Boolean)
    .join("\n\n");
}

const fileName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

interface Answer {
  text: string;
  steps: string[];
  model: string;
  failed: boolean;
}

function answerOf(runId: string): Promise<Answer> {
  return new Promise((done) => {
    const answer: Answer = { text: "", steps: [], model: "", failed: false };
    const stop = subscribeToAiInvocation(followAddress(runId), {
      onEvent: (event) => {
        const loose = event as { type: string; model?: string | null };
        if (loose.type === "engine.model" && loose.model) answer.model = loose.model;
        if (event.type === "tool.completed" || event.type === "tool.failed") {
          const { verb, subject } = toolParts(event.toolName, false, event.args);
          const target = event.path ? fileName(event.path) : subject;
          const step = [verb, target].filter(Boolean).join(" ");
          answer.steps.push(event.type === "tool.failed" ? `${step} (failed)` : step);
        }
        if (event.type === "assistant.message") answer.text = event.text;
        if (event.type === "invocation.completed" || event.type === "invocation.canceled") {
          stop();
          done(answer);
        }
        if (event.type === "invocation.failed") {
          stop();
          done({ ...answer, failed: !answer.text, text: answer.text || event.error });
        }
      },
      onError: (error) => {
        stop();
        done({ ...answer, failed: !answer.text, text: answer.text || error.message });
      },
    });
  });
}

function isGroupDirect(message: SpaceMessage) {
  return Boolean(message.conversation_id);
}

async function answerOne(
  message: SpaceMessage,
  mentioned: MentionableAgent,
  agents: readonly MentionableAgent[],
  senderId: string,
) {
  const found = await agentFor(message, mentioned);
  if (!found?.agent.enabled) {
    notify({ message: `${mentioned.agent_name} isn't in this Space any more.`, tone: "error" });
    return;
  }
  const { agent, stored } = found;
  const here = await computerKit();
  const missing = missingKit(kitOf(agent), agent.engine ?? "", here);
  if (missing.length) {
    notify({
      message: `${agent.name} isn't ready on this computer. ${missingKitLine(missing, here)}.`,
      tone: "error",
      action: { label: "Get ready", onSelect: () => void getReady(missing, agent.engine ?? "") },
    });
    return;
  }
  const so = await conversationSoFar(message);
  try {
    const created = await aiSurfaceAPI.createInvocation({
      mode: "drawer",
      surfaceId: "space.chat",
      trigger: "message",
      prompt: promptFor(message, mentioned, so),
      context: [],
      agentId: agent.id,
      agentDefinition: stored ? undefined : agent,
      spaceId: message.space_id,
      memorySpaceId: message.space_id,
      memoryConversationId: isGroupDirect(message) ? message.conversation_id : undefined,
      executionMode: "user",
      deviceContexts: await desktopDeviceGrants().catch(() => []),
      idempotencyKey: `mention:${message.id}:${mentioned.agent_id}`,
    });
    const answer = await answerOf(created.invocationId);
    if (answer.failed || !answer.text.trim()) {
      notify({
        message: answer.text.trim()
          ? `${agent.name} couldn't finish: ${answer.text.trim()}`
          : `${agent.name} didn't answer.`,
        tone: "error",
      });
      return;
    }
    const reply = await spacesAPI.agentReply(
      message.space_id,
      message.conversation_id ?? "",
      {
        agent_id: mentioned.agent_id,
        reply_to_message_id: message.id,
        content: buildMessageSpans(answer.text.trim(), [], agents),
        steps: answer.steps.slice(0, 200),
        model: answer.model,
        client_nonce: `agent_${crypto.randomUUID()}`,
      },
      await readDeviceHeaders(),
    );
    runOwnMentions(reply.message, agents, senderId);
  } catch (error) {
    notify({
      message: `${agent.name} couldn't start: ${error instanceof Error ? error.message : String(error)}`,
      tone: "error",
    });
  }
}

export function runOwnMentions(
  message: SpaceMessage,
  agents: readonly MentionableAgent[] | undefined,
  senderId: string | undefined,
): void {
  if (message.client_nonce) awaitingEcho.delete(message.client_nonce);
  if (!hasTauriInternals() || !agents?.length) return;
  if (!senderId || message.sender_user_id !== senderId) return;
  if (ranMessages.has(message.id)) return;
  const mentioned = mentionedAgents(message.content, agents).filter(
    (agent) => agent.agent_id !== message.agent?.agent_id,
  );
  if (!mentioned.length) return;
  ranMessages.add(message.id);
  remember(ranMessages, rememberedLimit);
  for (const agent of mentioned) void answerOne(message, agent, agents, senderId);
}
