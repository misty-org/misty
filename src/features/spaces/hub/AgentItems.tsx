// Orca's BotItemPane walk and use-bot-item-chords, adapted to the current
// reader's T3 thread index. MIT, Copyright (c) 2026 Lovecast Inc. See NOTICE.
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { BotItemReview, ErrorState, PaneLoading, type BotReviewItem } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { saveAndShowLocalDraft } from "@/features/agents";
import { registerShortcutSurface, useShortcutLabel } from "@/features/shortcuts";
import { linkedThreadFor, type LinkedThread } from "@/shared/lib/linked_thread_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isRunning, setThreadLifecycle, type HubThreadRow } from "./hub_live";
import { currentLinkedOwner, type linkedOwner } from "./linked_thread";
import { LinkedThreadPreview } from "./LinkedThreadPreview";

type Owner = ReturnType<typeof linkedOwner>;
type Item = BotReviewItem & { row: HubThreadRow };
const labels = ["Approval", "Question", "Failed", "Usage limit", "Unread"] as const;
function priority(row: HubThreadRow, now: number): number {
  if (row.run_state === "approval" || row.can_approve) return 0;
  if (row.run_state === "input") return 1;
  if (!isRunning(row) && row.last_outcome === "failed") return 2;
  if (
    !isRunning(row) &&
    row.last_outcome === "limited" &&
    row.limited_until &&
    Date.parse(row.limited_until) > now
  )
    return 3;
  return (row.last_seq ?? 0) > (row.read_seq ?? 0) ? 4 : -1;
}

export function attentionItems(
  spaceId: string,
  threads: readonly HubThreadRow[],
  agentName: (id: string) => string,
  withTriage = false,
  now = Date.now(),
) {
  const byKey = new Map<string, Item>();
  const seen = new Set<string>();
  for (const row of threads) {
    if (
      !row.id ||
      !row.conversation_id ||
      !row.agent_id ||
      row.archived_at ||
      (row.space_id && row.space_id !== spaceId)
    )
      continue;
    const id = JSON.stringify([row.conversation_id, row.id]);
    if (seen.has(id)) {
      byKey.delete(id);
      continue;
    }
    seen.add(id);
    const rank = priority(row, now);
    const status = labels[rank];
    if (!status) continue;
    const until = row.snoozed_until ? Date.parse(row.snoozed_until) : 0;
    const resolved =
      !!row.settled_at && !(Date.parse(row.last_activity_at) > Date.parse(row.settled_at));
    // No lifecycle mutation may answer, hide or consume a live request.
    const safe = rank > 1 && !isRunning(row) && !row.queued && !row.importing;
    const triage =
      withTriage && safe && Number.isSafeInteger(row.last_seq) && (row.last_seq ?? -1) >= 0
        ? until > now
          ? "snoozed"
          : resolved
            ? "resolved"
            : "active"
        : undefined;
    if (!triage && rank > 1 && (resolved || until > now)) continue;
    byKey.set(id, {
      id,
      status,
      title: row.title?.trim() || "Agent thread",
      agent: agentName(row.agent_id),
      revision: row.last_seq,
      triage,
      until: triage === "snoozed" ? until : undefined,
      row,
    });
  }
  return Array.from(byKey.values()).sort((a, b) => priority(a.row, now) - priority(b.row, now));
}

