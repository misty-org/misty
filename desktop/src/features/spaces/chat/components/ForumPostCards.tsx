import { useMemo } from "react";
import { Archive } from "lucide-react";
import { Badge, CountMark, Pressable, Text } from "@misty-ui/desktop";
import { classifyAttachment } from "@misty/work/spaces/attachmentKinds";
import type {
  ForumLayout,
  SpaceForumTag,
  SpaceMessage,
  SpaceThread,
} from "@/features/spaces/api/dto/entities";
import { ChatAvatar } from "./ChatAvatar";
import { useAttachmentBlob } from "./attachmentBlobCache";
import { spansToText } from "./messageText";

const shortDate = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

function PostImageThumb({
  spaceId,
  message,
  wide = false,
}: {
  spaceId: string;
  message: SpaceMessage;
  wide?: boolean;
}) {
  const imageAttachment = useMemo(
    () =>
      (message.attachments ?? []).find((att) => {
        const kind = classifyAttachment(att.display_name, att.mime_type);
        return (kind === "image" || kind === "gif") && !att.spoiler;
      }),
    [message.attachments],
  );
  const { url } = useAttachmentBlob(
    imageAttachment ? spaceId : "",
    imageAttachment?.id ?? "",
    Boolean(imageAttachment),
  );
  if (!imageAttachment || !url) return null;
  return (
    <div
      className={
        wide
          ? "aspect-video w-full overflow-hidden rounded-md bg-row-hover"
          : "size-16 shrink-0 overflow-hidden rounded-md bg-row-hover"
      }
    >
      <img
        src={url}
        alt={imageAttachment.alt_text || imageAttachment.display_name}
        className="size-full object-cover"
      />
    </div>
  );
}

export function ForumPostCards({
  spaceId,
  layout,
  posts,
  tagsById,
  selectedThreadId,
  onSelect,
}: {
  spaceId: string;
  layout: ForumLayout;
  posts: SpaceThread[];
  tagsById: Map<string, SpaceForumTag>;
  selectedThreadId: string;
  onSelect: (rootId: string, root: SpaceMessage) => void;
}) {
  if (layout === "gallery") {
    return (
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {posts.map((post) => {
          const title = post.name || spansToText(post.root.content) || "Post";
          const body = spansToText(post.root.content);
          const selected = selectedThreadId === post.root.id;
          return (
            <Pressable
              key={post.root.id}
              onClick={() => onSelect(post.root.id, post.root)}
              className={`flex flex-col gap-2.5 rounded-lg border p-3 text-left transition-colors hover:bg-row-hover ${
                selected ? "border-edge-strong bg-row-hover" : "border-edge-faint"
              }`}
            >
              <PostImageThumb spaceId={spaceId} message={post.root} wide />
              <div className="flex min-w-0 items-start justify-between gap-2">
                <Text size="control" weight="semibold" tone="bright" className="min-w-0">
                  {title}
                </Text>
                <CountMark count={post.unread_count} label={`${post.unread_count} unread`} />
              </div>
              {body && body !== title ? (
                <Text size="meta" tone="muted" className="min-w-0">
                  {body}
                </Text>
              ) : null}
              {(post.tag_ids ?? []).length > 0 ? (
                <div className="flex flex-wrap gap-1">
                  {(post.tag_ids ?? []).map((id) => {
                    const tag = tagsById.get(id);
                    if (!tag) return null;
                    return (
                      <Badge key={id}>{`${tag.emoji ? `${tag.emoji} ` : ""}${tag.name}`}</Badge>
                    );
                  })}
                </div>
              ) : null}
              <div className="mt-auto flex items-center justify-between gap-2 pt-1">
                <div className="flex min-w-0 items-center gap-1.5">
                  <ChatAvatar
                    id={post.root.sender_user_id || post.root.sender_name}
                    name={post.root.sender_name}
                    size="xs"
                  />
                  <Text size="caption" tone="muted">
                    {post.root.sender_name}
                  </Text>
                </div>
                <div className="flex shrink-0 items-center gap-2">
                  <Text size="caption" tone="muted">
                    {post.reply_count === 1 ? "1 reply" : `${post.reply_count} replies`}
                  </Text>
                  <Text size="caption" tone="muted">
                    {shortDate.format(new Date(post.last_reply_at))}
                  </Text>
                </div>
              </div>
            </Pressable>
          );
        })}
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2">
      {posts.map((post) => {
        const title = post.name || spansToText(post.root.content) || "Post";
        const body = spansToText(post.root.content);
        const selected = selectedThreadId === post.root.id;
        return (
          <Pressable
            key={post.root.id}
            onClick={() => onSelect(post.root.id, post.root)}
            className={`flex items-start justify-between gap-3 rounded-lg border p-3.5 text-left transition-colors hover:bg-row-hover ${
              selected ? "border-edge-strong bg-row-hover" : "border-edge-faint"
            }`}
          >
            <div className="flex min-w-0 flex-1 flex-col gap-1.5">
              <div className="flex min-w-0 items-center gap-2">
                {post.state === "closed" || post.state === "locked" ? (
                  <Archive className="shrink-0" aria-hidden="true" />
                ) : null}
                <Text size="control" weight="semibold" tone="bright" className="min-w-0">
                  {title}
                </Text>
                {post.state === "locked" ? <Badge tone="amber">Locked</Badge> : null}
                <CountMark count={post.unread_count} label={`${post.unread_count} unread`} />
              </div>
              {body && body !== title ? (
                <Text size="meta" tone="muted" className="min-w-0">
                  {body}
                </Text>
              ) : null}
              {(post.tag_ids ?? []).length > 0 ? (
                <div className="flex flex-wrap gap-1">
                  {(post.tag_ids ?? []).map((id) => {
                    const tag = tagsById.get(id);
                    if (!tag) return null;
                    return (
                      <Badge key={id}>{`${tag.emoji ? `${tag.emoji} ` : ""}${tag.name}`}</Badge>
                    );
                  })}
                </div>
              ) : null}
              <div className="flex items-center gap-3 pt-0.5">
                <div className="flex items-center gap-1.5">
                  <ChatAvatar
                    id={post.root.sender_user_id || post.root.sender_name}
                    name={post.root.sender_name}
                    size="xs"
                  />
                  <Text size="caption" tone="muted">
                    {post.root.sender_name}
                  </Text>
                </div>
                <Text size="caption" tone="muted">
                  {post.reply_count === 1 ? "1 reply" : `${post.reply_count} replies`}
                </Text>
                <Text size="caption" tone="muted">
                  {shortDate.format(new Date(post.last_reply_at))}
                </Text>
              </div>
            </div>
            <PostImageThumb spaceId={spaceId} message={post.root} />
          </Pressable>
        );
      })}
    </div>
  );
}
