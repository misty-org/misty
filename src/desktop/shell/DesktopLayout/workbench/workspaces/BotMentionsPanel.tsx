import { Check, RefreshCw, Send, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { ActivitySection, Badge, Button, IconButton, Text, notify } from "@misty/ui";
import {
  listOwnerBotMentions,
  publishOwnerBotMention,
  updateOwnerBotMention,
  type OwnerBotMention,
} from "@/features/sessions/bot_server_api";
import { errorText } from "@/shared/lib/format";

function mentionTone(status: OwnerBotMention["status"]): "green" | "amber" | undefined {
  switch (status) {
    case "published":
      return "green";
    case "draft_ready":
      return "amber";
    default:
      return undefined;
  }
}

function mentionLabel(status: OwnerBotMention["status"]): string {
  switch (status) {
    case "pending":
      return "Needs draft";
    case "draft_ready":
      return "Draft ready";
    case "published":
      return "Published";
    case "dismissed":
      return "Dismissed";
  }
}

export function BotMentionsPanel({ botId }: { botId: string }) {
  const [mentions, setMentions] = useState<OwnerBotMention[]>([]);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const items = await listOwnerBotMentions(botId);
      setMentions(items);
      setDrafts((prev) => {
        const next = { ...prev };
        for (const item of items) {
          if (next[item.id] === undefined) {
            next[item.id] = item.draft_body;
          }
        }
        return next;
      });
    } catch (err) {
      const msg = errorText(err);
      if (/no longer exists|not found|404/i.test(msg)) {
        setMentions([]);
      } else {
        setError(msg);
      }
    } finally {
      setLoading(false);
    }
  }, [botId]);

  useEffect(() => {
    void load();
  }, [load]);

  const handleSaveDraft = useCallback(
    async (mention: OwnerBotMention) => {
      const text = (drafts[mention.id] ?? "").trim();
      if (!text) return;
      setBusyId(mention.id);
      try {
        const updated = await updateOwnerBotMention({
          botId,
          mentionId: mention.id,
          draftBody: text,
          expectedRevision: mention.revision,
        });
        setMentions((prev) => prev.map((m) => (m.id === updated.id ? updated : m)));
        setDrafts((prev) => ({ ...prev, [updated.id]: updated.draft_body }));
        notify({ message: "Draft saved privately." });
      } catch (err) {
        notify({ message: errorText(err), tone: "error" });
      } finally {
        setBusyId(null);
      }
    },
    [botId, drafts],
  );

  const handlePublish = useCallback(
    async (mention: OwnerBotMention) => {
      const text = (drafts[mention.id] ?? mention.draft_body).trim();
      if (!text) {
        notify({ message: "Write a draft reply before publishing.", tone: "error" });
        return;
      }
      setBusyId(mention.id);
      try {
        const res = await publishOwnerBotMention({
          botId,
          mentionId: mention.id,
          body: text,
        });
        setMentions((prev) => prev.map((m) => (m.id === res.mention.id ? res.mention : m)));
        notify({ message: "Published reviewed reply to Space." });
      } catch (err) {
        notify({ message: errorText(err), tone: "error" });
      } finally {
        setBusyId(null);
      }
    },
    [botId, drafts],
  );

  const handleDismiss = useCallback(
    async (mention: OwnerBotMention) => {
      setBusyId(mention.id);
      try {
        const updated = await updateOwnerBotMention({
          botId,
          mentionId: mention.id,
          status: "dismissed",
          expectedRevision: mention.revision,
        });
        setMentions((prev) => prev.map((m) => (m.id === updated.id ? updated : m)));
      } catch (err) {
        notify({ message: errorText(err), tone: "error" });
      } finally {
        setBusyId(null);
      }
    },
    [botId],
  );

  const activeMentions = mentions.filter((m) => m.status !== "dismissed");

  return (
    <ActivitySection
      title="Mentions"
      subject={activeMentions.length > 0 ? String(activeMentions.length) : undefined}
      end={
        <IconButton
          label="Refresh Space mentions"
          size="sm"
          onClick={() => void load()}
          disabled={loading}
        >
          <RefreshCw />
        </IconButton>
      }
    >
      <div data-testid="bot-mentions-panel" className="flex flex-col gap-2">
        {error ? (
          <Text size="caption" tone="danger" wrap>
            {error}
          </Text>
        ) : null}

        {activeMentions.length === 0 ? (
          <Text size="meta" tone="muted" wrap className="px-1 py-1">
            No mentions yet.
          </Text>
        ) : (
          <div className="flex flex-col gap-2">
            {activeMentions.map((mention) => {
              const draftValue = drafts[mention.id] ?? mention.draft_body;
              const isBusy = busyId === mention.id;
              const isPublished = mention.status === "published";
              return (
                <div
                  key={mention.id}
                  data-testid={`bot-mention-card-${mention.id}`}
                  className="flex flex-col gap-2 rounded-md border border-charcoal-border bg-[var(--color-surface-subtle)] p-2.5"
                >
                  <div className="flex items-center justify-between gap-2">
                    <Text size="caption" tone="muted" className="truncate">
                      Space {mention.space_id} · Message {mention.source_message_id}
                    </Text>
                    <Badge tone={mentionTone(mention.status)}>{mentionLabel(mention.status)}</Badge>
                  </div>

                  {isPublished ? (
                    <Text size="caption" wrap>
                      {mention.draft_body || "Published reply."}
                    </Text>
                  ) : (
                    <>
                      <textarea
                        aria-label={`Draft reply for mention ${mention.id}`}
                        value={draftValue}
                        onChange={(e) =>
                          setDrafts((prev) => ({ ...prev, [mention.id]: e.target.value }))
                        }
                        placeholder="Write or edit the reply to publish to this Space…"
                        rows={3}
                        className="w-full resize-y rounded-md border border-charcoal-border bg-[var(--color-surface)] px-2 py-1.5 text-[12px] text-[var(--color-text)] placeholder:text-[var(--color-text-muted)] focus:outline-none"
                      />
                      <div className="flex items-center justify-end gap-1.5">
                        <Button
                          size="sm"
                          variant="secondary"
                          icon={X}
                          disabled={isBusy}
                          onClick={() => void handleDismiss(mention)}
                        >
                          Dismiss
                        </Button>
                        <Button
                          size="sm"
                          variant="secondary"
                          icon={Check}
                          disabled={isBusy || !draftValue.trim()}
                          onClick={() => void handleSaveDraft(mention)}
                        >
                          Save draft
                        </Button>
                        <Button
                          size="sm"
                          variant="primary"
                          icon={Send}
                          disabled={isBusy || !draftValue.trim()}
                          onClick={() => void handlePublish(mention)}
                        >
                          Publish reply
                        </Button>
                      </div>
                    </>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </ActivitySection>
  );
}
