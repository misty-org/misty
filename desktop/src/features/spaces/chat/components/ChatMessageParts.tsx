import { useRef, type FormEvent, type ReactNode } from "react";
import { Link } from "react-router-dom";
import {
  Button,
  ChannelReply,
  CodeBlock,
  EmojiText,
  InlineLink,
  InlineSpoiler,
  normalizeCodeLanguage,
  Prose,
  ProseInline,
  RoleMention,
  Text,
  Textarea,
  Tooltip,
} from "@misty-ui/desktop";
import {
  formatLocalTimestamp,
  isSafeMessageUrl,
  messagePreviewLinkText,
  parseMessageBlocks,
  type MentionSpan,
  type MessageBlock,
  type MessageInline,
} from "@misty/work/spaces/messageFormat";
import { parseStickerMessage } from "@misty/work/spaces/expressionApi";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { MessageSpan } from "@/features/spaces/api/dto/common";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { usePersonOpener } from "@/features/spaces/members/personOpener";
import {
  useCustomEmojiImageUrl,
  useSpaceCustomEmoji,
  useStickerImageUrl,
} from "@/features/spaces/chat/emoji/spaceExpressionStore";
import { ChatAvatar } from "./ChatAvatar";
import { ChatRoleMention } from "./ChatRoleMention";
import { messageReplyPreviewText, spansToText } from "./messageText";

export function messageTextForLinks(spans: MessageSpan[]): string {
  return messagePreviewLinkText(spans);
}

const CUSTOM_EMOJI_TOKEN_RE = /:([a-z0-9_]{2,32}):/gi;

function CustomEmojiInline({
  spaceId,
  name,
  emojiId,
  jumbo,
}: {
  spaceId: string;
  name: string;
  emojiId: string;
  jumbo?: boolean;
}) {
  const url = useCustomEmojiImageUrl(spaceId, emojiId);
  if (!url) return <span>{`:${name}:`}</span>;
  return (
    <Tooltip content={`:${name}:`}>
      <img
        src={url}
        alt={`:${name}:`}
        draggable={false}
        className={
          jumbo
            ? "mx-0.5 inline-block size-10 align-text-bottom object-contain"
            : "mx-0.5 inline-block size-5 align-text-bottom object-contain"
        }
      />
    </Tooltip>
  );
}

