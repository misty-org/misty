import {
  CORE_SYSTEM_INSTRUCTIONS,
  CORE_TOOL_DEFINITIONS,
  type CoreToolDefinition,
} from "@misty/sdk";
import { spacesAPI } from "@/features/spaces/api/api";
import { spaceAgentsAPI, type ChannelDevice } from "@/features/agents";
import { orchestratorAPI, type CoreStartedTask, type SpaceCoreMemory, type SpaceOrchestrator } from "./home_api";
import {
  streamCoreCompletionWithTools,
  type CoreChatMessage,
  type CoreCompletionResult,
  type CoreToolCall,
} from "./home_relay";
import { createOrchestratorRunHost, type CoreStartRunResult } from "./home_run_host";

export interface PendingChannelCreate {
  toolCallId: string;
  name: string;
  purpose: string;
  engine: "claude" | "codex" | "grok" | "agy";
}

export interface PendingDevicePick {
  toolCallId: string;
  channelId: string;
  channelName?: string;
  prompt: string;
  threadTitle?: string;
  threadId?: string;
  readyDevices: ChannelDevice[];
}

export interface CoreToolLoopResult {
  text: string;
  tasks: CoreStartedTask[];
  pendingChannelCreate?: PendingChannelCreate;
  pendingDevicePick?: PendingDevicePick;
  messages: CoreChatMessage[];
}

export interface CoreToolExecutorDeps {
  spaceId: string;
  requestedBy: string;
  listChannels: () => Promise<Array<{ id: string; title: string; kind: string; agent_id?: string | null; archived?: boolean }>>;
  channelDevices: (channelId: string) => Promise<{
    default?: string;
    devices: Array<{ id: string; name: string; owner: string; ready: boolean; reason?: string }>;
  }>;
  startRun: (input: {
    channelId: string;
    prompt: string;
    threadTitle?: string;
    threadId?: string;
    deviceId?: string;
    requestedBy: string;
  }) => Promise<CoreStartRunResult>;
  runStatus: (input: { channelId: string; threadId: string }) => Promise<unknown>;
  runRead: (input: { channelId: string; threadId: string }) => Promise<unknown>;
  createAgentChannel: (input: {
    name: string;
    purpose: string;
    engine: "claude" | "codex" | "grok" | "agy";
  }) => Promise<{ channelId: string; name: string }>;
  listMemories: () => Promise<SpaceCoreMemory[]>;
  saveMemory: (input: { title: string; content: string; category?: string }) => Promise<SpaceCoreMemory>;
}

export function createDefaultCoreToolDeps(spaceId: string, requestedBy: string): CoreToolExecutorDeps {
  const runHost = createOrchestratorRunHost();
  return {
    spaceId,
    requestedBy,
    async listChannels() {
      const { conversations } = await spacesAPI.conversations(spaceId);
      return conversations.map((c) => ({
        id: c.id,
        title: c.title,
        kind: c.kind,
        agent_id: c.agent_id,
        archived: Boolean(c.archived_at),
      }));
    },
    channelDevices(channelId) {
      return runHost.channelDevices({ spaceId, channelId });
    },
    startRun(input) {
      return runHost.startRun({
        spaceId,
        channelId: input.channelId,
        prompt: input.prompt,
        threadTitle: input.threadTitle,
        threadId: input.threadId,
        deviceId: input.deviceId,
        requestedBy,
      });
    },
    runStatus({ channelId, threadId }) {
      return runHost.runStatus({ spaceId, channelId, threadId });
    },
    runRead({ channelId, threadId }) {
      return runHost.runRead({ spaceId, channelId, threadId });
    },
    async createAgentChannel({ name, purpose, engine }) {
      const slug =
        name
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, "-")
          .replace(/^-+|-+$/g, "")
          .slice(0, 48) || "agent";
      const suffix = Math.random().toString(36).slice(2, 8);
      const agentId = `${slug}-${suffix}`;
      await spaceAgentsAPI.put(spaceId, agentId, {
        name,
        role: purpose.slice(0, 140),
        description: purpose.slice(0, 500),
        instructions: purpose,
        icon: "",
        avatar: {},
        engine_id: engine,
        engine_model: "",
        reasoning_effort: "",
        origin: "orchestrator",
        revision: 0,
        skills: [],
        plugins: [],
        mcp_servers: [],
        connectors: [],
      });
      const created = await spacesAPI.createConversation(spaceId, name, {
        kind: "agent",
        agentId,
        audience: "space",
      });
      return { channelId: created.id, name: created.title };
    },
    async listMemories() {
      const { memories } = await orchestratorAPI.listMemories(spaceId);
      return memories ?? [];
    },
    saveMemory(input) {
      return orchestratorAPI.createMemory(spaceId, input);
    },
  };
}

export function coreToolsFor(core: SpaceOrchestrator): readonly CoreToolDefinition[] {
  return core.core_tools?.length ? core.core_tools : CORE_TOOL_DEFINITIONS;
}

export function corePromptFor(core: SpaceOrchestrator): string {
  const base = core.core_instructions?.trim() || CORE_SYSTEM_INSTRUCTIONS;
  const extra = [core.instructions?.trim(), core.context_text?.trim()].filter(Boolean).join("\n\n");
  return extra ? `${base}\n\n${extra}` : base;
}

