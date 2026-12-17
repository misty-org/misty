import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { setThreadLifecycle, type HubThreadRow, type HubThreadPatch } from "./hub_live";

type Patch = Partial<HubThreadRow>;

export function useThreadLifecycle(
  spaceId: string,
  threads: readonly HubThreadRow[],
  reload?: () => void | Promise<void>,
) {
  const [overrides, setOverrides] = useState(new Map<string, Patch>());
  const [busy, setBusy] = useState(new Set<string>());
  const live = useRef(false);
  useLayoutEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);

  const mergedThreads = useMemo(
    () =>
      threads.map((row) => (overrides.has(row.id) ? { ...row, ...overrides.get(row.id) } : row)),
    [threads, overrides],
  );

  async function applyLifecycle(
    thread: HubThreadRow,
    patch: HubThreadPatch,
    optimistic: Patch,
    successMessage: string,
  ) {
    const id = thread.id;
    if (!live.current || busy.has(id)) return;
    const put = (fields?: Patch) =>
      setOverrides((prev) => {
        const next = new Map(prev);
        if (fields) next.set(id, fields);
        else next.delete(id);
        return next;
      });
    setBusy((prev) => new Set(prev).add(id));
    const previous = overrides.get(id);
    // Settling and snoozing are mutually exclusive on the server.
    const reset =
      "settled" in patch && patch.settled
        ? { snoozed_until: null }
        : "snoozed_until" in patch && patch.snoozed_until
          ? { settled_at: null }
          : {};
    put({ ...previous, ...optimistic, ...reset });
    try {
      const result = await setThreadLifecycle(spaceId, thread.conversation_id, id, patch);
      if (!live.current) return;
      if ("pinned_at" in result)
        put({ ...previous, pinned_at: result.pinned_at, pin_order: result.pin_order });
      else if ("group_name" in result)
        put({
          ...previous,
          settled_at: result.settled_at,
          snoozed_until: result.snoozed_until,
          group_name: result.group_name,
        });
      notify({ message: successMessage });
      if (reload) {
        try {
          await reload();
        } catch {
          if (live.current) notify({ message: "Couldn't refresh threads.", tone: "error" });
          return;
        }
        // Never mask a newer server value after the refresh.
        if (live.current) put();
      }
    } catch (cause) {
      if (!live.current) return;
      put(previous);
      if ("group_name" in patch) throw cause;
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't update thread.",
        tone: "error",
      });
    } finally {
      if (live.current)
        setBusy((prev) => {
          const next = new Set(prev);
          next.delete(id);
          return next;
        });
    }
  }
  return { busy, mergedThreads, applyLifecycle };
}
