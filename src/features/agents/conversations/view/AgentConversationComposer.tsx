import {
  useComposerControlsShortcuts,
  type LatestQueueEdit,
} from "@/features/agents/conversations/composer/use_composer_controls_shortcuts";
import type { Dispatch, ReactNode, RefObject, SetStateAction } from "react";
import { useChatOptions } from "@/features/settings/chat_options";
import { useEffect, useState } from "react";
import { useWindowSnapshot } from "@/features/agents/channel-threads/WindowSnapshot";
import { usePrivateComposer } from "./PrivateComposer";
import { useChannelDevicesStore } from "@/features/agents/channel-threads/channel_hosting";
import {
  attachmentAccess,
  selectedOtherDevice,
  supportsFileReview,
} from "@/features/agents/channel-threads/attachment_access";
import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";
import { BookmarkPlus, Globe, Square } from "lucide-react";
import {
  readThreadDraft,
  type PromptStashEntry,
} from "@/features/agents/conversations/composer/prompt_stash";
import { useComposerStopShortcut } from "@/features/agents/conversations/composer/use_composer_stop_shortcut";
import { usePromptStash } from "@/features/agents/conversations/composer/use_prompt_stash";
import { composeReply } from "./reply_quote";
import { maxMistyDraftAttachments } from "@/features/agents/conversations/composer/misty_image_values";
import { SaveLocalDraftItem } from "@/features/agents/conversations/composer/SaveLocalDraftItem";
import { MistyComposer } from "@/features/agents/conversations/composer/MistyComposer";
import { DraftDictation } from "@/features/agents/conversations/composer/DraftDictation";
import { useChatShown } from "@/features/agents/conversations/state/chat_shown";
import { isMobileApp } from "@/shared/platform/mobile";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { useGlobalMistyAttachments } from "@/features/agents/conversations/composer/use_global_misty_attachments";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useMistyWhileShown } from "@/features/agents/conversations/state/use_misty_while_shown";
import type { AgentProfile } from "@/shared/schemas";
import {
  composerRequiresModifier,
  ComposerStashMenu,
  ComposerDictationPreview,
  MenuItem,
  MessageComposerAction,
  type ActionBarItem,
} from "@misty/ui";
import { ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";
import { useAgentReadiness } from "@/features/agents/kit/AgentReadiness";
import { useComposerAdvance } from "./ComposerAdvance";
import { ComposerReadinessStatus } from "./ComposerReadinessStatus";
import type { SendReviewed } from "@/features/agents/channel-threads/composer_advance";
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
} from "@/features/agents/conversations/composer/controls/ComposerControls";
import { useComposerSuggestions } from "@/features/agents/conversations/composer/controls/ComposerSuggestions";
import { applyComposerListKey } from "@/features/agents/conversations/composer/controls/composer_list_keys";
import {
  handleVimKey,
  useComposerVim,
} from "@/features/agents/conversations/composer/controls/composer_vim";
import { useChatFolder } from "@/features/agents/shared-folders/chat_folder";
import {
  useBrowserAttached,
  useBrowserAttachment,
  useComposerChoices,
} from "@/features/agents/conversations/composer/controls/composer_choices";
import { ContextMeter } from "@/features/agents/conversations/composer/controls/ContextMeter";
import {
  useChatContextUsage,
  watchContextUsage,
} from "@/features/agents/conversations/composer/controls/context_usage";
import { useThreadPromptHistory } from "@/features/agents/conversations/composer/use_thread_prompt_history";
import type { PromptHistory } from "@/features/agents/conversations/composer/thread_prompt_history";
import { usePromptHistoryNav } from "@/features/agents/conversations/composer/use_prompt_history_nav";
import { useBrowserElementToChatListener } from "@/features/agents/agent-browser/browser_chat_bridge";

const engineNames: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
  grok: "Grok CLI",
  agy: "Antigravity",
  gemini: "Gemini CLI",
};

