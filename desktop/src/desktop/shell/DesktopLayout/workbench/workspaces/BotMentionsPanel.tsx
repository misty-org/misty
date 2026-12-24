import { RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  ActivitySection,
  Badge,
  Button,
  IconButton,
  RowTools,
  Surface,
  Text,
  Textarea,
  notify,
} from "@misty/ui";
import {
  listOwnerBotMentions,
  mentionStates,
  publishOwnerBotMention,
  updateOwnerBotMention,
  type OwnerBotMention,
} from "@misty/work/bots/bots_api";
import { apiRequest } from "@/api/client/request";
import { errorText } from "@/shared/lib/format";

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
      const items = await listOwnerBotMentions(apiRequest, botId);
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
        const updated = await updateOwnerBotMention(apiRequest, {
          botId,
          mentionId: mention.id,
          draftBody: text,
          expectedRevision: mention.revision,
        });
        setMentions((prev) => prev.map((m) => (m.id === updated.id ? updated : m)));
        setDrafts((prev) => ({ ...prev, [updated.id]: updated.draft_body }));
        notify({ message: "Draft kept privately." });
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
        notify({ message: "Write a draft reply before posting.", tone: "error" });
        return;
      }
      setBusyId(mention.id);
      try {
        const res = await publishOwnerBotMention(apiRequest, {
          botId,
          mentionId: mention.id,
          body: text,
        });
        setMentions((prev) => prev.map((m) => (m.id === res.mention.id ? res.mention : m)));
        notify({ message: "Posted reviewed reply to Space as you." });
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
        const updated = await updateOwnerBotMention(apiRequest, {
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
      title="Space mentions"
      subject={activeMentions.length > 0 ? String(activeMentions.length) : undefined}
      end={
        <RowTools>
          <IconButton label="Refresh Space mentions" onClick={() => void load()} disabled={loading}>
            <RefreshCw />
          </IconButton>
        </RowTools>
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
            No Space mentions yet. Replies stay private until you post them as yourself.
          </Text>
        ) : (
          <div className="flex flex-col gap-2">
            {activeMentions.map((mention) => {
              const draftValue = drafts[mention.id] ?? mention.draft_body;
              const isBusy = busyId === mention.id;
              const isPublished = mention.status === "published";
              return (
                <Surface
                  key={mention.id}
                  tone="none"
                  edge="hairline"
                  radius="md"
                  data-testid={`bot-mention-card-${mention.id}`}
                  className="flex flex-col gap-2 p-2.5"
                >
                  <div className="flex items-center justify-between gap-2">
                    <Text size="caption" tone="muted">
                      {`Message ${mention.source_message_id} in Space ${mention.space_id}`}
                    </Text>
                    <Badge tone={mentionStates[mention.status].tone}>
                      {mentionStates[mention.status].label}
                    </Badge>
                  </div>

                  {isPublished ? (
                    <Text size="caption" wrap>
                      {mention.draft_body || "Posted reply."}
                    </Text>
                  ) : (
                    <>
                      <Textarea
                        aria-label={`Draft reply for mention ${mention.id}`}
                        value={draftValue}
                        onChange={(e) =>
                          setDrafts((prev) => ({ ...prev, [mention.id]: e.target.value }))
                        }
                        placeholder="Edit the private draft before posting as yourself…"
                        rows={3}
                        className="resize-y"
                      />
                      <div className="flex items-center justify-between gap-1.5">
                        <Button
                          size="sm"
                          variant="quiet"
                          disabled={isBusy}
                          onClick={() => void handleDismiss(mention)}
                        >
                          Drop
                        </Button>
                        <div className="flex items-center gap-1.5">
                          <Button
                            size="sm"
                            variant="secondary"
                            disabled={isBusy || !draftValue.trim()}
                            onClick={() => void handleSaveDraft(mention)}
                          >
                            Save draft
                          </Button>
                          <Button
                            size="sm"
                            variant="primary"
                            disabled={isBusy || !draftValue.trim()}
                            onClick={() => void handlePublish(mention)}
                          >
                            Post
                          </Button>
                        </div>
                      </div>
                    </>
                  )}
                </Surface>
              );
            })}
          </div>
        )}
      </div>
    </ActivitySection>
  );
}
