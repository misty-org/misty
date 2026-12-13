import { useRef, useState } from "react";
import { BookOpen, Cpu, Hash, Laptop, X } from "lucide-react";
import {
  Button,
  ComposerDock,
  IconButton,
  PlaceChip,
  Surface,
  Text,
  homeChipsClass,
  notify,
} from "@misty/ui";
import { MistyComposer, deviceDisplayLabel } from "@/features/agents";
import { useUserStore } from "@/features/account/core";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useCoreModel } from "./home_choices";
import { coreRelayRefusal, type CoreChatMessage } from "./home_relay";
import { coreConversation } from "./home_reply";
import {
  corePromptFor,
  coreToolsFor,
  createDefaultCoreToolDeps,
  runCoreToolLoop,
  type PendingChannelCreate,
  type PendingDevicePick,
} from "./core_tools";
import {
  orchestratorAPI,
  type CoreActionResult,
  type CoreStartedTask,
  type SpaceCoreMemory,
  type SpaceOrchestrator,
} from "./home_api";

export function CoreFloatingComposer({
  spaceId,
  core,
  memories,
  onOpenBrain,
  onOpenChannel,
  onOpenMemory,
  onMutated,
}: {
  spaceId: string;
  core: SpaceOrchestrator;
  memories: SpaceCoreMemory[];
  onOpenBrain: () => void;
  onOpenChannel: (channelId: string) => void;
  onOpenMemory: () => void;
  onMutated: () => void;
}) {
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const llmModel = useCoreModel(spaceId);
  const meName = useUserStore((state) => state.me?.username || state.me?.email || "You");
  const [draft, setDraft] = useState("");
  const [sending, setSending] = useState(false);
  const [lastTurn, setLastTurn] = useState<{
    prompt: string;
    reply: string;
    actions: CoreActionResult[];
    tasks: CoreStartedTask[];
    pendingChannelCreate?: PendingChannelCreate;
    pendingDevicePick?: PendingDevicePick;
    messages?: CoreChatMessage[];
  } | null>(null);

  const runLoop = async (
    prompt: string,
    messages: CoreChatMessage[],
    existingTasks: CoreStartedTask[] = [],
  ) => {
    const deps = createDefaultCoreToolDeps(spaceId, meName);
    const tools = coreToolsFor(core);
    setLastTurn({ prompt, reply: "", actions: [], tasks: existingTasks });
    const show = (reply: string) =>
      setLastTurn((prev) =>
        prev ? { ...prev, reply } : { prompt, reply, actions: [], tasks: existingTasks },
      );

    let loopResult;
    try {
      loopResult = await runCoreToolLoop({
        model: llmModel,
        messages,
        tools,
        deps,
        onText: show,
      });
    } catch (error) {
      setLastTurn(null);
      notifyFailure(error);
      return;
    }

    const allTasks = [...existingTasks, ...loopResult.tasks];
    const trimmed = loopResult.text.trim();
    setLastTurn({
      prompt,
      reply:
        trimmed ||
        (allTasks.length
          ? `Started ${allTasks.length} ${allTasks.length === 1 ? "task" : "tasks"}.`
          : ""),
      actions: [],
      tasks: allTasks,
      pendingChannelCreate: loopResult.pendingChannelCreate,
      pendingDevicePick: loopResult.pendingDevicePick,
      messages: loopResult.messages,
    });

    if (allTasks.length > 0) onMutated();

    if (!loopResult.pendingChannelCreate && !loopResult.pendingDevicePick && trimmed) {
      try {
        await orchestratorAPI.postReply(
          spaceId,
          trimmed,
          allTasks.length ? { tasks: allTasks } : undefined,
        );
      } catch (error) {
        notify({
          message: error instanceof Error ? error.message : "Could not save Core's reply",
          tone: "error",
        });
      }
    }
  };

  const handleSend = async () => {
    const content = draft.trim();
    if (!content || sending) return;
    if (!core.enabled) {
      notify({
        message: "Core is turned off for this Space. Turn it on in Core settings.",
        tone: "error",
        action: { label: "Open settings", onSelect: onOpenBrain },
      });
      return;
    }
    setSending(true);
    setDraft("");
    let res: Awaited<ReturnType<typeof orchestratorAPI.sendMessage>>;
    try {
      res = await orchestratorAPI.sendMessage(spaceId, content);
    } catch (error) {
      setDraft(content);
      notify({
        message: error instanceof Error ? error.message : "Could not reach Core",
        tone: "error",
      });
      setSending(false);
      return;
    }
    const actions = res.actions ?? [];
    if (res.reply) {
      setLastTurn({ prompt: content, reply: res.reply.content, actions, tasks: [] });
      if (actions.length > 0) onMutated();
      setSending(false);
      return;
    }
    try {
      const history = await orchestratorAPI
        .listMessages(spaceId)
        .then((listed) => listed.messages ?? [])
        .catch(() => []);
      const baseMessages = coreConversation(
        { ...core, instructions: corePromptFor(core) },
        memories,
        history,
        content,
      );
      await runLoop(content, baseMessages);
    } finally {
      setSending(false);
    }
  };

  const confirmChannelCreate = async (approve: boolean) => {
    const pending = lastTurn?.pendingChannelCreate;
    if (!pending || !lastTurn?.messages || sending) return;
    setSending(true);
    try {
      const deps = createDefaultCoreToolDeps(spaceId, meName);
      let toolResult: unknown;
      if (approve) {
        toolResult = await deps.createAgentChannel({
          name: pending.name,
          purpose: pending.purpose,
          engine: pending.engine,
        });
        onMutated();
      } else {
        toolResult = { cancelled: true, reason: "The requester declined creating a new channel." };
      }
      const nextMessages: CoreChatMessage[] = [
        ...lastTurn.messages,
        {
          role: "tool",
          tool_call_id: pending.toolCallId,
          name: "agent_channel_create",
          content: JSON.stringify(toolResult),
        },
      ];
      await runLoop(lastTurn.prompt, nextMessages, lastTurn.tasks);
    } catch (error) {
      notifyFailure(error);
    } finally {
      setSending(false);
    }
  };

  const pickDevice = async (deviceId: string) => {
    const pending = lastTurn?.pendingDevicePick;
    if (!pending || !lastTurn?.messages || sending) return;
    setSending(true);
    try {
      const deps = createDefaultCoreToolDeps(spaceId, meName);
      const started = await deps.startRun({
        channelId: pending.channelId,
        prompt: pending.prompt,
        threadTitle: pending.threadTitle,
        threadId: pending.threadId,
        deviceId,
        requestedBy: meName,
      });
      const addedTasks: CoreStartedTask[] =
        started.threadId && started.status !== "needs_device"
          ? [
              {
                taskId: started.taskId || started.threadId,
                channelId: started.channelId,
                channelName: started.channelName,
                threadId: started.threadId,
                threadTitle: started.threadTitle,
                device: started.device,
                status: started.status,
                requestedBy: meName,
              },
            ]
          : [];
      const nextMessages: CoreChatMessage[] = [
        ...lastTurn.messages,
        {
          role: "tool",
          tool_call_id: pending.toolCallId,
          name: "run_start",
          content: JSON.stringify({
            threadId: started.threadId,
            device: started.device,
            status: started.status,
          }),
        },
      ];
      await runLoop(lastTurn.prompt, nextMessages, [...lastTurn.tasks, ...addedTasks]);
    } catch (error) {
      notifyFailure(error);
    } finally {
      setSending(false);
    }
  };

  const openThread = (channelId: string, threadId: string) => {
    requestOpenRoute(`/spaces/${spaceId}/channels/${channelId}/threads/${threadId}`);
    onOpenChannel(channelId);
  };

  return (
    <ComposerDock className="agent-compose-area mx-auto w-full max-w-2xl">
      {lastTurn &&
      (lastTurn.reply ||
        lastTurn.tasks.length > 0 ||
        lastTurn.pendingChannelCreate ||
        lastTurn.pendingDevicePick) ? (
        <Surface
          tone="card"
          edge="hairline"
          radius="xl"
          className="mb-2 flex w-full flex-col gap-2 px-4 py-3"
        >
          <div className="flex items-start justify-between gap-3">
            <Text size="body" tone="bright" className="whitespace-pre-wrap">
              {lastTurn.reply}
            </Text>
            <IconButton
              label="Dismiss reply"
              variant="quiet"
              size="sm"
              onClick={() => setLastTurn(null)}
            >
              <X aria-hidden="true" />
            </IconButton>
          </div>
          {lastTurn.tasks.length > 0 ? (
            <div className="flex flex-col gap-1.5">
              {lastTurn.tasks.map((task) => (
                <Button
                  key={task.taskId}
                  type="button"
                  variant="secondary"
                  size="sm"
                  justify="between"
                  onClick={() => openThread(task.channelId, task.threadId)}
                  className="w-full text-left"
                >
                  <Text size="meta" weight="medium" className="min-w-0 flex-1">
                    #{task.channelName || "channel"}, {task.threadTitle || "Thread"}
                  </Text>
                  <Text size="caption" tone="muted" className="shrink-0">
                    {task.requestedBy},{" "}
                    {task.device ? `${task.device.owner}'s ${task.device.name}` : task.status},{" "}
                    {task.status}
                  </Text>
                </Button>
              ))}
            </div>
          ) : null}
          {lastTurn.pendingDevicePick ? (
            <div className="flex flex-col gap-2 rounded-lg border border-border/60 bg-muted/20 p-2.5">
              <Text size="meta" tone="muted">
                Choose a ready device for #{lastTurn.pendingDevicePick.channelName || "channel"}:
              </Text>
              <div className="flex flex-wrap gap-1.5">
                {lastTurn.pendingDevicePick.readyDevices.map((device) => (
                  <Button
                    key={device.id}
                    type="button"
                    size="sm"
                    variant="secondary"
                    icon={Laptop}
                    disabled={sending}
                    onClick={() => void pickDevice(device.id)}
                  >
                    {deviceDisplayLabel(device)}
                  </Button>
                ))}
              </div>
            </div>
          ) : null}
          {lastTurn.pendingChannelCreate ? (
            <div className="flex items-center justify-between gap-3 rounded-lg border border-border/60 bg-muted/20 px-3 py-2">
              <div className="min-w-0 flex flex-col">
                <Text size="meta" weight="medium">
                  Create #{lastTurn.pendingChannelCreate.name} ({lastTurn.pendingChannelCreate.engine})
                </Text>
                <Text size="meta" tone="muted">
                  {lastTurn.pendingChannelCreate.purpose}
                </Text>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                <Button
                  type="button"
                  size="sm"
                  variant="quiet"
                  disabled={sending}
                  onClick={() => void confirmChannelCreate(false)}
                >
                  Cancel
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="primary"
                  disabled={sending}
                  onClick={() => void confirmChannelCreate(true)}
                >
                  Create channel
                </Button>
              </div>
            </div>
          ) : null}
          {lastTurn.actions.length > 0 ? (
            <div className={homeChipsClass}>
              {lastTurn.actions.map((action, index) => (
                <PlaceChip
                  key={`${action.kind}-${index}`}
                  icon={action.kind === "channel" ? Hash : BookOpen}
                  label={action.label}
                  onClick={() => {
                    if (action.kind === "channel" && action.channel_id) {
                      onOpenChannel(action.channel_id);
                    } else if (action.kind === "memory") {
                      onOpenMemory();
                    }
                  }}
                />
              ))}
            </div>
          ) : null}
        </Surface>
      ) : null}

      <MistyComposer
        value={draft}
        onChange={setDraft}
        onSubmit={() => void handleSend()}
        placeholder={
          core.enabled ? `Talk to ${core.name}...` : `${core.name} is off — turn on in settings`
        }
        attachments={[]}
        maxAttachments={0}
        onAddFiles={() => undefined}
        onRemoveAttachment={() => undefined}
        disabled={sending}
        busy={sending}
        textareaRef={textareaRef}
        items={[
          {
            id: "brain",
            icon: Cpu,
            label: shortModelName(llmModel),
            priority: 90,
            onSelect: onOpenBrain,
          },
        ]}
      />
    </ComposerDock>
  );
}

function notifyFailure(error: unknown) {
  const refusal = coreRelayRefusal(error);
  const message =
    refusal === "core_unavailable"
      ? "Core isn't configured on this server (missing provider key)."
      : refusal === "core_model_not_allowed"
        ? "Core requires a paid plan with remaining allowance."
        : error instanceof Error
          ? error.message
          : "Could not reach Core";
  notify({ message, tone: "error" });
}

function shortModelName(model: string): string {
  const parts = model.split("/");
  return parts[parts.length - 1] || model;
}
