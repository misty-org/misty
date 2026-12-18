import { useEffect, useMemo, useRef, useState } from "react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  OverflowFadeText,
  Text,
} from "@misty/ui";
import { threadTitleOf } from "./thread_actions";
import { threadAPI } from "./thread_api";
import { dispatchCommand } from "./thread_orchestration";
import type { AgentThreadRow } from "./thread_types";

const MAX_PROMOTE_THREADS = 20;

export function eligibleThreadsForPromotion(threads: readonly AgentThreadRow[]): AgentThreadRow[] {
  return threads.filter(
    (thread) =>
      !thread.imported &&
      !thread.promoted_project_id &&
      !thread.lease_user_id &&
      thread.queued === 0,
  );
}

export function PromoteThreadsDialog({
  open,
  spaceId,
  channelId,
  agentId,
  threads,
  titles,
  onClose,
  onPromoted,
}: {
  open: boolean;
  spaceId: string;
  channelId: string;
  agentId: string;
  threads: readonly AgentThreadRow[];
  titles: Record<string, string>;
  onClose(): void;
  onPromoted?(projectId: string): void;
}) {
  const eligible = useMemo(() => eligibleThreadsForPromotion(threads), [threads]);
  const [name, setName] = useState("");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const submitKeyRef = useRef<string | null>(null);

  useEffect(() => {
    if (!open) submitKeyRef.current = null;
  }, [open]);

  function toggle(id: string) {
    setSelectedIds((prev) => {
      if (prev.includes(id)) return prev.filter((item) => item !== id);
      if (prev.length >= MAX_PROMOTE_THREADS) return prev;
      return [...prev, id];
    });
  }

  async function submit() {
    const trimmed = name.trim();
    if (!trimmed || selectedIds.length === 0 || busy) return;
    const chosen = eligible.filter((thread) => selectedIds.includes(thread.id));
    if (!chosen.length) return;
    setBusy(true);
    setError(undefined);
    const key = (submitKeyRef.current ??= `promote:${spaceId}:${channelId}:${crypto.randomUUID()}`);
    try {
      const result = await dispatchCommand(key, () =>
        threadAPI.promoteThreads(spaceId, {
          name: trimmed,
          threads: chosen.map((thread) => ({
            conversation_id: channelId,
            thread_id: thread.id,
            agent_id: agentId,
            last_seq: thread.last_seq,
            session_version: thread.session_version,
          })),
        }),
      );
      setName("");
      setSelectedIds([]);
      onPromoted?.(result.project_id);
      onClose();
    } catch (issue) {
      setError(issue instanceof Error ? issue.message : String(issue));
    } finally {
      submitKeyRef.current = null;
      setBusy(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !busy && onClose()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Promote threads to project</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid min-w-0 gap-3">
          <Field label="Project name">
            <Input
              autoFocus
              aria-label="Project name"
              placeholder="New project name"
              value={name}
              disabled={busy}
              onChange={(event) => setName(event.target.value)}
            />
          </Field>
          <div className="flex items-center justify-between gap-2">
            <Text size="meta" tone="muted">
              Select idle threads ({selectedIds.length}/{MAX_PROMOTE_THREADS})
            </Text>
          </div>
          {eligible.length === 0 ? (
            <Text size="meta" tone="muted" wrap>
              No idle unpromoted threads are eligible right now.
            </Text>
          ) : (
            <div className="flex max-h-56 flex-col gap-1.5 overflow-y-auto rounded-lg border border-[var(--border)] p-2">
              {eligible.map((thread) => {
                const checked = selectedIds.includes(thread.id);
                const disabled = busy || (!checked && selectedIds.length >= MAX_PROMOTE_THREADS);
                const label = threadTitleOf(
                  titles[thread.id] ?? thread.title ?? undefined,
                  thread.main,
                );
                return (
                  <label
                    key={thread.id}
                    className="flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 hover:bg-[var(--surface-hover)]"
                  >
                    <Checkbox
                      checked={checked}
                      disabled={disabled}
                      aria-label={label}
                      onCheckedChange={() => toggle(thread.id)}
                    />
                    <OverflowFadeText className="text-control">{label}</OverflowFadeText>
                  </label>
                );
              })}
            </div>
          )}
          {error && (
            <Text size="meta" tone="danger" role="alert" wrap>
              {error}
            </Text>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !name.trim() || selectedIds.length === 0}
            onClick={() => void submit()}
          >
            Promote selected
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
