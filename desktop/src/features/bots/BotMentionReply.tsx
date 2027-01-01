import { useEffect, useState } from "react";
import { Button, Surface, Text, Textarea, notify } from "@misty-ui/desktop";
import {
  listOwnerBotMentions,
  publishOwnerBotMention,
  updateOwnerBotMention,
  type OwnerBotMention,
} from "@misty/agent-kit/bots/botsApi";
import { apiRequest } from "@api/client/request";
import { errorText } from "@shared/lib/format";

/** A reply a Bot wrote for a Space. It stays private until its owner posts it as themselves. */
export function BotMentionReply({
  botId,
  mention,
  draft,
}: {
  botId: string;
  mention: { messageId: string; channel: string };
  draft: string;
}) {
  const [record, setRecord] = useState<OwnerBotMention | null>(null);
  const [text, setText] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const { messageId, channel } = mention;

  useEffect(() => {
    let live = true;
    void listOwnerBotMentions(apiRequest, botId)
      .then((all) => {
        if (live) setRecord(all.find((item) => item.source_message_id === messageId) ?? null);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [botId, messageId]);

  if (!record || record.status === "dismissed") return null;
  if (record.status === "published")
    return (
      <Text as="p" size="meta" tone="muted" className="mx-auto w-full max-w-209 px-4 pt-1">
        {`Posted in ${channel}`}
      </Text>
    );
  const body = text ?? (record.draft_body || draft);
  const run = async (work: () => Promise<OwnerBotMention>) => {
    setBusy(true);
    try {
      setRecord(await work());
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="mx-auto w-full max-w-209 px-4 pt-2">
      <Surface
        tone="card"
        edge="hairline"
        radius="xl"
        data-testid="bot-mention-reply"
        className="flex flex-col gap-3 p-4"
      >
        <Text size="control" weight="semibold" tone="bright">
          {`Reply in ${channel}`}
        </Text>
        <Textarea
          aria-label={`Reply in ${channel}`}
          rows={3}
          value={body}
          maxLength={3000}
          onChange={(event) => setText(event.target.value)}
        />
        <div className="flex items-center justify-between gap-2">
          <Button
            variant="quiet"
            disabled={busy}
            onClick={() =>
              void run(() =>
                updateOwnerBotMention(apiRequest, {
                  botId,
                  mentionId: record.id,
                  status: "dismissed",
                  expectedRevision: record.revision,
                }),
              )
            }
          >
            Drop
          </Button>
          <Button
            variant="primary"
            disabled={busy || !body.trim()}
            onClick={() =>
              void run(
                async () =>
                  (
                    await publishOwnerBotMention(apiRequest, {
                      botId,
                      mentionId: record.id,
                      body: body.trim(),
                    })
                  ).mention,
              )
            }
          >
            Post
          </Button>
        </div>
      </Surface>
    </div>
  );
}
