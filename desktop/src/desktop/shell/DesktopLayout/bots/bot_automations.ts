import { useCallback, useEffect, useMemo, useState } from "react";
import { notify } from "@misty/ui";
import {
  createBotAutomationsApi,
  type SaveBotAutomationInput,
} from "@misty/work/bots/bot_automations_api";
import {
  isWaitingLate,
  needsScriptApproval,
  pausedByFailures,
} from "@misty/work/bots/automation_state";
import type { BotAutomationRecord } from "@misty/work/bots/bot_automation_types";
import { subscribeAccountEvents } from "@/api/account_events";
import { apiRequest } from "@/api/client/request";
import { errorText } from "@/shared/lib/format";

const automationsRoute = "/automations";

/** Where the Bots' schedules open: all of them, one Bot's, or one of them beside the list. */
export function automationsPath(open: { bot?: string; automation?: string } = {}): string {
  const query = new URLSearchParams();
  if (open.bot) query.set("bot", open.bot);
  if (open.automation) query.set("automation", open.automation);
  if (!query.size) query.set("view", "bots");
  return `${automationsRoute}?${query.toString()}`;
}

/** What an address of Automations points at. */
export function automationsPlace(route: string) {
  const query = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "");
  return { bot: query.get("bot") ?? "", automation: query.get("automation") ?? "" };
}

/** When each of the owner's Bots next works by itself. One with nothing scheduled isn't in it. */
export function useNextRuns(account: string): ReadonlyMap<string, string> {
  const [next, setNext] = useState<ReadonlyMap<string, string>>(new Map());
  useEffect(() => {
    if (!account) return;
    let live = true;
    const api = createBotAutomationsApi(apiRequest);
    const load = () =>
      void api
        .list()
        .then((rows) => {
          if (!live) return;
          const soonest = new Map<string, string>();
          for (const { bot_id, enabled, deleted_at, next_run_at } of rows) {
            if (!enabled || deleted_at || !next_run_at) continue;
            const known = soonest.get(bot_id);
            if (!known || Date.parse(next_run_at) < Date.parse(known))
              soonest.set(bot_id, next_run_at);
          }
          setNext(soonest);
        })
        // The next event or coming back online reads it again.
        .catch(() => undefined);
    load();
    const stop = subscribeAccountEvents(account, ({ topic }) => {
      if (topic === "reset" || topic === "bot_automation") load();
    });
    window.addEventListener("online", load);
    return () => {
      live = false;
      window.removeEventListener("online", load);
      stop();
    };
  }, [account]);
  return next;
}

/** A coming time as briefly as it is clear: "9:00 AM" today, "Mon 9:00 AM" this week, then the date. */
export function nextRunText(at: string, now = new Date()): string {
  const when = new Date(at);
  const days = (when.getTime() - now.getTime()) / 86_400_000;
  if (days >= 6) return when.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  return when.toLocaleTimeString(undefined, {
    ...(when.toDateString() === now.toDateString() ? {} : { weekday: "short" }),
    hour: "numeric",
    minute: "2-digit",
  });
}

/** Why an automation needs its owner, or nothing. */
export const automationNote = (automation: BotAutomationRecord) =>
  pausedByFailures(automation)
    ? "Paused after it failed five times"
    : isWaitingLate(automation)
      ? "Waits until its computer is back on"
      : needsScriptApproval(automation)
        ? "Its script waits for your OK"
        : "";

/** What one Bot, or every Bot, does by itself, kept current. A removed one can be brought back. */
export function useBotAutomations({ account, botId }: { account: string; botId?: string }) {
  const api = useMemo(() => createBotAutomationsApi(apiRequest), []);
  /** Nothing until the first read, so a failed one never looks like an empty list. */
  const [items, setItems] = useState<BotAutomationRecord[] | null>(null);
  const [problem, setProblem] = useState("");

  const load = useCallback(async () => {
    try {
      const rows = await api.list({ botId });
      setItems(rows.filter((item) => !item.deleted_at));
      setProblem("");
    } catch (error) {
      setProblem(errorText(error));
    }
  }, [api, botId]);

  useEffect(() => {
    void load();
    return subscribeAccountEvents(account, ({ topic }) => {
      if (topic === "reset" || topic === "bot_automation") void load();
    });
  }, [account, load]);

  const put = (saved: BotAutomationRecord) =>
    setItems((current) => [...(current ?? []).filter((item) => item.id !== saved.id), saved]);

  const act = async <T>(work: () => Promise<T>): Promise<T | undefined> => {
    try {
      return await work();
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
      return undefined;
    }
  };

  const remove = (automation: BotAutomationRecord) =>
    act(async () => {
      await api.trash(automation.id);
      setItems((current) => (current ?? []).filter((item) => item.id !== automation.id));
      notify({
        message: `Removed “${automation.name}”`,
        action: {
          label: "Undo",
          onSelect: () => void act(async () => put(await api.restore(automation.id))),
        },
      });
    });

  return {
    api,
    items,
    problem,
    load,
    put,
    act,
    remove,
    save: (input: SaveBotAutomationInput) => act(async () => put(await api.save(input))),
    setEnabled: (automation: BotAutomationRecord, enabled: boolean) =>
      act(async () => put(await api.setEnabled(automation.id, enabled))),
  };
}