export function AgentConversationComposer({
  agent,
  canSend,
  validatePrompt,
  accountId,
  conversationId,
  threadPlace,
  draftScope,
  readPromptHistory,
  privateChannel,
  privateFilePlace,
  stashEnabled,
  reply,
  setReply,
  setDraft,
  textareaRef,
  editLatest,
  attachments,
  collaboration,
  permission,
  working,
  send,
  queue,
  reportError,
  devicePicker,
  status,
  onStop,
  placeholder,
}: {
  agent?: AgentProfile;
  canSend: boolean;
  validatePrompt?: (prompt: string) => string | undefined;
  accountId: string;
  conversationId: string;
  threadPlace?: ThreadPlace;
  draftScope: string;
  readPromptHistory?: () => PromptHistory;
  privateChannel: boolean;
  privateFilePlace?: ThreadPlace;
  stashEnabled: boolean;
  reply: PromptStashEntry["reply"];
  setReply: (reply: PromptStashEntry["reply"]) => void;
  setDraft: Dispatch<SetStateAction<string>>;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  editLatest?: RefObject<LatestQueueEdit | null>;
  attachments: ReturnType<typeof useGlobalMistyAttachments>;
  collaboration: ReturnType<typeof useCollaborationComposer>;
  permission: ReturnType<typeof usePermissionMode>;
  working: boolean;
  send: SendReviewed;
  queue?: () => void;
  reportError: (message: string) => void;
  devicePicker: ActionBarItem | null;
  status?: ReactNode;
  onStop?: () => void;
  placeholder?: string;
}) {
  const draft = useMistyWhileShown((state) => readThreadDraft(state, draftScope));
  const shown = useChatShown();
  const chat = useChatOptions();
  const requiresModifier = composerRequiresModifier(chat.sendShortcut, draft);
  const engine = agent?.engine && agent.engine !== mistyEngine ? agent.engine : "";
  const speechKey = JSON.stringify([accountId, draftScope, conversationId, engine]);
  const [preview, setPreview] = useState<{ key: string; text: string }>();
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
    showSkillsInSlashMenu: chat.showSkillsInSlashMenu,
    threadPlace: shown ? threadPlace : undefined,
    projectReferences: privateChannel,
    draftScope,
    text: draft,
    setText: setDraft,
    textareaRef,
    engine: engine || mistyEngine,
    folder,
    onAction: () => attachBrowser(true),
  });
  const recallThreadPrompt = useThreadPromptHistory({
    scope: draftScope,
    read: readPromptHistory,
    setText: setDraft,
    reportError,
  });
  const history = usePromptHistoryNav({
    getText: () => textareaRef.current?.value ?? draft,
    setText: setDraft,
  });
  const readiness = useAgentReadiness(agent);
  const held = readiness.held;
  const engineName = ENGINE_NAMES[engine as EngineId] ?? engine;
  const disabled = !canSend || !agent?.enabled || !accountId;
  const browserAttached = useBrowserAttached(conversationId);
  const otherDevice = useChannelDevicesStore(
    (state) => !!privateFilePlace && selectedOtherDevice(state, privateFilePlace.channelId),
  );
  const access = attachmentAccess({
    privateChannel,
    canReview: !!privateFilePlace,
    engine,
    otherDevice,
    browserAttached,
  });
  const invalid = validatePrompt?.(composeReply(reply, draft));
  const canStash = Boolean(draft.trim() || attachments.attachments.length || reply?.text);
  const sendable =
    !disabled && !held && !invalid && !(attachments.attachments.length && access.blocked);
  const local = usePrivateComposer({
    accountId,
    privateFilePlace,
    otherDevice,
    privateChannel,
    conversationId,
    draftScope,
    draft,
    reply,
    attachments,
    engine,
    planning: planning || permission === "plan" || collaboration.mode === "plan",
    browserAttached,
    mode: !!mode,
    sendable,
    disabled,
    reportError,
    agentName: agent?.name || "your agent",
    shown,
    onClear: () => {
      attachments.consume();
      setDraft("");
      setReply(undefined);
    },
  });
  const snapshot = useWindowSnapshot({
    textareaRef,
    accountId,
    engine,
    agentName: agent?.name || engineName,
    place:
      !disabled &&
      !held &&
      !local.active &&
      !access.blocked &&
      privateChannel &&
      supportsFileReview(engine)
        ? privateFilePlace
        : undefined,
    full: attachments.attachments.length >= maxMistyDraftAttachments,
  });
  const sendIfReady = (submit: () => void) =>
    local.sendIfReady(() => {
      const picked = modeFromCommand(draft, modes, mode);
      if (picked === undefined) {
        submit();
        return;
      }
      if (picked) {
        setDraft("");
        void chooseEngineMode(conversationId, picked);
      } else
        reportError(
          `${engineName || agent?.name || "This engine"} has no mode by that name. Pick one of ${modes
            .map((item) => item.label)
            .join(", ")}.`,
        );
    });
  useBrowserElementToChatListener(conversationId, setDraft, textareaRef);
  const stash = usePromptStash({
    accountId,
    conversationId,
    scope: draftScope,
    reply,
    setReply,
    textareaRef,
    setDraft,
    reportError,
    browserAttached,
  });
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
  const vimOn = useComposerVim((s) => s.on);
  const vimMode = useComposerVim((s) => s.state.mode);

  const items = [
    mode && mode.id !== resolveEngineMode(modes, "")?.id
      ? engineModeItem({ conversationId, modes, current: mode, disabled })
      : null,
    modelEffortItem({
      accountId,
      conversationId,
      engine,
      engineName: engineNames[engine],
      ...local.model,
    }),
    devicePicker,
    vimItem({ on: vimOn, mode: vimMode }),
  ].filter((item): item is ActionBarItem => Boolean(item));

  const controlsReady =
    shown && !disabled && !local.active && !isMobileApp() && !vimOn && !suggestions.open;
  const inChat = controlsReady && !!threadPlace;
  useComposerControlsShortcuts(textareaRef, accountId, inChat, editLatest, local.openWorkspace);
  const privateText = !!(
    controlsReady &&
    privateChannel &&
    threadPlace &&
    !local.submitLabel &&
    !browserAttached &&
    !attachments.attachments.length
  );
  const advance = useComposerAdvance({
    accountId,
    scope: draftScope,
    agent: agent?.name || engineName,
    engine,
    engineName,
    mode: mode?.label ?? "Default",
    settings: JSON.stringify([permission, collaboration.mode, folder, local.model.choices]),
    shown,
    working,
    requiresModifier,
    canChooseDevice: privateText && !!devicePicker,
    enabled: privateText && sendable && !!mode && !otherDevice,
    text: draft,
    prompt: composeReply(reply, draft),
    send,
    reportError,
  });
  const stopShortcut = useComposerStopShortcut(
    textareaRef,
    controlsReady &&
      working &&
      !browserAttached &&
      !reply &&
      !draft &&
      !attachments.attachments.length
      ? onStop
      : undefined,
  );
  const stop =
    working && onStop && !draft.trim() && !attachments.attachments.length ? (
      <MessageComposerAction label="Stop response" shortcut={stopShortcut.label} onClick={onStop}>
        <Square fill="currentColor" />
      </MessageComposerAction>
    ) : undefined;
  return (
    <>
      {advance.dialog}
      {local.dialog}
      {snapshot.dialog}
      <MistyComposer
        referenceScope={
          shown && threadPlace && privateChannel && hasTauriInternals() && !isMobileApp()
            ? draftScope
            : undefined
        }
        sendShortcut={chat.sendShortcut}
        followUpBehavior={chat.followUpBehavior}
        submitLabel={local.submitLabel}
        className="agent-toolbar-composer"
        validationMessage={invalid}
        status={
          <>
            {shown && preview?.key === speechKey && (
              <ComposerDictationPreview text={preview.text} />
            )}
            {local.status}
            <ComposerReadinessStatus
              readiness={readiness}
              engine={engine}
              engineName={engineName}
              status={status}
            />
          </>
        }
        value={draft}
        onChange={setDraft}
        textareaRef={textareaRef}
        attachments={attachments.attachments}
        attachmentAccess={access}
        maxAttachments={maxMistyDraftAttachments}
        foldLargePastes={!access.blocked && !!conversationId && supportsFileReview(engine)}
        onAddFiles={attachments.addFiles}
        onRemoveAttachment={attachments.remove}
        onRetryAttachment={attachments.retry}
        onEditAttachment={attachments.edit}
        onSubmit={() => sendIfReady(send)}
        onQueue={queue && (() => sendIfReady(queue))}
        onError={reportError}
        onCapture={() => void capture()}
        popup={suggestions.popup}
        attachedChips={
          engine && browserAttached ? <BrowserChip onRemove={() => attachBrowser(false)} /> : null
        }
        addMenuItems={
          <>
            {snapshot.item}
            {local.item}
            {privateFilePlace && (
              <SaveLocalDraftItem
                accountId={accountId}
                spaceId={privateFilePlace.spaceId}
                scope={draftScope}
                prompt={draft}
                hasExtras={!!reply || browserAttached || attachments.attachments.length > 0}
                reportError={reportError}
              />
            )}
            {stashEnabled && (
              <MenuItem
                icon={BookmarkPlus}
                label="Stash prompt"
                onSelect={stash.stash}
                disabled={!canStash}
                reason={
                  canStash ? undefined : "Write a prompt, quote an excerpt or attach a file first"
                }
              />
            )}
            {engine ? (
              <MenuItem
                icon={Globe}
                label="Misty's browser"
                disabled={browserAttached}
                reason={browserAttached ? "Already attached to this message" : undefined}
                onSelect={() => attachBrowser(true)}
              />
            ) : null}
          </>
        }
        onKeyDown={(e) => {
          if (stashEnabled && stash.onKeyDown(e)) return;
          if (suggestions.onKeyDown(e)) {
            e.preventDefault();
            return;
          }
          if (handleVimKey(e, textareaRef, setDraft)) return;
          if (stopShortcut.onKeyDown(e)) return;
          if (readPromptHistory ? recallThreadPrompt(e) : history.handleKeyDown(e)) return;
          if (applyComposerListKey(e, draft, setDraft, requiresModifier)) return;
          if (advance.onKeyDown(e)) return;
          if (e.key === "Tab" && e.shiftKey && !e.altKey && !e.metaKey && !e.ctrlKey) {
            if (modes.length > 1 && mode) {
              e.preventDefault();
              const next = modes[(modes.indexOf(mode) + 1) % modes.length];
              void chooseEngineMode(conversationId, next);
            }
            return;
          }
          if (
            e.key === "Enter" &&
            !e.shiftKey &&
            !e.nativeEvent.isComposing &&
            (!requiresModifier || e.ctrlKey || e.metaKey)
          ) {
            // MistyComposer owns the final dispatch, including T3's alternate send.
            useComposerVim.getState().reset();
          }
        }}
        placeholder={
          placeholder ?? `${planning ? "Plan with" : "Message"} ${agent?.name || "Misty"}`
        }
        disabled={disabled}
        sendBlocked={!sendable || local.active || preview?.key === speechKey}
        items={items}
        end={
          <>
            {stashEnabled && <ComposerStashMenu key={draftScope} {...stash.menu} />}
            <ContextMeter usage={usage} engine={engine || mistyEngine} />
            {shown && !disabled && !local.active && !isMobileApp() && hasTauriInternals() && (
              <DraftDictation
                key={speechKey}
                onPreview={(text) =>
                  setPreview(text === undefined ? undefined : { key: speechKey, text })
                }
                textarea={textareaRef}
                setDraft={setDraft}
                reportError={reportError}
              />
            )}
          </>
        }
        sendControl={stop}
      />
    </>
  );
}
