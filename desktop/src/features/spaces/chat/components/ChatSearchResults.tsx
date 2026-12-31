import { ExternalLink, File, Link2, Search } from "lucide-react";
import {
  Badge,
  Button,
  EmptyState,
  ErrorState,
  IconButton,
  OptionSelect,
  PaneLoading,
  Pressable,
  Surface,
  Text,
} from "@misty-ui/desktop";
import { formatAttachmentSize } from "@misty/work/spaces/attachmentKinds";
import type { MessageAttachment, SpaceMessage } from "@/features/spaces/api/dto/entities";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { ChatAvatar } from "./ChatAvatar";
import { spansToText } from "./messageText";

type SharedFileItem = {
  attachment: MessageAttachment;
  message_id: string;
  sender_user_id: string;
  sender_name: string;
  created_at: string;
};

type SharedLinkItem = {
  url: string;
  message_id: string;
  sender_user_id: string;
  sender_name: string;
  preview: string;
  created_at: string;
};

const dateFmt = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

export function ChatSearchResults(props: {
  tab: "messages" | "shared";
  hasCriteria: boolean;
  searching: boolean;
  searchError: string;
  results: SpaceMessage[];
  total: number;
  hasMore: boolean;
  sortBy: "relevance" | "newest";
  setSortBy(next: "relevance" | "newest"): void;
  convTitleMap: Map<string, string>;
  onSelectMessage(msg: SpaceMessage): void;
  onLoadMore(): void;
  loadingShared: boolean;
  sharedKind: "files" | "links";
  sharedFiles: SharedFileItem[];
  sharedLinks: SharedLinkItem[];
  conversationId: string;
  jumpTo(conversationId: string, messageId: string): void;
}) {
  if (props.tab === "messages") {
    if (!props.hasCriteria) {
      return <EmptyState inline icon={Search} title="Search this Space" />;
    }
    if (props.searching && props.results.length === 0) {
      return <PaneLoading label="Searching messages" inline />;
    }
    if (props.searchError) {
      return <ErrorState inline title="Search failed" line={props.searchError} />;
    }
    if (props.results.length === 0) {
      return <EmptyState inline icon={Search} title="No matching messages" />;
    }
    return (
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between px-1 pb-1">
          <Text size="caption" tone="muted">
            {props.total === 1 ? "1 result" : `${props.total} results`}
          </Text>
          <OptionSelect
            value={props.sortBy}
            onValueChange={(val) => props.setSortBy(val as "relevance" | "newest")}
            options={[
              { value: "relevance", label: "Best match" },
              { value: "newest", label: "Newest" },
            ]}
          />
        </div>
        {props.results.map((msg) => {
          const channelLabel = props.convTitleMap.get(msg.conversation_id ?? "") ?? "Channel";
          return (
            <Pressable
              key={msg.id}
              onClick={() => props.onSelectMessage(msg)}
              className="flex flex-col gap-1 rounded-md border border-edge-faint p-2.5 text-left hover:bg-row-hover"
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-1.5">
                  <ChatAvatar
                    id={msg.sender_user_id || msg.sender_name}
                    name={msg.sender_name}
                    size="xs"
                  />
                  <Text size="meta" weight="semibold" tone="bright">
                    {msg.sender_name}
                  </Text>
                  <Badge>{channelLabel}</Badge>
                </div>
                <Text size="caption" tone="muted">
                  {dateFmt.format(new Date(msg.created_at))}
                </Text>
              </div>
              <Text size="meta" tone="default" className="min-w-0">
                {spansToText(msg.content) || "Attachment"}
              </Text>
            </Pressable>
          );
        })}
        {props.hasMore ? (
          <div className="flex justify-center pt-2">
            <Button
              type="button"
              variant="secondary"
              disabled={props.searching}
              onClick={props.onLoadMore}
            >
              Load more results
            </Button>
          </div>
        ) : null}
      </div>
    );
  }

  if (props.loadingShared) {
    return <PaneLoading label="Loading shared items" inline />;
  }
  if (props.sharedKind === "files") {
    if (props.sharedFiles.length === 0) {
      return <EmptyState inline icon={File} title="No shared files here" />;
    }
    return (
      <div className="flex flex-col gap-1.5">
        {props.sharedFiles.map((item) => (
          <Surface
            key={item.attachment.id}
            tone="card"
            radius="md"
            className="flex items-center justify-between gap-2 p-2.5"
          >
            <div className="flex min-w-0 flex-col gap-0.5">
              <Text size="control" weight="medium" tone="bright" className="min-w-0">
                {item.attachment.display_name}
              </Text>
              <Text size="caption" tone="muted">
                {`${item.sender_name}  ${formatAttachmentSize(item.attachment.size_bytes ?? 0)}  ${dateFmt.format(new Date(item.created_at))}`}
              </Text>
            </div>
            <Button
              type="button"
              variant="quiet"
              onClick={() => props.jumpTo(props.conversationId, item.message_id)}
            >
              Jump
            </Button>
          </Surface>
        ))}
      </div>
    );
  }
  if (props.sharedLinks.length === 0) {
    return <EmptyState inline icon={Link2} title="No shared links here" />;
  }
  return (
    <div className="flex flex-col gap-1.5">
      {props.sharedLinks.map((item, idx) => (
        <Surface
          key={`${item.message_id}:${idx}`}
          tone="card"
          radius="md"
          className="flex flex-col gap-1 p-2.5"
        >
          <div className="flex items-center justify-between gap-2">
            <Text size="meta" weight="medium" tone="bright" className="min-w-0">
              {item.url}
            </Text>
            <div className="flex shrink-0 items-center gap-1">
              <IconButton label="Open link" onClick={() => void openExternalLink(item.url)}>
                <ExternalLink />
              </IconButton>
              <Button
                type="button"
                variant="quiet"
                onClick={() => props.jumpTo(props.conversationId, item.message_id)}
              >
                Jump
              </Button>
            </div>
          </div>
          <Text size="caption" tone="muted">
            {`${item.sender_name}  ${dateFmt.format(new Date(item.created_at))}`}
          </Text>
        </Surface>
      ))}
    </div>
  );
}
