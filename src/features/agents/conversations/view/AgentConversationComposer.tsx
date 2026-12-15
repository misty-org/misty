import type { Dispatch, ReactNode, RefObject, SetStateAction } from "react";
import { useEffect } from "react";
import { Download, Globe, Square } from "lucide-react";
import { MistyComposer } from "@/features/agents/conversations/composer/MistyComposer";
import type { useGlobalMistyAttachments } from "@/features/agents/conversations/composer/use_global_misty_attachments";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useMistyWhileShown } from "@/features/agents/conversations/state/use_misty_while_shown";
import type { AgentProfile } from "@/shared/schemas";
import {
  ComposerStatusRow,
  MenuItem,
  MessageComposerAction,
  PaneLoading,
  type ActionBarItem,
} from "@misty/ui";
import { ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";
import { GetReadyButton, useAgentReadiness } from "@/features/agents/kit/AgentReadiness";
import { EngineNextStep } from "@/features/agents/engines/EngineNextStep";
import { chooseEngineMode, type usePermissionMode } from "@/features/agents/plans/permission_mode";
import {
  modeFromCommand,
  resolveEngineMode,
  useEngineModes,
} from "@/features/agents/engines/engine_modes";
import type { useCollaborationComposer } from "@/features/agents/plans/use_collaboration_composer";
import { mistyEngine } from "@/features/agents/engines/engines_api";
import {
  BrowserChip,
  captureRegionFile,
  engineModeItem,
  modelEffortItem,
  vimItem,
  useEngineModels,
} from "@/features/agents/conversations/composer/controls/ComposerControls";
import { useComposerSuggestions } from "@/features/agents/conversations/composer/controls/ComposerSuggestions";
import {
  handleVimKey,
  useComposerVim,
} from "@/features/agents/conversations/composer/controls/composer_vim";
import { useChatFolder } from "@/features/agents/shared-folders/chat_folder";
import {
  useBrowserAttached,
  useBrowserAttachment,
  useChatChoices,
  useComposerChoices,
} from "@/features/agents/conversations/composer/controls/composer_choices";
import { ContextMeter } from "@/features/agents/conversations/composer/controls/ContextMeter";
import {
  useChatContextUsage,
  watchContextUsage,
} from "@/features/agents/conversations/composer/controls/context_usage";
import { usePromptHistoryNav } from "@/features/agents/conversations/composer/use_prompt_history_nav";

const engineNames: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
  grok: "Grok CLI",
  agy: "Antigravity",
};

