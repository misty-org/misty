import { useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { Forward, Hash, MessageSquare, Users } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  HoverCard,
  HoverCardRow,
  HoverCardTitle,
  InlineLink,
  Pressable,
  ReactionChip,
  SearchField,
  Surface,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { extractMessageLinks } from "@misty/work/spaces/messageFormat";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  ForwardedMessage,
  MessageReference,
  ReactionUser,
  SpaceMessage,
} from "@/features/spaces/api/dto/entities";
import { readAPISessionGeneration } from "@/api/client/session";
import { useSpaceConversationList } from "@/features/spaces/chat/spaceConversationsResource";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { conversationPath, spaceChatPath } from "@/features/spaces/chat/chatRoute";
import { conversationName } from "@/features/spaces/chat/sidebar/conversationGroups";
import {
  useCustomEmojiImageUrl,
  useSpaceCustomEmoji,
} from "@/features/spaces/chat/emoji/spaceExpressionStore";
import { spansToText } from "./messageText";

const shortDateTime = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

function ReactionUsersList({
  spaceId,
  messageId,
  emoji,
  displayLabel,
  count,
}: {
  spaceId: string;
  messageId: string;
  emoji: string;
  displayLabel: string;
  count: number;
}) {
  const [users, setUsers] = useState<ReactionUser[] | null>(null);
  useEffect(() => {
    let active = true;
    void spacesAPI
      .reactionUsers(spaceId, messageId, emoji)
      .then((found) => {
        if (active) setUsers(found);
      })
      .catch(() => {
        if (active) setUsers([]);
      });
    return () => {
      active = false;
    };
  }, [spaceId, messageId, emoji, count]);

  return (
    <>
      <HoverCardTitle>{`${displayLabel} ${count === 1 ? "1 reaction" : `${count} reactions`}`}</HoverCardTitle>
      {users === null ? null : users.length === 0 ? (
        <HoverCardRow icon={<Users />}>No details available</HoverCardRow>
      ) : (
        <HoverCardRow icon={<Users />}>
          {users
            .slice(0, 12)
            .map((u) => u.username)
            .join(", ") + (users.length > 12 ? ` and ${users.length - 12} more` : "")}
        </HoverCardRow>
      )}
    </>
  );
}

export function ReactionChipWithWho({
  spaceId,
  messageId,
  emoji,
  count,
  mine,
  disabled,
  onToggle,
}: {
  spaceId: string;
  messageId: string;
  emoji: string;
  count: number;
  mine: boolean;
  disabled: boolean;
  onToggle: () => void;
}) {
  const isCustom = emoji.startsWith("ce:");
  const customId = isCustom ? emoji.slice(3) : undefined;
  const customList = useSpaceCustomEmoji(isCustom ? spaceId : undefined);
  const customItem = customId ? customList.find((item) => item.id === customId) : undefined;
  const customUrl = useCustomEmojiImageUrl(isCustom ? spaceId : undefined, customId);
  const displayLabel = isCustom ? (customItem ? `:${customItem.name}:` : ":emoji:") : emoji;
  const customIcon = isCustom ? (
    customUrl ? (
      <img src={customUrl} alt="" className="size-4 object-contain" draggable={false} />
    ) : (
      <Text bare size="caption" tone="muted">
        {displayLabel}
      </Text>
    )
  ) : undefined;
  return (
    <HoverCard
      side="top"
      card={() => (
        <ReactionUsersList
          spaceId={spaceId}
          messageId={messageId}
          emoji={emoji}
          displayLabel={displayLabel}
          count={count}
        />
      )}
    >
      <span className="inline-flex">
        <ReactionChip
          emoji={emoji}
          icon={customIcon}
          ariaLabel={`${displayLabel}, ${count} ${count === 1 ? "reaction" : "reactions"}`}
          count={count}
          mine={mine}
          disabled={disabled}
          onToggle={onToggle}
        />
      </span>
    </HoverCard>
  );
}

export function ForwardedMessageCard({
  spaceId,
  forwarded,
}: {
  spaceId: string;
  forwarded: ForwardedMessage;
}) {
  const sourceUrl =
    forwarded.source_accessible && forwarded.message_id
      ? (() => {
          const base = forwarded.conversation_id
            ? conversationPath(spaceId, { id: forwarded.conversation_id })
            : spaceChatPath(spaceId);
          return `${base}${base.includes("?") ? "&" : "?"}message=${encodeURIComponent(forwarded.message_id)}`;
        })()
      : "";
  return (
    <Surface
      tone="card"
      radius="md"
      className="mt-1.5 flex max-w-xl flex-col gap-1 border-l-2 border-edge-strong px-3 py-2"
    >
      <div className="flex items-center gap-1.5">
        <Forward aria-hidden="true" />
        <Text size="caption" weight="semibold" tone="muted">
          Forwarded
        </Text>
        <Text size="caption" tone="bright">
          {forwarded.sender_name}
        </Text>
        {forwarded.created_at ? (
          <Text size="caption" tone="muted">
            {shortDateTime.format(new Date(forwarded.created_at))}
          </Text>
        ) : null}
      </div>
      <Text size="meta" tone="default" wrap className="whitespace-pre-wrap">
        {forwarded.preview}
      </Text>
      {sourceUrl ? (
        <div>
          <InlineLink asChild>
            <Link to={sourceUrl}>
              {forwarded.channel_name ? `Jump to #${forwarded.channel_name}` : "Jump to original"}
            </Link>
          </InlineLink>
        </div>
      ) : null}
    </Surface>
  );
}

const refCache = new Map<string, MessageReference | null>();
let refCacheGeneration = -1;

