import { BookOpen, LayoutGrid, List, Plus, X } from "lucide-react";
import {
  Button,
  IconButton,
  OptionSelect,
  SearchField,
  Segment,
  SegmentTrack,
  Surface,
  Text,
  composerDockClass,
} from "@misty-ui/desktop";
import type { ForumLayout, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { ForumSettingsPopover } from "./ForumSettingsPopover";

export function ForumGuidelinesBanner(props: { guidelines: string; onHide: () => void }) {
  return (
    <Surface tone="card" radius="md" className="mb-4 flex items-start justify-between gap-3 p-3.5">
      <div className="flex min-w-0 items-start gap-2.5">
        <BookOpen className="mt-0.5 shrink-0" aria-hidden="true" />
        <div className="flex min-w-0 flex-col gap-1">
          <Text size="control" weight="semibold" tone="bright">
            Posting guidelines
          </Text>
          <Text size="meta" tone="muted" wrap className="whitespace-pre-wrap">
            {props.guidelines}
          </Text>
        </div>
      </div>
      <IconButton label="Hide guidelines" onClick={props.onHide}>
        <X />
      </IconButton>
    </Surface>
  );
}

export function ForumChannelFooter(props: {
  conversation: SpaceConversation;
  joining: boolean;
  onJoin: () => void;
}) {
  if (props.conversation.archived_at) {
    return (
      <div className={composerDockClass}>
        <div className="flex items-center justify-center py-3">
          <Text size="control" tone="muted" wrap>
            This forum is archived and read-only.
          </Text>
        </div>
      </div>
    );
  }
  if (props.conversation.joined === false) {
    return (
      <div className={composerDockClass}>
        <div className="flex items-center justify-center gap-3 py-3">
          <Text size="control" tone="muted">
            {`You are previewing #${props.conversation.title}`}
          </Text>
          <Button type="button" variant="primary" disabled={props.joining} onClick={props.onJoin}>
            Join channel
          </Button>
        </div>
      </div>
    );
  }
  return null;
}

export function ForumChannelToolbar(props: {
  spaceId: string;
  conversation: SpaceConversation;
  query: string;
  setQuery: (next: string) => void;
  sortBy: "activity" | "newest" | "replies";
  setSortBy: (next: "activity" | "newest" | "replies") => void;
  layout: ForumLayout;
  setLayout: (next: ForumLayout) => void;
  selectedTag: string;
  setSelectedTag: (next: string | ((cur: string) => string)) => void;
  stateFilter: "open" | "closed";
  setStateFilter: (next: "open" | "closed") => void;
  openCount: number;
  closedCount: number;
  canManageChannel: boolean;
  canPost: boolean;
  onUpdateConversation: (next: SpaceConversation) => void;
  onNewPost: () => void;
}) {
  const { conversation } = props;
  return (
    <>
      <div className="flex items-center gap-2 border-b border-edge-faint px-4 py-2.5">
        <SearchField
          value={props.query}
          onChange={(event) => props.setQuery(event.target.value)}
          onClear={() => props.setQuery("")}
          placeholder={`Search posts in #${conversation.title}`}
          aria-label="Search forum posts"
          className="min-w-44 flex-1"
        />
        <OptionSelect
          value={props.sortBy}
          onValueChange={(value) => props.setSortBy(value as "activity" | "newest" | "replies")}
          options={[
            { value: "activity", label: "Latest activity" },
            { value: "newest", label: "Newest" },
            { value: "replies", label: "Most replies" },
          ]}
        />
        <SegmentTrack role="radiogroup" aria-label="Forum layout">
          <Segment
            role="radio"
            iconOnly
            aria-label="List view"
            aria-checked={props.layout === "list"}
            onClick={() => props.setLayout("list")}
          >
            <List />
          </Segment>
          <Segment
            role="radio"
            iconOnly
            aria-label="Gallery view"
            aria-checked={props.layout === "gallery"}
            onClick={() => props.setLayout("gallery")}
          >
            <LayoutGrid />
          </Segment>
        </SegmentTrack>
        {props.canManageChannel ? (
          <ForumSettingsPopover
            spaceId={props.spaceId}
            conversation={conversation}
            onUpdated={props.onUpdateConversation}
          />
        ) : null}
        {props.canPost ? (
          <Button type="button" variant="primary" icon={Plus} onClick={props.onNewPost}>
            New post
          </Button>
        ) : null}
      </div>

      <div className="flex items-center justify-between gap-2 border-b border-edge-faint px-4 py-2">
        <div className="flex items-center gap-1.5 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
          <Button
            type="button"
            variant={props.selectedTag === "" ? "primary" : "quiet"}
            onClick={() => props.setSelectedTag("")}
          >
            All
          </Button>
          {(conversation.forum_tags ?? []).map((tag) => (
            <Button
              key={tag.id}
              type="button"
              variant={props.selectedTag === tag.id ? "primary" : "secondary"}
              onClick={() => props.setSelectedTag((current) => (current === tag.id ? "" : tag.id))}
            >
              {`${tag.emoji ? `${tag.emoji} ` : ""}${tag.name}`}
            </Button>
          ))}
        </div>
        <SegmentTrack role="tablist" aria-label="Post state">
          <Segment
            role="tab"
            aria-selected={props.stateFilter === "open"}
            onClick={() => props.setStateFilter("open")}
          >
            {`Open (${props.openCount})`}
          </Segment>
          <Segment
            role="tab"
            aria-selected={props.stateFilter === "closed"}
            onClick={() => props.setStateFilter("closed")}
          >
            {`Closed (${props.closedCount})`}
          </Segment>
        </SegmentTrack>
      </div>
    </>
  );
}
