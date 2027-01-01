import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { GitFork, ScrollText, SquareSlash } from "lucide-react";
import { SuggestionItem, SuggestionPopup } from "@misty-ui/desktop";
import { engineCatalog } from "@features/agents/engines/enginesApi";
import type { EngineCatalog } from "@misty/agent-kit/composer/engineCatalogTypes";
import {
  applySlashSelection,
  buildSlashMenuItems,
  detectSlashTrigger,
  type BuiltInSlashCommand,
  type SlashMenuItem,
} from "@misty/agent-kit/composer/slashCommands";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { parseHostId, parseRemoteFolder } from "@misty/core/project/remoteFolder";

const EMPTY_CATALOG: EngineCatalog = { commands: [], skills: [] };
const REMOTE_CATALOG_TTL_MS = 5 * 60_000;
const remoteCatalogCache = new Map<string, { expiresAt: number; value: Promise<EngineCatalog> }>();

function remoteEngineCatalog(
  computerId: string,
  engine: string,
  workspace?: string,
): Promise<EngineCatalog> {
  const key = `${computerId}\n${engine}\n${workspace ?? ""}`;
  const now = Date.now();
  const cached = remoteCatalogCache.get(key);
  if (cached && cached.expiresAt > now) return cached.value;

  const value = askApp(computerId, "agents.commands", {
    engine,
    ...(workspace ? { workspace } : {}),
  }).catch(() => {
    remoteCatalogCache.delete(key);
    return EMPTY_CATALOG;
  });

  remoteCatalogCache.set(key, { expiresAt: now + REMOTE_CATALOG_TTL_MS, value });
  return value;
}

export interface UseSlashCommandMenuInput {
  value: string;
  onChange: (value: string) => void;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  engine?: string;
  folder?: string;
  /** Remote host ID (`device:<id>` or `ssh:<name>`). Inferred automatically from `folder` if omitted. */
  hostId?: string;
  /** Optional workspace ID forwarded to `askApp(computerId, "agents.commands", ...)` on a paired computer. */
  workspaceId?: string;
  disabled?: boolean;
  builtIn?: readonly BuiltInSlashCommand[];
}

export interface UseSlashCommandMenuResult {
  popup: ReactNode;
  onKeyDown: (event: KeyboardEvent<HTMLTextAreaElement>) => void;
}

function nextSelectableIndex(
  items: readonly SlashMenuItem[],
  start: number,
  direction: 1 | -1,
): number {
  if (!items.length) return 0;
  for (let step = 1; step <= items.length; step += 1) {
    const candidate = (start + direction * step + items.length) % items.length;
    if (!items[candidate]?.disabled) return candidate;
  }
  return start;
}

function iconForSlashItem(item: SlashMenuItem) {
  if (item.type === "skill") return ScrollText;
  if (item.type === "slash-command" && (item.name === "btw" || item.name === "side")) {
    return GitFork;
  }
  return SquareSlash;
}

