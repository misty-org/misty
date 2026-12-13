import type { OrchestratorRunHost } from "@misty/sdk";
import { realtimeConnectionId } from "@/api/realtime/realtime_extras";
import { spacesAPI } from "@/features/spaces/api/api";
import {
  channelHostingAPI,
  decodeBody,
  resolveChannelDevice,
  threadAPI,
  type AgentSent,
  type ChannelDevice,
  type CoreTaskRef,
  type PersonBody,
  type ThreadPlace,
  type TurnBody,
} from "@/features/agents";
import { createPort } from "@/shared/lib/seams";

export interface HubRunSender {
  ownDeviceId(): Promise<string | null>;
  send(
    place: ThreadPlace,
    agentId: string,
    prompt: string,
    options: { targetDeviceId?: string; coreTask: CoreTaskRef },
  ): Promise<AgentSent | undefined>;
}

const defaultMobileHubRunSender: HubRunSender = {
  ownDeviceId: async () => null,
  async send(place, _agentId, prompt, options) {
    return threadAPI.send(place.spaceId, place.channelId, place.threadId, {
      body: { v: 1, text: prompt, coreTask: options.coreTask } as PersonBody,
      client_nonce: crypto.randomUUID(),
      connection_id: realtimeConnectionId() || "",
      ...(options.targetDeviceId ? { target_device_id: options.targetDeviceId } : {}),
    });
  },
};

export const hubRunSenderPort = createPort<HubRunSender>("hub-run-sender");

export interface HubStartRunResult {
  taskId?: string;
  channelId: string;
  channelName?: string;
  threadId: string | null;
  threadTitle?: string;
  agentId: string;
  device: { id: string; name: string; owner: string } | null;
  status: "started" | "queued" | "needs_device" | "waiting";
  readyDevices?: ChannelDevice[];
}

async function resolveAgentChannel(spaceId: string, channelId: string) {
  const { conversations } = await spacesAPI.conversations(spaceId);
  const conv = conversations.find((c) => c.id === channelId);
  if (!conv) {
    throw new Error(`Channel ${channelId} not found in Space ${spaceId}.`);
  }
  if (conv.kind !== "agent" || !conv.agent_id) {
    throw new Error(`Channel "${conv.title}" is not an agent channel.`);
  }
  return conv;
}

export interface HubRunHost extends Omit<OrchestratorRunHost, "startRun" | "channelDevices"> {
  channelDevices(input: { spaceId: string; channelId: string }): Promise<{
    default?: string;
    devices: Array<{ id: string; name: string; owner: string; ready: boolean; reason?: string }>;
  }>;
  startRun(input: {
    spaceId: string;
    channelId: string;
    prompt: string;
    threadId?: string;
    threadTitle?: string;
    deviceId?: string;
    requestedBy?: string;
    requestedByUserId?: string;
    taskId?: string;
  }): Promise<HubStartRunResult>;
}

export function createHubRunHost(): HubRunHost {
  return {
    async channelDevices({ spaceId, channelId }) {
      const result = await channelHostingAPI.devices(spaceId, channelId);
      return {
        ...(result.default_device_id ? { default: result.default_device_id } : {}),
        devices: result.devices.map((d) => ({
          id: d.id,
          name: d.name,
          owner: d.owner_name,
          ready: d.ready,
          ...(d.reason ? { reason: d.reason } : {}),
        })),
      };
    },

    async startRun({
      spaceId,
      channelId,
      prompt,
      threadId,
      threadTitle,
      deviceId,
      requestedBy,
      requestedByUserId,
      taskId,
    }) {
      const conv = await resolveAgentChannel(spaceId, channelId);
      const agentId = conv.agent_id!;
      const projectId = conv.project_id ?? "";

      const sender = hubRunSenderPort.maybe() ?? defaultMobileHubRunSender;
      const [devicesResult, ownDeviceId] = await Promise.all([
        channelHostingAPI.devices(spaceId, channelId).catch(() => ({ devices: [] as ChannelDevice[] })),
        sender.ownDeviceId().catch(() => null),
      ]);

      const decision = resolveChannelDevice(devicesResult, deviceId, ownDeviceId);
      if (decision.status === "needs_device") {
        return {
          channelId,
          channelName: conv.title,
          threadId: threadId ?? null,
          threadTitle,
          agentId,
          device: null,
          status: "needs_device",
          readyDevices: decision.readyDevices,
        };
      }

      // New thread by default unless threadId is explicitly provided.
      let resolvedThreadId = threadId;
      const cleanTitle = (threadTitle || prompt.split("\n")[0] || "Task").trim().slice(0, 200);
      if (!resolvedThreadId) {
        const created = await threadAPI.create(spaceId, channelId, {
          open: true,
          title: cleanTitle,
        });
        resolvedThreadId = created.id;
      }

      const place: ThreadPlace = {
        spaceId,
        channelId,
        projectId,
        agentId,
        threadId: resolvedThreadId,
      };
      const resolvedTaskId =
        taskId || `task_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
      const targetDevice = decision.status === "selected" ? decision.device : null;

      const sent = await sender.send(place, agentId, prompt, {
        ...(targetDevice ? { targetDeviceId: targetDevice.id } : {}),
        coreTask: {
          taskId: resolvedTaskId,
          coreSpaceId: spaceId,
          requestedBy: requestedBy || "",
          ...(requestedByUserId ? { requestedByUserId } : {}),
        },
      });

      const status: HubStartRunResult["status"] =
        decision.status === "none"
          ? "waiting"
          : sent?.lease
            ? "started"
            : "queued";

      return {
        taskId: resolvedTaskId,
        channelId,
        channelName: conv.title,
        threadId: resolvedThreadId,
        threadTitle: cleanTitle,
        agentId,
        device: targetDevice
          ? { id: targetDevice.id, name: targetDevice.name, owner: targetDevice.owner_name }
          : null,
        status,
      };
    },

    async runStatus({ spaceId, channelId, threadId }) {
      const { threads } = await threadAPI.list(spaceId, channelId);
      const thread = threads.find((t) => t.id === threadId);
      if (!thread) {
        return { channelId, threadId, status: "not_found" };
      }
      return {
        channelId,
        threadId,
        status: thread.lease_user_id ? "running" : thread.queued > 0 ? "queued" : "idle",
        leaseUserId: thread.lease_user_id,
        queued: thread.queued,
        lastSeq: thread.last_seq,
        updatedAt: thread.updated_at,
      };
    },

    async runRead({ spaceId, channelId, threadId, limit = 20 }) {
      const { messages } = await threadAPI.messages(
        spaceId,
        channelId,
        threadId,
        undefined,
        Math.min(Math.max(limit, 1), 100),
      );
      const decoded = messages.map((row) => {
        const base = {
          id: row.id,
          seq: row.seq,
          kind: row.kind,
          senderUserId: row.sender_user_id,
          createdAt: row.created_at,
        };
        if (row.kind === "person" || row.kind === "report") {
          const body = decodeBody<PersonBody>(row.body);
          return { ...base, text: body?.text ?? "[unreadable]", done: true };
        }
        if (row.kind === "agent") {
          const body = decodeBody<TurnBody>(row.body);
          if (body)
            return {
              ...base,
              runnerUserId: row.runner_user_id,
              text: body.message.content ?? "",
              done: body.done,
            };
          return { ...base, text: "[unreadable]", done: true };
        }
        return { ...base, text: "", done: true };
      });
      return { channelId, threadId, messages: decoded };
    },
  };
}
