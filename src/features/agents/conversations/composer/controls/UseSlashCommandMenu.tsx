import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { SuggestionItem, SuggestionList } from "@misty/ui";
import { BookOpen, Terminal, Zap } from "lucide-react";
import { engineCatalog, type EngineCatalog } from "@/features/agents/engines/engines_api";
import {
  applySlashSelection,
  buildSlashMenuItems,
  detectSlashTrigger,
  type BuiltInSlashCommand,
  type SlashMenuItem,
} from "./slash_commands";

const EMPTY_CATALOG: EngineCatalog = { commands: [], skills: [] };

export interface UseSlashCommandMenuInput {
  value: string;
  onChange: (value: string) => void;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  engine?: string;
  folder?: string;
  disabled?: boolean;
  builtIn?: readonly BuiltInSlashCommand[];
}

export interface UseSlashCommandMenuResult {
  popup: ReactNode;
  onKeyDown: (event: KeyboardEvent<HTMLTextAreaElement>) => void;
}

function iconFor(item: SlashMenuItem) {
  if (item.type === "slash-command") return Zap;
  if (item.type === "skill") return BookOpen;
  return Terminal;
}

export function useSlashCommandMenu({
  value,
  onChange,
  textareaRef,
  engine,
  folder = "",
  disabled = false,
  builtIn,
}: UseSlashCommandMenuInput): UseSlashCommandMenuResult {
  const [catalog, setCatalog] = useState<EngineCatalog>(EMPTY_CATALOG);
  const [dismissedKey, setDismissedKey] = useState<string | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);

  useEffect(() => {
    if (!engine) {
      setCatalog(EMPTY_CATALOG);
      return;
    }
    let cancelled = false;
    void engineCatalog(engine, folder).then((next) => {
      if (!cancelled) setCatalog(next);
    });
    return () => {
      cancelled = true;
    };
  }, [engine, folder]);

  const trigger = useMemo(() => {
    if (disabled) return null;
    const caret = textareaRef.current?.selectionStart ?? value.length;
    return detectSlashTrigger(value, caret);
  }, [disabled, textareaRef, value]);

  const triggerKey = trigger ? `${trigger.kind}:${trigger.rangeStart}:${trigger.query}` : null;
  const isDismissed = triggerKey !== null && dismissedKey === triggerKey;

  const items = useMemo(() => {
    if (!trigger || isDismissed || !engine) return [];
    return buildSlashMenuItems({
      trigger,
      provider: engine,
      catalog,
      builtIn,
    });
  }, [builtIn, catalog, engine, isDismissed, trigger]);

  useEffect(() => {
    setActiveIndex(0);
  }, [triggerKey]);

  const safeIndex = items.length > 0 ? Math.min(activeIndex, items.length - 1) : 0;

  const selectItem = useCallback(
    (item: SlashMenuItem) => {
      if (!trigger) return;
      if (item.type === "slash-command") {
        // Clear the slash command text before running the client action.
        const nextText = value.slice(0, trigger.rangeStart) + value.slice(trigger.rangeEnd);
        onChange(nextText.trimStart());
        setDismissedKey(null);
        item.run();
        return;
      }
      const next = applySlashSelection(value, trigger, item);
      onChange(next.text);
      setDismissedKey(null);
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
        return;
      }
      if (event.key === "ArrowDown") {
        event.preventDefault();
        setActiveIndex((prev) => (prev + 1) % items.length);
        return;
      }
      if (event.key === "ArrowUp") {
        event.preventDefault();
        setActiveIndex((prev) => (prev - 1 + items.length) % items.length);
        return;
      }
      if (event.key === "Tab" || (event.key === "Enter" && !event.shiftKey)) {
        const selected = items[safeIndex];
        if (!selected) return;
        event.preventDefault();
        selectItem(selected);
      }
    },
    [isDismissed, items, safeIndex, selectItem, trigger, triggerKey],
  );

  const popup =
    trigger && !isDismissed && items.length > 0 ? (
      <SuggestionList
        aria-label={trigger.kind === "skill" ? "Skills" : "Commands"}
        followSelection
        className="max-h-72 overflow-y-auto"
      >
        {items.map((item, index) => (
          <SuggestionItem
            key={item.id}
            icon={iconFor(item)}
            label={item.label}
            detail={item.description}
            selected={index === safeIndex}
            onPointerMove={() => {
              if (index !== safeIndex) setActiveIndex(index);
            }}
            onPointerDown={() => selectItem(item)}
          />
        ))}
      </SuggestionList>
    ) : undefined;

  return { popup, onKeyDown };
}
