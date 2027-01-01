import {
  Fragment,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { Separator, SuggestionItem, SuggestionPopup } from "@misty-ui/desktop";
import { detectFileTrigger } from "@misty/agent-kit/composer/fileReferences";
import { useBrowserTabs } from "@features/browser";
import { useSessionRegistry } from "@features/agents/sessions";
import {
  useTerminalStore,
  type TerminalTab,
} from "@features/agents/context-panel/terminal/terminalStore";
import { matchingOptions, mentionOptions, type MentionOption } from "./AtMentionOptions";
import {
  appendMentionContext,
  type AtMentionArtifact,
  type AtMentionChat,
  type AtMentionReference,
} from "./atMentionReferences";
import { useMentionArtifacts, useMentionRepo } from "./useMentionSources";

export interface UseAtMentionMenuInput {
  value: string;
  onChange: (value: string) => void;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  folder?: string;
  conversationId?: string;
  spaceId?: string;
  threads?: readonly AtMentionChat[];
  artifacts?: readonly AtMentionArtifact[];
  disabled?: boolean;
}
export interface ComposerPopupMenu {
  popup: ReactNode;
  onKeyDown: (event: KeyboardEvent<HTMLTextAreaElement>) => void;
}
export interface UseAtMentionMenuResult extends ComposerPopupMenu {
  mentions: AtMentionReference[];
  withMentions: (prompt: string) => string;
  clearMentions: () => void;
}

const NO_TERMINALS: TerminalTab[] = [];
const EMPTY_SESSIONS: Record<string, never> = {};
const NO_BROWSER_TABS: readonly never[] = [];

/** Combines multiple composer popup menus (e.g. slash commands and `@` mentions) into one `popup` + `onKeyDown`. */
export function composeComposerMenus(
  ...menus: readonly (ComposerPopupMenu | undefined)[]
): ComposerPopupMenu {
  const active = menus.find((menu) => Boolean(menu?.popup));
  return {
    popup: active?.popup,
    onKeyDown(event) {
      for (const menu of menus) {
        if (!menu?.popup) continue;
        menu.onKeyDown(event);
        if (event.defaultPrevented) return;
      }
    },
  };
}

export function useAtMentionMenu({
  value,
  onChange,
  textareaRef,
  folder = "",
  conversationId = "",
  spaceId = "",
  threads,
  artifacts: providedArtifacts,
  disabled = false,
}: UseAtMentionMenuInput): UseAtMentionMenuResult {
  const [dismissedKey, setDismissedKey] = useState<string | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const [caretTick, setCaretTick] = useState(0);
  const [selectedMentions, setSelectedMentions] = useState<AtMentionReference[]>([]);

  const trigger = useMemo(() => {
    void caretTick;
    return disabled
      ? null
      : detectFileTrigger(value, textareaRef.current?.selectionStart ?? value.length);
  }, [caretTick, disabled, textareaRef, value]);

  const triggerKey = trigger ? `${trigger.start}:${trigger.query}` : null;
  const triggerKeyRef = useRef(triggerKey);
  triggerKeyRef.current = triggerKey;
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
  const artifacts = useMentionArtifacts(spaceId, isOpen, providedArtifacts);

  useEffect(() => {
    const el = textareaRef.current;
    if (!el || disabled) return;
    const bump = () => {
      const next = detectFileTrigger(el.value, el.selectionStart ?? el.value.length);
      const nextKey = next ? `${next.start}:${next.query}` : null;
      if (nextKey !== triggerKeyRef.current) setCaretTick((tick) => tick + 1);
    };
    for (const ev of ["keyup", "click", "select"] as const) el.addEventListener(ev, bump);
    return () => {
      for (const ev of ["keyup", "click", "select"] as const) el.removeEventListener(ev, bump);
    };
  }, [disabled, textareaRef]);

  const allOptions = useMemo<MentionOption[]>(
    () =>
      isOpen
        ? mentionOptions({
            folder,
            repo,
            threads,
            conversationId,
            sessions: Object.values(sessionsById),
            terminalTabs,
            browserTabs,
            artifacts,
          })
        : [],
    [
      artifacts,
      browserTabs,
      conversationId,
      folder,
      isOpen,
      repo,
      sessionsById,
      terminalTabs,
      threads,
    ],
  );

  const items = useMemo<MentionOption[]>(
    () => (!trigger || isDismissed ? [] : matchingOptions(allOptions, trigger.query)),
    [allOptions, isDismissed, trigger],
  );

  useEffect(() => setActiveIndex(0), [triggerKey]);
  const safeIndex = items.length > 0 ? Math.min(activeIndex, items.length - 1) : 0;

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
      requestAnimationFrame(() => {
        const el = textareaRef.current;
        if (!el) return;
        el.focus();
        el.setSelectionRange(next.cursor, next.cursor);
      });
    },
    [onChange, textareaRef, trigger, value],
  );

  const onKeyDown = useCallback(
    (event: KeyboardEvent<HTMLTextAreaElement>) => {
      if (!trigger || isDismissed || items.length === 0) return;
      if (event.key === "Escape") {
        event.preventDefault();
        setDismissedKey(triggerKey);
      } else if (event.key === "ArrowDown") {
        event.preventDefault();
        setActiveIndex((prev) => (prev + 1) % items.length);
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        setActiveIndex((prev) => (prev - 1 + items.length) % items.length);
      } else if (event.key === "Tab" || (event.key === "Enter" && !event.shiftKey)) {
        const selected = items[safeIndex];
        if (!selected) return;
        event.preventDefault();
        selectItem(selected);
      }
    },
    [isDismissed, items, safeIndex, selectItem, trigger, triggerKey],
  );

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
        {items.map((item, index) => {
          const prev = index > 0 ? items[index - 1] : undefined;
          return (
            <Fragment key={item.id}>
              {prev && prev.category !== item.category ? <Separator className="my-1" /> : null}
              <SuggestionItem
                icon={item.icon}
                label={item.label}
                detail={item.detail}
                selected={index === safeIndex}
                onPointerMove={() => {
                  if (index !== safeIndex) setActiveIndex(index);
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
