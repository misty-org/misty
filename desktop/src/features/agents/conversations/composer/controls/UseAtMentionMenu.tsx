import { Fragment, useCallback, useMemo, useState, type RefObject } from "react";
import { Separator, SuggestionItem, SuggestionPopup } from "@misty-ui/desktop";
import { detectFileTrigger } from "@misty/agent-kit/composer/fileReferences";
import { useBrowserTabs } from "@features/browser";
import { useSessionRegistry } from "@features/agents/sessions";
import {
  useTerminalStore,
  type TerminalTab,
} from "@features/agents/context-panel/terminal/terminalStore";
import { matchingOptions, mentionOptions, type MentionOption } from "./AtMentionOptions";
import { appendMentionContext, type AtMentionReference } from "./atMentionReferences";
import { putCaret, useCaretMoves, useMenuChoice, type ComposerPopupMenu } from "./composerMenu";
import { useMentionArtifacts, useMentionRepo } from "./useMentionSources";

export interface UseAtMentionMenuInput {
  value: string;
  onChange: (value: string) => void;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  folder?: string;
  conversationId?: string;
  spaceId?: string;
  disabled?: boolean;
}
export interface UseAtMentionMenuResult extends ComposerPopupMenu {
  mentions: AtMentionReference[];
  withMentions: (prompt: string) => string;
  clearMentions: () => void;
}

const NO_TERMINALS: TerminalTab[] = [];
const EMPTY_SESSIONS: Record<string, never> = {};
const NO_BROWSER_TABS: readonly never[] = [];

const mentionKey = (at: ReturnType<typeof detectFileTrigger>) =>
  at ? `${at.start}:${at.query}` : null;
const mentionKeyAt = (text: string, caret: number) => mentionKey(detectFileTrigger(text, caret));

export function useAtMentionMenu({
  value,
  onChange,
  textareaRef,
  folder = "",
  conversationId = "",
  spaceId = "",
  disabled = false,
}: UseAtMentionMenuInput): UseAtMentionMenuResult {
  const [dismissedKey, setDismissedKey] = useState<string | null>(null);
  const [selectedMentions, setSelectedMentions] = useState<AtMentionReference[]>([]);

  const caret = textareaRef.current?.selectionStart ?? value.length;
  const trigger = useMemo(
    () => (disabled ? null : detectFileTrigger(value, caret)),
    [caret, disabled, value],
  );
  const triggerKey = mentionKey(trigger);
  useCaretMoves(textareaRef, disabled, triggerKey, mentionKeyAt);
  const isDismissed = triggerKey !== null && dismissedKey === triggerKey;
  const isOpen = Boolean(trigger && !isDismissed && !disabled);

  const sessionsById = useSessionRegistry((state) =>
    isOpen ? state.sessionsById : EMPTY_SESSIONS,
  );
  const terminalTabs = useTerminalStore((state) =>
    isOpen && conversationId ? (state.tabsByChat[conversationId] ?? NO_TERMINALS) : NO_TERMINALS,
  );
  const browserTabs = useBrowserTabs((state) => (isOpen ? state.tabs : NO_BROWSER_TABS));

  const repo = useMentionRepo(folder, isOpen);
  const artifacts = useMentionArtifacts(spaceId, isOpen);

  const allOptions = useMemo<MentionOption[]>(
    () =>
      isOpen
        ? mentionOptions({
            folder,
            repo,
            conversationId,
            sessions: Object.values(sessionsById),
            terminalTabs,
            browserTabs,
            artifacts,
          })
        : [],
    [artifacts, browserTabs, conversationId, folder, isOpen, repo, sessionsById, terminalTabs],
  );

  const items = useMemo<MentionOption[]>(
    () => (!trigger || isDismissed ? [] : matchingOptions(allOptions, trigger.query)),
    [allOptions, isDismissed, trigger],
  );

  const selectItem = useCallback(
    (item: MentionOption) => {
      if (!trigger) return;
      const next = item.insert(value, trigger);
      onChange(next.text);
      setDismissedKey(null);
      setSelectedMentions((current) => [
        ...current.filter((ref) => ref.id !== item.reference.id),
        item.reference,
      ]);
      putCaret(textareaRef, next.cursor);
    },
    [onChange, textareaRef, trigger, value],
  );

  const { index, pick, onKeyDown } = useMenuChoice({
    items,
    restartOn: triggerKey,
    onChoose: selectItem,
    onClose: () => setDismissedKey(triggerKey),
  });

  const activeMentions = useMemo(
    () => selectedMentions.filter((ref) => value.includes(ref.token)),
    [selectedMentions, value],
  );
  const withMentions = useCallback(
    (prompt: string) => appendMentionContext(prompt, activeMentions),
    [activeMentions],
  );
  const clearMentions = useCallback(() => setSelectedMentions([]), []);

  const popup =
    trigger && !isDismissed && items.length > 0 ? (
      <SuggestionPopup composer aria-label="Mention context" followSelection>
        {items.map((item, at) => {
          const prev = at > 0 ? items[at - 1] : undefined;
          return (
            <Fragment key={item.id}>
              {prev && prev.category !== item.category ? <Separator className="my-1" /> : null}
              <SuggestionItem
                icon={item.icon}
                label={item.label}
                detail={item.detail}
                selected={at === index}
                onPointerMove={() => {
                  if (at !== index) pick(at);
                }}
                onPointerDown={() => selectItem(item)}
              />
            </Fragment>
          );
        })}
      </SuggestionPopup>
    ) : undefined;

  return { popup, onKeyDown, mentions: activeMentions, withMentions, clearMentions };
}
