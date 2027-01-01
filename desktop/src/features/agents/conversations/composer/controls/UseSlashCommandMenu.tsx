import { useCallback, useEffect, useMemo, useState, type RefObject } from "react";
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
import { putCaret, useCaretMoves, useMenuChoice, type ComposerPopupMenu } from "./composerMenu";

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

const slashKey = (at: ReturnType<typeof detectSlashTrigger>) =>
  at ? `${at.kind}:${at.rangeStart}:${at.query}` : null;
const slashKeyAt = (text: string, caret: number) => slashKey(detectSlashTrigger(text, caret));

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
}: UseSlashCommandMenuInput): ComposerPopupMenu {
  const [catalog, setCatalog] = useState<EngineCatalog>(EMPTY_CATALOG);
  const [dismissedKey, setDismissedKey] = useState<string | null>(null);

  const remote = useMemo(() => parseHostId(hostId) ?? parseRemoteFolder(folder), [folder, hostId]);

  const caret = textareaRef.current?.selectionStart ?? value.length;
  const trigger = useMemo(
    () => (disabled ? null : detectSlashTrigger(value, caret)),
    [caret, disabled, value],
  );
  const triggerKey = slashKey(trigger);
  useCaretMoves(textareaRef, disabled, triggerKey, slashKeyAt);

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
      putCaret(textareaRef, next.cursor);
    },
    [onChange, textareaRef, trigger, value],
  );

  const { index, pick, onKeyDown } = useMenuChoice({
    items,
    restartOn: items,
    onChoose: selectItem,
    onClose: () => setDismissedKey(triggerKey),
  });

  const popup =
    trigger && !isDismissed && items.length > 0 ? (
      <SuggestionPopup
        composer
        aria-label={trigger.kind === "skill" ? "Skills and commands" : "Commands and skills"}
        followSelection
      >
        {items.map((item, at) => (
          <SuggestionItem
            key={item.id}
            icon={iconForSlashItem(item)}
            label={item.label}
            detail={item.disabled ? (item.disabledReason ?? item.description) : item.description}
            selected={!item.disabled && at === index}
            aria-disabled={item.disabled || undefined}
            className={item.disabled ? "pointer-events-none opacity-50" : undefined}
            onPointerMove={() => {
              if (!item.disabled && at !== index) pick(at);
            }}
            onPointerDown={() => selectItem(item)}
          />
        ))}
      </SuggestionPopup>
    ) : undefined;

  return { popup, onKeyDown };
}