function parseArgs(raw: string): Record<string, unknown> {
  try {
    const parsed = JSON.parse(raw || "{}");
    return parsed && typeof parsed === "object" ? (parsed as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

export async function runCoreToolLoop(options: {
  model: string;
  messages: CoreChatMessage[];
  tools: readonly CoreToolDefinition[];
  deps: CoreToolExecutorDeps;
  onText?: (text: string) => void;
  signal?: AbortSignal;
  maxRounds?: number;
  complete?: (
    model: string,
    messages: CoreChatMessage[],
    opts: { tools?: readonly CoreToolDefinition[]; onText?: (text: string) => void; signal?: AbortSignal },
  ) => Promise<CoreCompletionResult>;
}): Promise<CoreToolLoopResult> {
  const complete = options.complete ?? streamCoreCompletionWithTools;
  const maxRounds = options.maxRounds ?? 8;
  const conversation: CoreChatMessage[] = [...options.messages];
  const tasks: CoreStartedTask[] = [];
  let finalText = "";

  for (let round = 0; round < maxRounds; round += 1) {
    const res = await complete(options.model, conversation, {
      tools: options.tools,
      onText: options.onText,
      signal: options.signal,
    });
    finalText = res.text;

    if (!res.toolCalls.length) {
      if (res.text.trim()) {
        conversation.push({ role: "assistant", content: res.text });
      }
      return { text: finalText, tasks, messages: conversation };
    }

    conversation.push({
      role: "assistant",
      content: res.text || null,
      tool_calls: res.toolCalls,
    });

    for (const call of res.toolCalls) {
      const outcome = await executeSingleCoreTool(call, options.deps, tasks);
      if (outcome.pauseChannelCreate) {
        return {
          text: finalText || `Should I create a new #${outcome.pauseChannelCreate.name} agent channel?`,
          tasks,
          pendingChannelCreate: outcome.pauseChannelCreate,
          messages: conversation,
        };
      }
      if (outcome.pauseDevicePick) {
        return {
          text: finalText || "Which ready device should run this task?",
          tasks,
          pendingDevicePick: outcome.pauseDevicePick,
          messages: conversation,
        };
      }
      conversation.push({
        role: "tool",
        tool_call_id: call.id,
        name: call.function.name,
        content: JSON.stringify(outcome.result),
      });
    }
  }

  return { text: finalText, tasks, messages: conversation };
}

async function executeSingleCoreTool(
  call: CoreToolCall,
  deps: CoreToolExecutorDeps,
  tasks: CoreStartedTask[],
): Promise<{
  result?: unknown;
  pauseChannelCreate?: PendingChannelCreate;
  pauseDevicePick?: PendingDevicePick;
}> {
  const args = parseArgs(call.function.arguments);
  const str = (key: string) => (typeof args[key] === "string" ? (args[key] as string).trim() : "");

  try {
    switch (call.function.name) {
      case "channels_list": {
        const channels = await deps.listChannels();
        return { result: { channels: channels.filter((c) => !c.archived) } };
      }
      case "channel_devices": {
        const channelId = str("channelId");
        if (!channelId) return { result: { error: "channelId is required" } };
        return { result: await deps.channelDevices(channelId) };
      }
      case "run_start": {
        const channelId = str("channelId");
        const prompt = str("prompt");
        if (!channelId || !prompt) {
          return { result: { error: "channelId and prompt are required" } };
        }
        const started = await deps.startRun({
          channelId,
          prompt,
          threadTitle: str("threadTitle") || undefined,
          threadId: str("threadId") || undefined,
          deviceId: str("deviceId") || undefined,
          requestedBy: deps.requestedBy,
        });
        if (started.status === "needs_device" && started.readyDevices?.length) {
          return {
            pauseDevicePick: {
              toolCallId: call.id,
              channelId,
              channelName: started.channelName,
              prompt,
              threadTitle: started.threadTitle,
              threadId: str("threadId") || undefined,
              readyDevices: started.readyDevices,
            },
          };
        }
        if (started.threadId && started.status !== "needs_device") {
          tasks.push({
            taskId: started.taskId || started.threadId,
            channelId: started.channelId,
            channelName: started.channelName,
            threadId: started.threadId,
            threadTitle: started.threadTitle,
            device: started.device,
            status: started.status,
            requestedBy: deps.requestedBy,
          });
        }
        return {
          result: {
            threadId: started.threadId,
            device: started.device,
            status: started.status,
          },
        };
      }
      case "run_status": {
        return {
          result: await deps.runStatus({
            channelId: str("channelId"),
            threadId: str("threadId"),
          }),
        };
      }
      case "run_read": {
        return {
          result: await deps.runRead({
            channelId: str("channelId"),
            threadId: str("threadId"),
          }),
        };
      }
      case "agent_channel_create": {
        const name = str("name");
        const purpose = str("purpose");
        const rawEngine = str("engine");
        const engine = (
          ["claude", "codex", "grok", "agy"].includes(rawEngine) ? rawEngine : "claude"
        ) as PendingChannelCreate["engine"];
        if (!name || !purpose) {
          return { result: { error: "name and purpose are required" } };
        }
        return {
          pauseChannelCreate: {
            toolCallId: call.id,
            name,
            purpose,
            engine,
          },
        };
      }
      case "memory_list": {
        const memories = await deps.listMemories();
        return {
          result: {
            memories: memories.map((m) => ({
              id: m.id,
              title: m.title,
              content: m.content,
              category: m.category,
            })),
          },
        };
      }
      case "memory_save": {
        const title = str("title");
        const content = str("content");
        const category = str("category") || "general";
        if (!title || !content) return { result: { error: "title and content are required" } };
        const saved = await deps.saveMemory({ title, content, category });
        return { result: { id: saved.id, title: saved.title } };
      }
      default:
        return { result: { error: `Unknown tool: ${call.function.name}` } };
    }
  } catch (error) {
    return {
      result: { error: error instanceof Error ? error.message : String(error) },
    };
  }
}