function CustomEmojiText({
  spaceId,
  text,
  jumbo,
}: {
  spaceId?: string;
  text: string;
  jumbo?: boolean;
}) {
  const customEmoji = useSpaceCustomEmoji(spaceId);
  if (!spaceId || customEmoji.length === 0 || !text.includes(":")) {
    return <EmojiText>{text}</EmojiText>;
  }
  const byName = new Map(customEmoji.map((item) => [item.name.toLowerCase(), item]));
  const parts: ReactNode[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  CUSTOM_EMOJI_TOKEN_RE.lastIndex = 0;
  while ((match = CUSTOM_EMOJI_TOKEN_RE.exec(text)) !== null) {
    const found = byName.get((match[1] ?? "").toLowerCase());
    if (!found) continue;
    if (match.index > lastIndex) {
      parts.push(
        <EmojiText key={`t-${lastIndex}`}>{text.slice(lastIndex, match.index)}</EmojiText>,
      );
    }
    parts.push(
      <CustomEmojiInline
        key={`e-${match.index}-${found.id}`}
        spaceId={spaceId}
        name={found.name}
        emojiId={found.id}
        jumbo={jumbo}
      />,
    );
    lastIndex = match.index + match[0].length;
  }
  if (parts.length === 0) return <EmojiText>{text}</EmojiText>;
  if (lastIndex < text.length) {
    parts.push(<EmojiText key={`t-${lastIndex}`}>{text.slice(lastIndex)}</EmojiText>);
  }
  return <>{parts}</>;
}

function StickerMessageCard({
  spaceId,
  stickerId,
  name,
}: {
  spaceId?: string;
  stickerId: string;
  name: string;
}) {
  const url = useStickerImageUrl(spaceId, stickerId);
  if (!url) {
    return (
      <Text size="meta" tone="muted">
        {`[Sticker: ${name}]`}
      </Text>
    );
  }
  return (
    <Tooltip content={name}>
      <img
        src={url}
        alt={name}
        draggable={false}
        className="my-1 block size-32 rounded-md object-contain"
      />
    </Tooltip>
  );
}

export function Span(props: { span: MessageSpan; spaceId?: string; jumbo?: boolean }) {
  const { span } = props;
  const openPerson = usePersonOpener();
  if (span.type === "text") {
    return <CustomEmojiText spaceId={props.spaceId} text={span.text} jumbo={props.jumbo} />;
  }
  if (span.type === "link") {
    const safe = isSafeMessageUrl(span.url);
    if (!safe.ok) return <EmojiText>{span.label}</EmojiText>;
    if (safe.external) {
      return (
        <InlineLink type="button" onClick={() => void openExternalLink(safe.url)}>
          {span.label}
        </InlineLink>
      );
    }
    return (
      <InlineLink asChild>
        <Link to={safe.url}>{span.label}</Link>
      </InlineLink>
    );
  }
  if ("role_id" in span) return <ChatRoleMention roleId={span.role_id} label={span.label} />;
  if ("user_id" in span) {
    return (
      <RoleMention
        label={span.label}
        onClick={
          openPerson ? () => openPerson({ user_id: span.user_id, name: span.label }) : undefined
        }
      />
    );
  }
  return <RoleMention label={span.label} />;
}

function renderInlineNodes(
  nodes: readonly MessageInline[],
  keyPrefix: string,
  spaceId?: string,
): ReactNode[] {
  return nodes.map((node, index) => {
    const key = `${keyPrefix}-${index}`;
    switch (node.type) {
      case "text":
        return <CustomEmojiText key={key} spaceId={spaceId} text={node.text} />;
      case "break":
        return <br key={key} />;
      case "bold":
        return <strong key={key}>{renderInlineNodes(node.children, key, spaceId)}</strong>;
      case "italic":
        return <em key={key}>{renderInlineNodes(node.children, key, spaceId)}</em>;
      case "underline":
        return <u key={key}>{renderInlineNodes(node.children, key, spaceId)}</u>;
      case "strike":
        return <del key={key}>{renderInlineNodes(node.children, key, spaceId)}</del>;
      case "code":
        return <code key={key}>{node.text}</code>;
      case "timestamp": {
        const formatted = formatLocalTimestamp(node.unix, node.style);
        const full = formatLocalTimestamp(node.unix, "F");
        const iso = new Date(node.unix * 1000).toISOString();
        return (
          <Tooltip key={key} content={full}>
            <time dateTime={iso} className="rounded-sm bg-row-hover px-1 py-0.5 tabular-nums">
              {formatted}
            </time>
          </Tooltip>
        );
      }
      case "spoiler":
        return (
          <InlineSpoiler key={key}>{renderInlineNodes(node.children, key, spaceId)}</InlineSpoiler>
        );
      case "link": {
        const inner = node.children ? renderInlineNodes(node.children, key, spaceId) : node.label;
        if (node.external) {
          return (
            <InlineLink key={key} type="button" onClick={() => void openExternalLink(node.url)}>
              {inner}
            </InlineLink>
          );
        }
        return (
          <InlineLink key={key} asChild>
            <Link to={node.url}>{inner}</Link>
          </InlineLink>
        );
      }
      case "mention":
        return <MentionChip key={key} span={node.span} />;
    }
  });
}

function MentionChip({ span }: { span: MentionSpan }) {
  const openPerson = usePersonOpener();
  if ("role_id" in span) return <ChatRoleMention roleId={span.role_id} label={span.label} />;
  if ("user_id" in span) {
    return (
      <RoleMention
        label={span.label}
        onClick={
          openPerson ? () => openPerson({ user_id: span.user_id, name: span.label }) : undefined
        }
      />
    );
  }
  return <RoleMention label={span.label} />;
}

function renderBlocks(
  blocks: readonly MessageBlock[],
  keyPrefix: string,
  spaceId?: string,
): ReactNode[] {
  return blocks.map((block, index) => {
    const key = `${keyPrefix}-b${index}`;
    switch (block.type) {
      case "paragraph":
        return <p key={key}>{renderInlineNodes(block.children, key, spaceId)}</p>;
      case "heading":
        if (block.level === 1)
          return <h1 key={key}>{renderInlineNodes(block.children, key, spaceId)}</h1>;
        if (block.level === 2)
          return <h2 key={key}>{renderInlineNodes(block.children, key, spaceId)}</h2>;
        return <h3 key={key}>{renderInlineNodes(block.children, key, spaceId)}</h3>;
      case "subtext":
        return (
          <p key={key} className="misty-prose-subtext">
            {renderInlineNodes(block.children, key, spaceId)}
          </p>
        );
      case "quote":
        return <blockquote key={key}>{renderBlocks(block.blocks, key, spaceId)}</blockquote>;
      case "list":
        if (block.ordered) {
          return (
            <ol key={key} start={block.start && block.start !== 1 ? block.start : undefined}>
              {block.items.map((item, itemIdx) => (
                <li key={`${key}-i${itemIdx}`}>
                  {renderInlineNodes(item, `${key}-i${itemIdx}`, spaceId)}
                </li>
              ))}
            </ol>
          );
        }
        return (
          <ul key={key}>
            {block.items.map((item, itemIdx) => (
              <li key={`${key}-i${itemIdx}`}>
                {renderInlineNodes(item, `${key}-i${itemIdx}`, spaceId)}
              </li>
            ))}
          </ul>
        );
      case "code_block": {
        const lang = normalizeCodeLanguage(block.language);
        return (
          <CodeBlock
            key={key}
            code={block.code}
            language={lang}
            header={block.language ? block.language : undefined}
          />
        );
      }
    }
  });
}

export function FormattedMessageContent(props: {
  spans: readonly MessageSpan[];
  jumbo?: boolean;
  spaceId?: string;
}) {
  if (props.spans.every((span) => span.type === "text")) {
    const sticker = parseStickerMessage(spansToText(props.spans));
    if (sticker) {
      return (
        <StickerMessageCard spaceId={props.spaceId} stickerId={sticker.id} name={sticker.name} />
      );
    }
  }
  if (props.jumbo) {
    return (
      <>
        {props.spans.map((span, index) => (
          <Span key={index} span={span} spaceId={props.spaceId} jumbo />
        ))}
      </>
    );
  }
  const blocks = parseMessageBlocks(props.spans);
  if (!blocks.length) return null;
  if (blocks.length === 1 && blocks[0].type === "paragraph") {
    return <ProseInline>{renderInlineNodes(blocks[0].children, "p0", props.spaceId)}</ProseInline>;
  }
  return <Prose compact>{renderBlocks(blocks, "msg", props.spaceId)}</Prose>;
}

export function ReplyLine(props: {
  replied: SpaceMessage | undefined;
  avatarUrl: string;
  avatarOutline?: string;
  color?: string;
  earlier: boolean;
  onOpen(): void;
}) {
  const { replied } = props;
  if (!replied)
    return <ChannelReply missing={props.earlier ? "earlier" : "deleted"} onOpen={props.onOpen} />;
  return (
    <ChannelReply
      avatar={
        <ChatAvatar
          id={replied.sender_user_id || replied.sender_name}
          name={replied.sender_name}
          src={props.avatarUrl || undefined}
          size="xs"
          outline={props.avatarOutline}
        />
      }
      name={replied.sender_name}
      color={props.color}
      text={messageReplyPreviewText(replied)}
      onOpen={props.onOpen}
    />
  );
}

export function EditBox(props: {
  message: SpaceMessage;
  text: string;
  saving: boolean;
  onText(value: string): void;
  onCancel(messageId: string): void;
  onSubmit(event: FormEvent, message: SpaceMessage): void;
}) {
  const form = useRef<HTMLFormElement>(null);
  return (
    <form
      ref={form}
      className="grid gap-2 py-1"
      onSubmit={(event) => props.onSubmit(event, props.message)}
    >
      <Textarea
        autoFocus
        rows={1}
        maxLength={4000}
        aria-label="Edit message"
        disabled={props.saving}
        value={props.text}
        className="max-h-80 resize-none"
        onChange={(event) => props.onText(event.target.value)}
        onKeyDown={(event) => {
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Escape" && !event.shiftKey && !props.saving) {
            event.preventDefault();
            props.onCancel(props.message.id);
          } else if (event.key === "Enter" && !event.shiftKey) {
            event.preventDefault();
            if (props.text.trim() && !props.saving) form.current?.requestSubmit();
          }
        }}
      />
      <div className="flex items-center justify-between gap-2">
        <Text size="caption" tone="muted">
          Enter to save, Escape to cancel
        </Text>
        <div className="flex items-center gap-1.5">
          <Button
            type="button"
            variant="quiet"
            size="sm"
            disabled={props.saving}
            onClick={() => props.onCancel(props.message.id)}
          >
            Cancel
          </Button>
          <Button
            type="submit"
            variant="primary"
            size="sm"
            disabled={props.saving || !props.text.trim()}
          >
            Save
          </Button>
        </div>
      </div>
    </form>
  );
}