export function useSlashCommandMenu({
  value,
  onChange,
  textareaRef,
  engine,
  folder = "",
  hostId,
  workspaceId,
  disabled = false,
  builtIn,
}: UseSlashCommandMenuInput): UseSlashCommandMenuResult {
  const [catalog, setCatalog] = useState<EngineCatalog>(EMPTY_CATALOG);
  const [dismissedKey, setDismissedKey] = useState<string | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const [caretTick, setCaretTick] = useState(0);

  const remote = useMemo(() => parseHostId(hostId) ?? parseRemoteFolder(folder), [folder, hostId]);

  const trigger = useMemo(() => {
    void caretTick;
    if (disabled) return null;
    const caret = textareaRef.current?.selectionStart ?? value.length;
    return detectSlashTrigger(value, caret);
  }, [caretTick, disabled, textareaRef, value]);

  const triggerKey = trigger ? `${trigger.kind}:${trigger.rangeStart}:${trigger.query}` : null;
  const triggerKeyRef = useRef(triggerKey);
  triggerKeyRef.current = triggerKey;

  useEffect(() => {
    const el = textareaRef.current;
    if (!el || disabled) return;
    const bump = () => {
      const next = detectSlashTrigger(el.value, el.selectionStart ?? el.value.length);
      const nextKey = next ? `${next.kind}:${next.rangeStart}:${next.query}` : null;
      if (nextKey !== triggerKeyRef.current) setCaretTick((tick) => tick + 1);
    };
    el.addEventListener("keyup", bump);
    el.addEventListener("click", bump);
    el.addEventListener("select", bump);
    return () => {
      el.removeEventListener("keyup", bump);
      el.removeEventListener("click", bump);
      el.removeEventListener("select", bump);
    };
  }, [disabled, textareaRef]);
  useEffect(() => {
    if (!engine) {
      setCatalog(EMPTY_CATALOG);
      return;
    }
    let cancelled = false;
    // Never silently fall back to this computer's local catalog for a remote folder.
    const pending =
      remote?.kind === "device"
        ? remoteEngineCatalog(remote.name, engine, workspaceId)
        : remote?.kind === "ssh"
          ? Promise.resolve(EMPTY_CATALOG)
          : engineCatalog(engine, folder);

    void pending.then((next) => {
      if (!cancelled) setCatalog(next);
    });
    return () => {
      cancelled = true;
    };
  }, [engine, folder, remote?.kind, remote?.name, workspaceId]);

  const isDismissed = triggerKey !== null && dismissedKey === triggerKey;

  const items = useMemo(() => {
    if (!trigger || isDismissed || !engine) return [];
    return buildSlashMenuItems({
      trigger,
      provider: engine,
      catalog,
      builtIn,
      includeMistyBuiltIns: true,
      showDisabledProviderCommands: true,
      includeCommandsWithDollar: true,
    });
  }, [builtIn, catalog, engine, isDismissed, trigger]);

  useEffect(() => {
    const firstEnabled = items.findIndex((item) => !item.disabled);
    setActiveIndex(firstEnabled >= 0 ? firstEnabled : 0);
  }, [items, triggerKey]);

  const safeIndex = items.length > 0 ? Math.min(activeIndex, items.length - 1) : 0;

  const selectItem = useCallback(
    (item: SlashMenuItem) => {
      if (!trigger || item.disabled) return;
      if (item.type === "slash-command" && !item.insert) {
        // Clear the slash command text before running the client action.
        const nextText = value.slice(0, trigger.rangeStart) + value.slice(trigger.rangeEnd);
        onChange(nextText.trimStart());
        setDismissedKey(null);
        item.run?.(nextText.trim());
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
        setActiveIndex((prev) => nextSelectableIndex(items, prev, 1));
        return;
      }
      if (event.key === "ArrowUp") {
        event.preventDefault();
        setActiveIndex((prev) => nextSelectableIndex(items, prev, -1));
        return;
      }
      if (event.key === "Tab" || (event.key === "Enter" && !event.shiftKey)) {
        const selected = items[safeIndex];
        if (!selected || selected.disabled) return;
        event.preventDefault();
        selectItem(selected);
      }
    },
    [isDismissed, items, safeIndex, selectItem, trigger, triggerKey],
  );

  const popup =
    trigger && !isDismissed && items.length > 0 ? (
      <SuggestionPopup
        composer
        aria-label={trigger.kind === "skill" ? "Skills and commands" : "Commands and skills"}
        followSelection
      >
        {items.map((item, index) => (
          <SuggestionItem
            key={item.id}
            icon={iconForSlashItem(item)}
            label={item.label}
            detail={item.disabled ? (item.disabledReason ?? item.description) : item.description}
            selected={!item.disabled && index === safeIndex}
            aria-disabled={item.disabled || undefined}
            className={item.disabled ? "pointer-events-none opacity-50" : undefined}
            onPointerMove={() => {
              if (!item.disabled && index !== safeIndex) setActiveIndex(index);
            }}
            onPointerDown={() => selectItem(item)}
          />
        ))}
      </SuggestionPopup>
    ) : undefined;

  return { popup, onKeyDown };
}
