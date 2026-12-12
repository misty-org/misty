import { useRef, useState } from "react";
import { BookOpen, Cpu, Hash, X } from "lucide-react";
import {
  ComposerDock,
  IconButton,
  PlaceChip,
  Surface,
  Text,
  homeChipsClass,
  notify,
} from "@misty/ui";
import { MistyComposer } from "@/features/agents";
import { useCoreChoices, useCoreModel } from "./home_choices";
import { defaultCoreModel } from "./home_options";
import { coreRelayRefusal, streamCoreCompletion } from "./home_relay";
import { coreConversation } from "./home_reply";
import {
  orchestratorAPI,
  type CoreActionResult,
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
  const markFreeOnly = useCoreChoices((state) => state.markFreeOnly);
  const [draft, setDraft] = useState("");
  const [sending, setSending] = useState(false);
  const [lastTurn, setLastTurn] = useState<{
    prompt: string;
    reply: string;
    actions: CoreActionResult[];
  } | null>(null);

  const handleSend = async () => {
    const content = draft.trim();
    if (!content || sending) return;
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
      setLastTurn({ prompt: content, reply: res.reply.content, actions });
      if (actions.length > 0) onMutated();
      setSending(false);
      return;
    }
    try {
      await answer(content);
    } finally {
      setSending(false);
    }
  };

  const answer = async (content: string) => {
    const history = await orchestratorAPI
      .listMessages(spaceId)
      .then((listed) => listed.messages ?? [])
      .catch(() => []);
    const messages = coreConversation(core, memories, history, content);
    setLastTurn({ prompt: content, reply: "", actions: [] });
    const show = (reply: string) => setLastTurn({ prompt: content, reply, actions: [] });
    let reply: string;
    try {
      reply = await streamCoreCompletion(llmModel, messages, show);
    } catch (error) {
      const refusal = coreRelayRefusal(error);
      if (refusal === "core_model_not_allowed") {
        markFreeOnly(spaceId);
        notify({
          message: "This account can use free models only, so Core switched to a free one.",
          tone: "error",
          action: { label: "Pick a model", onSelect: onOpenBrain },
        });
        if (llmModel === defaultCoreModel) {
          setLastTurn(null);
          return;
        }
        try {
          reply = await streamCoreCompletion(defaultCoreModel, messages, show);
        } catch (retryError) {
          setLastTurn(null);
          notifyFailure(retryError);
          return;
        }
      } else {
        setLastTurn(null);
        notifyFailure(error);
        return;
      }
    }
    const trimmed = reply.trim();
    if (!trimmed) {
      setLastTurn(null);
      notify({ message: `${core.name} didn't answer. Try again.`, tone: "error" });
      return;
    }
    show(trimmed);
    try {
      await orchestratorAPI.postReply(spaceId, trimmed);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not save Core's reply",
        tone: "error",
      });
    }
  };

  return (
    <ComposerDock className="agent-compose-area mx-auto w-full max-w-2xl">
      {lastTurn?.reply ? (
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
          {lastTurn.actions.length > 0 ? (
            <div className={homeChipsClass}>
              {lastTurn.actions.map((act, idx) => (
                <PlaceChip
                  key={`${act.kind}-${idx}`}
                  icon={act.kind === "channel" ? Hash : BookOpen}
                  label={act.label}
                  onClick={() => {
                    if (act.kind === "channel" && act.channel_id) {
                      onOpenChannel(act.channel_id);
                    } else if (act.kind === "memory") {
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
        textareaRef={textareaRef}
        attachments={[]}
        maxAttachments={0}
        onAddFiles={() => undefined}
        onRemoveAttachment={() => undefined}
        onSubmit={() => void handleSend()}
        busy={sending}
        disabled={sending}
        placeholder={`Ask ${core.name} anything`}
        items={[
          {
            id: "core-model",
            label: llmModel,
            icon: Cpu,
            priority: 1,
            shrink: true,
            onSelect: onOpenBrain,
          },
        ]}
        onError={(message) => notify({ message, tone: "error" })}
      />
    </ComposerDock>
  );
}

function notifyFailure(error: unknown) {
  notify({
    message:
      coreRelayRefusal(error) === "core_unavailable"
        ? "Your Misty server can't reach a model right now."
        : error instanceof Error
          ? error.message
          : "Could not reach Core",
    tone: "error",
  });
}
