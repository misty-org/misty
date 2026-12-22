import { useCallback, useEffect, useRef, useState } from "react";
import { WebhookTriggers, type WebhookTriggerDraft } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { useHostsStore } from "@/features/account";
import { StrayAutomations } from "./StrayAutomations";
import { useAutomationOwners } from "./automation_owners";
import { triggerSession, type TriggerRecord } from "./event_triggers";
import { useAutomationTargets, type AutomationProps } from "./use_automation";

type Session = ReturnType<typeof triggerSession>;
type Props = Pick<AutomationProps, "spaceId" | "channels" | "workspace" | "onEditingChange"> & {
  accountId: string;
};
function failure(error: unknown) {
  switch ((error as { status?: number })?.status) {
    case 400:
      return "Check your webhook prompt, event names and filters.";
    case 401:
    case 403:
      return "You no longer have access to this private agent chat.";
    case 404:
      return "Check the webhook and update your Misty server if Events is unavailable.";
    case 409:
      return "Choose a computer with remote control enabled.";
    case 412:
      return "The webhook changed. Close this editor and refresh before editing.";
    default:
      return "Couldn’t verify this action. Refresh before trying again.";
  }
}

export function EventTriggersPanel({
  spaceId,
  accountId,
  channels,
  workspace,
  onEditingChange,
}: Props) {
  const owners = useAutomationOwners(accountId, spaceId, workspace);
  const target = useAutomationTargets(
    spaceId,
    channels.filter((c) => c.audience === "single"),
  );
  const [entries, setEntries] = useState<TriggerRecord[]>([]);
  const [signingKeyFor, setKey] = useState<string>();
  const [error, setError] = useState<string>();
  const [loading, setLoading] = useState(true);
  const [ready, setReady] = useState(false);
  const session = useRef<Session | undefined>(undefined);
  const pending = useRef(false);
  const act = useCallback(async (fn: (s: Session) => Promise<() => void>) => {
    const current = session.current;
    if (!current || pending.current) return false;
    pending.current = true;
    setError(undefined);
    setLoading(true);
    try {
      const commit = await fn(current);
      if (current !== session.current) return false;
      commit();
      return true;
    } catch (cause) {
      if (current === session.current) setError(failure(cause));
      return false;
    } finally {
      if (current === session.current) {
        pending.current = false;
        setLoading(false);
      }
    }
  }, []);
  const refresh = useCallback(() => {
    void useHostsStore
      .getState()
      .load()
      .catch(() => undefined);
    void act(async (s) => {
      const rows = await s.list();
      return () => {
        setEntries(rows);
        setReady(true);
      };
    });
  }, [act]);
  useEffect(() => {
    const current = triggerSession(accountId, spaceId);
    session.current = current;
    pending.current = false;
    const clear = () => {
      current.close();
      session.current = undefined;
      setEntries([]);
      setKey(undefined);
      setReady(false);
      setError("Reconnect to this Space to manage events.");
    };
    window.addEventListener(apiSessionInvalidEvent, clear);
    refresh();
    return () => {
      window.removeEventListener(apiSessionInvalidEvent, clear);
      current.close();
      session.current = undefined;
    };
  }, [spaceId, accountId, refresh]);
  const visible = entries.filter(({ row }) =>
    channels.some(
      (c) =>
        c.id === row.channelId &&
        c.space_id === spaceId &&
        c.kind === "agent" &&
        c.audience === "single" &&
        c.readable !== false &&
        !c.archived_at,
    ),
  );
  const issued = visible.find((item) => item.row.id === signingKeyFor);
  const dismiss = (id: string) => {
    session.current?.dismiss(id);
    setKey((current) => (current === id ? undefined : current));
  };
  useEffect(() => {
    if (signingKeyFor && !issued) dismiss(signingKeyFor);
  }, [signingKeyFor, issued]);
  function find(id: string) {
    const entry = visible.find((item) => item.row.id === id);
    if (!entry) throw new Error("Webhook unavailable.");
    return entry;
  }
  const save = (draft: WebhookTriggerDraft, id?: string, rotate = false) =>
    act(async (s) => {
      const prior = id ? find(id) : undefined;
      if (
        !ready ||
        !target.available.some((c) => c.id === draft.channelId) ||
        (draft.enabled && !target.canQueue(draft.channelId, draft.deviceId))
      )
        throw new Error("Unavailable destination.");
      const saved = await s.save(draft, prior, rotate);
      return () => {
        setEntries((rows) =>
          prior ? rows.map((old) => (old.row.id === id ? saved : old)) : [saved, ...rows],
        );
        if (!prior) owners.claim(saved.row.id);
        if (!prior || rotate) setKey(saved.row.id);
      };
    });
  const copy = (id: string, secret: boolean) =>
    act(async (s) => {
      await s.copy(find(id), secret);
      return () => {};
    });
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <WebhookTriggers
        triggers={visible.filter((item) => owners.here(item.row.id)).map((item) => item.row)}
        channels={ready ? target.available.map((c) => ({ value: c.id, label: c.title })) : []}
        devices={
          target.loaded && !target.error
            ? target.hosts.map((d) => ({ value: d.id, label: d.name || "Computer" }))
            : []
        }
        busy={loading}
        error={error ?? (target.error ? "Refresh to check your computers." : undefined)}
        signingKeyFor={issued?.row.id}
        onEditingChange={onEditingChange}
        onSave={save}
        onCopyAddress={(id) => copy(id, false)}
        onCopySigningKey={(id) => copy(id, true)}
        onDismissSigningKey={dismiss}
        onRefresh={refresh}
        onRotateKey={(id) => save(find(id).row, id, true)}
        onSetEnabled={(id, enabled) => save({ ...find(id).row, enabled }, id)}
        onDelete={(id) =>
          act(async (s) => {
            await s.remove(find(id));
            return () => {
              owners.forget(id);
              setEntries((rows) => rows.filter((item) => item.row.id !== id));
            };
          })
        }
      />
      <StrayAutomations
        items={owners.strays(visible.map(({ row }) => row))}
        disabled={loading}
        onAdd={owners.claim}
      />
    </div>
  );
}