export function AgentItems({
  threads,
  owner,
  agentName,
  onReload,
}: {
  threads: readonly HubThreadRow[];
  owner: Owner;
  agentName(id: string): string;
  onReload?: () => Promise<void>;
}) {
  const [, tick] = useState(0);
  const items = attentionItems(owner.spaceId, threads, agentName, !!onReload);
  const latest = useRef(items);
  const alive = useRef(false);
  const [valid, setValid] = useState(true);
  useLayoutEffect(() => {
    latest.current = items;
    const next = items.reduce((at, item) => Math.min(at, item.until ?? Infinity), Infinity);
    if (Number.isFinite(next)) {
      const timer = window.setTimeout(
        () => tick((n) => n + 1),
        Math.min(2_000_000_000, Math.max(1, next - Date.now())),
      );
      return () => window.clearTimeout(timer);
    }
  });
  useLayoutEffect(() => {
    alive.current = true;
    const invalidate = () => {
      alive.current = false;
      setValid(false);
    };
    const verify = () => {
      if (!currentLinkedOwner(owner)) invalidate();
    };
    window.addEventListener(apiSessionInvalidEvent, invalidate);
    window.addEventListener("focus", verify);
    return () => {
      alive.current = false;
      window.removeEventListener(apiSessionInvalidEvent, invalidate);
      window.removeEventListener("focus", verify);
    };
  }, [owner]);
  const shortcuts = {
    back: useShortcutLabel("botItem.back"),
    previous: useShortcutLabel("botItem.previous"),
    next: useShortcutLabel("botItem.next"),
  };
  const allowed = () => alive.current && !document.hidden && currentLinkedOwner(owner);
  const find = (item: BotReviewItem) => latest.current.find((row) => row.id === item.id);
  if (!valid || !currentLinkedOwner(owner)) return null;
  return (
    <BotItemReview
      items={items}
      onTriage={
        onReload
          ? async (item, action) => {
              const current = find(item);
              if (
                !allowed() ||
                !current?.triage ||
                current.triage !== item.triage ||
                current.revision === undefined ||
                current.revision !== item.revision ||
                (action === "restore") !== (current.triage !== "active") ||
                (typeof action === "object" &&
                  (!Number.isSafeInteger(action.until) || action.until <= Date.now()))
              )
                throw Error("Item changed");
              const target = current.row;
              // One conditional write to this reader's own lifecycle row. Older
              // servers reject unknown fields. Do not retry without the guard.
              const patch =
                action === "resolve"
                  ? { settled: true }
                  : action === "restore"
                    ? current.triage === "resolved"
                      ? { settled: false }
                      : { snoozed_until: null }
                    : { snoozed_until: new Date(action.until).toISOString() };
              const result = await setThreadLifecycle(
                owner.spaceId,
                target.conversation_id,
                target.id,
                patch,
                current.revision,
              );
              if (
                !allowed() ||
                !("settled_at" in result) ||
                (action === "resolve"
                  ? !result.settled_at
                  : action === "restore"
                    ? !!(result.settled_at || result.snoozed_until)
                    : !result.snoozed_until || Date.parse(result.snoozed_until) !== action.until)
              )
                throw Error("Item changed");
              await onReload();
            }
          : undefined
      }
      shortcuts={shortcuts}
      bind={(root, act) => {
        const actions = new Map<string, (event: KeyboardEvent) => void>();
        for (const action of ["back", "previous", "next"] as const) {
          actions.set("botItem." + action, (event) => {
            if (
              !allowed() ||
              event.repeat ||
              event.isComposing ||
              event.keyCode === 229 ||
              !(event.target instanceof HTMLElement) ||
              event.target !== document.activeElement ||
              !root.contains(event.target)
            )
              return;
            act(action);
          });
        }
        return registerShortcutSurface(root, { scope: "tool:bot-item", actions });
      }}
      onSave={
        hasTauriInternals()
          ? async (item, text) => {
              const check = () => {
                if (!allowed() || !find(item)) throw Error("Item unavailable");
              };
              check();
              // Only the person's text, never a message, question or tool payload.
              await saveAndShowLocalDraft(owner, text, check);
            }
          : undefined
      }
      renderItem={(item, note, onOpened) => {
        const entry = items.find((row) => row.id === item.id)!;
        return (
          <ItemThread key={item.id} owner={owner} row={entry.row} note={note} onOpened={onOpened} />
        );
      }}
    />
  );
}

function ItemThread({
  owner,
  row,
  note,
  onOpened,
}: {
  owner: Owner;
  row: HubThreadRow;
  note: ReactNode;
  onOpened(): void;
}) {
  const [target, setTarget] = useState<LinkedThread | null>();
  const { conversation_id: channelId, id: threadId } = row;
  useLayoutEffect(() => {
    let current = true;
    if (!currentLinkedOwner(owner)) {
      setTarget(null);
      return;
    }
    void linkedThreadFor(owner.account, { spaceId: owner.spaceId, channelId, threadId }).then(
      (result) => {
        if (current) setTarget(currentLinkedOwner(owner) ? result : null);
      },
      () => {
        if (current) setTarget(null);
      },
    );
    return () => {
      current = false;
    };
  }, [owner, channelId, threadId]);
  if (target === null || !currentLinkedOwner(owner)) return <ErrorState title="Item unavailable" />;
  if (!target) return <PaneLoading label="Opening agent item" />;
  return <LinkedThreadPreview account={owner.account} target={target} item={{ note, onOpened }} />;
}