function SingleMessageReferenceCard({
  spaceId,
  messageId,
  url,
}: {
  spaceId: string;
  messageId: string;
  url: string;
}) {
  const session = readAPISessionGeneration();
  if (refCacheGeneration !== session) {
    refCache.clear();
    refCacheGeneration = session;
  }
  const key = `${spaceId}:${messageId}`;
  const [ref, setRef] = useState<MessageReference | null | undefined>(() =>
    refCache.has(key) ? refCache.get(key) : undefined,
  );
  useEffect(() => {
    if (refCache.has(key)) {
      setRef(refCache.get(key));
      return;
    }
    let active = true;
    void spacesAPI
      .messageReference(spaceId, messageId)
      .then((found) => {
        refCache.set(key, found);
        if (active) setRef(found);
      })
      .catch(() => {
        refCache.set(key, null);
        if (active) setRef(null);
      });
    return () => {
      active = false;
    };
  }, [key, spaceId, messageId]);

  if (!ref) return null;
  return (
    <Surface
      tone="card"
      radius="md"
      className="mt-1.5 flex max-w-xl flex-col gap-1 border-l-2 border-edge-strong px-3 py-2"
    >
      <div className="flex items-center gap-1.5">
        <MessageSquare aria-hidden="true" />
        <Text size="caption" weight="semibold" tone="bright">
          {ref.sender_name}
        </Text>
        <Text size="caption" tone="muted">
          {`in #${ref.channel_name}`}
        </Text>
        <Text size="caption" tone="muted">
          {shortDateTime.format(new Date(ref.created_at))}
        </Text>
      </div>
      <Text size="meta" tone="default" wrap>
        {ref.preview || "Message"}
      </Text>
      <div>
        <InlineLink asChild>
          <Link to={url}>Jump to message</Link>
        </InlineLink>
      </div>
    </Surface>
  );
}

export function MessageReferenceCards({ message }: { message: SpaceMessage }) {
  const links = useMemo(() => extractMessageLinks(message.content), [message.content]);
  if (links.length === 0) return null;
  return (
    <>
      {links.map((link) => (
        <SingleMessageReferenceCard
          key={`${link.spaceId}:${link.messageId}`}
          spaceId={link.spaceId}
          messageId={link.messageId}
          url={link.url}
        />
      ))}
    </>
  );
}

export function ForwardMessageDialog({
  spaceId,
  message,
  currentUserId,
  open,
  onOpenChange,
}: {
  spaceId: string;
  message: SpaceMessage;
  currentUserId?: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const [query, setQuery] = useState("");
  const [targetId, setTargetId] = useState<string>("__general__");
  const [note, setNote] = useState("");
  const [sending, setSending] = useState(false);
  const space = useSpacesStore((s) => s.spaces.find((item) => item.id === spaceId));
  const conversationData = useSpaceConversationList(open ? spaceId : "").data;

  const targets = useMemo(() => {
    const conversations = conversationData ?? [];
    const list: Array<{ id: string; label: string; kind: string }> = [
      {
        id: "__general__",
        label: `#${space?.general_channel_name || "general"}`,
        kind: "Channel",
      },
    ];
    for (const conv of conversations) {
      if (conv.kind === "voice" || conv.archived_at || conv.joined === false) continue;
      if (conv.permissions && !conv.permissions.includes("messages.write")) continue;
      const isDirect = conv.audience === "direct" || conv.audience === "group";
      list.push({
        id: conv.id,
        label: isDirect ? conversationName(conv, currentUserId) : `#${conv.title}`,
        kind: isDirect ? "Direct" : conv.kind === "forum" ? "Forum" : "Channel",
      });
    }
    const needle = query.trim().toLowerCase();
    return needle ? list.filter((item) => item.label.toLowerCase().includes(needle)) : list;
  }, [conversationData, currentUserId, query, space?.general_channel_name]);

  const send = async () => {
    if (sending) return;
    setSending(true);
    try {
      const destId = targetId === "__general__" ? "" : targetId;
      await spacesAPI.forwardMessage(spaceId, message.id, destId, note.trim());
      onOpenChange(false);
      setNote("");
      notify({ message: "Message forwarded." });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not forward this message.",
        tone: "error",
      });
    } finally {
      setSending(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Forward message</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <Surface tone="card" radius="md" className="px-3 py-2">
            <Text size="caption" weight="semibold" tone="muted">
              {message.sender_name}
            </Text>
            <Text size="meta" tone="default" wrap>
              {spansToText(message.content) || "Attachment"}
            </Text>
          </Surface>
          <Field label="Send to (same Space)">
            <SearchField
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              placeholder="Search channels or DMs"
              aria-label="Search destination"
            />
          </Field>
          <div className="flex max-h-44 flex-col gap-1 overflow-y-auto rounded-md border border-edge-faint p-1.5">
            {targets.map((item) => (
              <Pressable
                key={item.id}
                onClick={() => setTargetId(item.id)}
                className={`flex items-center justify-between rounded-sm px-2.5 py-1.5 text-left hover:bg-row-hover ${
                  targetId === item.id ? "bg-control-active" : ""
                }`}
              >
                <div className="flex min-w-0 items-center gap-1.5">
                  <Hash className="shrink-0" aria-hidden="true" />
                  <Text size="control" tone={targetId === item.id ? "bright" : "default"}>
                    {item.label}
                  </Text>
                </div>
                <Text size="caption" tone="muted">
                  {item.kind}
                </Text>
              </Pressable>
            ))}
          </div>
          <Field label="Add a note (optional)">
            <Textarea
              rows={2}
              value={note}
              onChange={(event) => setNote(event.target.value)}
              placeholder="Add context..."
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button type="button" variant="quiet" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button type="button" variant="primary" disabled={sending} onClick={() => void send()}>
            Forward
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
