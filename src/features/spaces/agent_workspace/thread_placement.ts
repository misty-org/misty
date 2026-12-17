// Adapted from T3's ThreadSettlementService (3230a8a3, MIT © 2026 T3 Tools
// Inc.). Automatic placement here is a reader-local view of authorized rows.
// It never sends a lifecycle change, starts a turn, or schedules a retry.
import { useLayoutEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { mutateState, readDeviceState } from "@/features/settings";
import type { readThreadOptions } from "@/features/settings/thread_options";
import { isRunning, type HubThreadRow } from "./hub_live";

type Options = Pick<ReturnType<typeof readThreadOptions>, "autoSettle" | "limitSnooze" | "days">;
type Exceptions = Record<string, string>;
type Placement = "settled" | "snoozed";
const reference = (row: HubThreadRow) => JSON.stringify([row.conversation_id, row.id]);
const revision = (row: HubThreadRow) =>
  JSON.stringify([row.last_activity_at, row.last_seq, row.last_outcome_at, row.limited_until]);

export function automaticPlacement(
  row: HubThreadRow,
  options: Options,
  now: number,
): Placement | undefined {
  if (!options.autoSettle && !options.limitSnooze) return;
  // Require affirmative read and queue information, including on older hosts.
  if (
    row.archived_at ||
    row.pinned_at ||
    row.settled_at ||
    isRunning(row) ||
    row.lease_device_id ||
    row.active_turn_id ||
    row.can_approve ||
    row.queued !== 0 ||
    row.importing !== false ||
    row.last_seq == null ||
    row.read_seq == null ||
    !Number.isSafeInteger(row.last_seq) ||
    !Number.isSafeInteger(row.read_seq) ||
    row.last_seq > row.read_seq
  )
    return;
  const lastActivity = Date.parse(row.last_activity_at);
  const lastOutcome = row.last_outcome_at ? Date.parse(row.last_outcome_at) : 0;
  const lastSnooze = row.snoozed_until ? Date.parse(row.snoozed_until) : 0;
  const reset =
    row.last_outcome === "limited" && row.limited_until ? Date.parse(row.limited_until) : 0;
  const activity = Math.max(lastActivity, lastOutcome, lastSnooze);
  if (!Number.isFinite(activity) || !Number.isFinite(reset) || activity > now) return;
  if (row.last_outcome === "limited" && reset > now)
    return options.limitSnooze ? "snoozed" : undefined;
  if (options.autoSettle && now - Math.max(activity, reset) >= options.days * 86_400_000)
    return "settled";
}

function exceptions(state: unknown): Exceptions {
  if (state === null) return {};
  if (
    typeof state !== "object" ||
    Array.isArray(state) ||
    Object.values(state).some((v) => typeof v !== "string")
  )
    throw new Error("Unreadable thread preferences");
  return state as Exceptions;
}

export function useThreadPlacement(
  scopeKey: string | undefined,
  spaceId: string,
  options: Options,
  now: number,
) {
  const key =
    scopeKey && (options.autoSettle || options.limitSnooze)
      ? "thread-placement.v1:" + scopeKey
      : undefined;
  const [local, setLocal] = useState<{ key: string; exceptions: Exceptions }>();
  const [saving, setSaving] = useState(new Set<string>());
  const active = useRef<AbortController | null>(null);
  useLayoutEffect(() => {
    if (!key) return;
    const controller = new AbortController();
    active.current = controller;
    void readDeviceState<Exceptions>(key)
      .then(({ state }) => {
        if (!controller.signal.aborted) setLocal({ key, exceptions: exceptions(state) });
      })
      .catch(() => {
        if (!controller.signal.aborted)
          notify({
            message: "Couldn't load automatic thread placement on this device.",
            tone: "error",
          });
      });
    return () => controller.abort();
  }, [key]);
  const current = key && key === local?.key ? local.exceptions : undefined;
  function placement(row: HubThreadRow) {
    if (
      !current ||
      (row.space_id && row.space_id !== spaceId) ||
      current[reference(row)] === revision(row)
    )
      return;
    return automaticPlacement(row, options, now);
  }
  // Keep an explicitly reopened thread active until this version changes.
  // Store only identifiers and activity stamps, scoped by user/profile/Space.
  async function reveal(row: HubThreadRow, derived: boolean, manual: () => void) {
    if (!derived) manual();
    const signal = active.current?.signal;
    if (!key || !current || !signal || signal.aborted || (row.space_id && row.space_id !== spaceId))
      return;
    const id = reference(row);
    const stamp = revision(row);
    setSaving((previous) => new Set(previous).add(id));
    try {
      await mutateState<Exceptions>(
        key,
        () => ({}),
        (state) => {
          signal.throwIfAborted();
          return { ...exceptions(state), [id]: stamp };
        },
      );
      if (!signal.aborted)
        setLocal((previous) =>
          previous?.key === key
            ? { key, exceptions: { ...previous.exceptions, [id]: stamp } }
            : previous,
        );
    } catch {
      if (!signal.aborted)
        notify({ message: "Couldn't keep this thread active on this device.", tone: "error" });
    } finally {
      setSaving((previous) => {
        const next = new Set(previous);
        next.delete(id);
        return next;
      });
    }
  }
  return { placement, reveal, busy: (row: HubThreadRow) => !!key && saving.has(reference(row)) };
}