export function AgentConversationComposer({
  agent,
  accountId,
  conversationId,
  setDraft,
  textareaRef,
  attachments,
  collaboration,
  permission,
  working,
  send,
  reportError,
  devicePicker,
  status,
  onStop,
  placeholder,
}: {
  agent?: AgentProfile;
  accountId: string;
  conversationId?: string;
  setDraft: Dispatch<SetStateAction<string>>;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  attachments: ReturnType<typeof useGlobalMistyAttachments>;
  collaboration: ReturnType<typeof useCollaborationComposer>;
  permission: ReturnType<typeof usePermissionMode>;
  working: boolean;
  send: () => void;
  reportError: (message: string) => void;
  devicePicker: ActionBarItem | null;
  status?: ReactNode;
  onStop?: () => void;
  placeholder?: string;
}) {
  const draft = useMistyWhileShown((state) => state.query);
  const engine = agent?.engine && agent.engine !== mistyEngine ? agent.engine : "";
  const modes = useEngineModes(engine || mistyEngine);
  const mode = resolveEngineMode(modes, permission, collaboration.mode === "plan");
  const planning = mode?.kind === "plans";
  const folder = useChatFolder(conversationId).folder;
  useEffect(() => {
    watchContextUsage();
    if (conversationId) void useComposerChoices.getState().load(accountId, conversationId);
  }, [accountId, conversationId]);
  const runIds = useMistyStore((state) =>
    (state.conversations.find((chat) => chat.id === conversationId)?.messages ?? [])
      .flatMap((message) => (message.invocationId ? [message.invocationId] : []))
      .join(" "),
  );
  const usage = useChatContextUsage(runIds ? runIds.split(" ") : []);
  const suggestions = useComposerSuggestions({
    text: draft,
    setText: setDraft,
    textareaRef,
    engine: engine || mistyEngine,
    folder,
    onAction: () => attachBrowser(true),
  });
  const history = usePromptHistoryNav({
    getText: () => textareaRef.current?.value ?? draft,
    setText: setDraft,
  });
  const readiness = useAgentReadiness(agent);
  const held = readiness.held;
  const engineName = ENGINE_NAMES[engine as EngineId] ?? engine;
  const disabled = !agent?.enabled || !accountId;
  const sendable = !disabled && !held;
  const sendIfReady = () => {
    if (!sendable) return;
    const picked = modeFromCommand(draft, modes, mode);
    if (picked === undefined) {
      send();
      return;
    }
    setDraft("");
    if (picked) void chooseEngineMode(conversationId, picked);
    else
      reportError(
        `${engineName || agent?.name || "This engine"} has no mode by that name. Pick one of ${modes
          .map((item) => item.label)
          .join(", ")}.`,
      );
  };
  const browserAttached = useBrowserAttached(conversationId);
  const attachBrowser = (attached: boolean) =>
    useBrowserAttachment.getState().set(conversationId, attached);
  const capture = async () => {
    try {
      const file = await captureRegionFile();
      if (file) await attachments.addFiles([file]);
    } catch (error) {
      reportError(error instanceof Error ? error.message : String(error));
    }
  };
  const choices = useChatChoices(conversationId);
  const vimOn = useComposerVim((s) => s.on);
  const vimMode = useComposerVim((s) => s.state.mode);
  const models = useEngineModels(engine);

  const items = [
    mode && mode.id !== resolveEngineMode(modes, "")?.id
      ? engineModeItem({ conversationId, modes, current: mode, disabled })
      : null,
    modelEffortItem({
      accountId,
      conversationId,
      engine,
      engineName: engineNames[engine],
      models,
      choices,
      disabled,
    }),
    devicePicker,
    vimItem({ on: vimOn, mode: vimMode }),
  ].filter((item): item is ActionBarItem => Boolean(item));

  const stop =
    working && onStop && !draft.trim() && !attachments.attachments.length ? (
      <MessageComposerAction label="Stop response" onClick={onStop}>
        <Square fill="currentColor" />
      </MessageComposerAction>
    ) : undefined;
  return (
    <>
      <MistyComposer
        className="agent-toolbar-composer"
        status={
          readiness.engineHeld && readiness.state !== "sign-in" ? (
            <>
              <ComposerStatusRow
                icon={Download}
                actions={
                  readiness.view.loading ? (
                    <PaneLoading label={`Checking ${engineName}`} row />
                  ) : (
                    <EngineNextStep
                      engine={engine as EngineId}
                      view={readiness.view}
                      state={readiness.state}
                    />
                  )
                }
              >
                {`${engineName} isn't installed`}
              </ComposerStatusRow>
              {status}
            </>
          ) : readiness.kitHeld ? (
            <>
              <ComposerStatusRow
                icon={Download}
                actions={<GetReadyButton missing={readiness.missing} />}
              >
                {readiness.kitLine}
              </ComposerStatusRow>
              {status}
            </>
          ) : (
            status
          )
        }
        value={draft}
        onChange={setDraft}
        textareaRef={textareaRef}
        attachments={attachments.attachments}
        maxAttachments={4}
        onAddFiles={attachments.addFiles}
        onRemoveAttachment={attachments.remove}
        onSubmit={sendIfReady}
        onError={reportError}
        onCapture={() => void capture()}
        popup={suggestions.popup}
        attachedChips={
          engine && browserAttached ? <BrowserChip onRemove={() => attachBrowser(false)} /> : null
        }
        addMenuItems={
          engine ? (
            <>
              <MenuItem
                icon={Globe}
                label="Misty's browser"
                disabled={browserAttached}
                reason={browserAttached ? "Already attached to this message" : undefined}
                onSelect={() => attachBrowser(true)}
              />
            </>
          ) : null
        }
        onKeyDown={(e) => {
          if (suggestions.onKeyDown(e)) {
            e.preventDefault();
            return;
          }
          if (handleVimKey(e, textareaRef, setDraft)) return;
          if (history.handleKeyDown(e)) return;
          if (e.key === "Tab" && e.shiftKey && !e.altKey && !e.metaKey && !e.ctrlKey) {
            e.preventDefault();
            if (modes.length > 1 && mode) {
              const next = modes[(modes.indexOf(mode) + 1) % modes.length];
              void chooseEngineMode(conversationId, next);
            }
            return;
          }
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            useComposerVim.getState().reset();
            if (!attachments.attachments.some((a) => a.state !== "ready")) sendIfReady();
          }
        }}
        placeholder={
          placeholder ?? `${planning ? "Plan with" : "Message"} ${agent?.name || "Misty"}`
        }
        disabled={disabled}
        sendBlocked={!sendable}
        items={items}
        end={<ContextMeter usage={usage} engine={engine || mistyEngine} />}
        sendControl={stop}
      />
    </>
  );
}
