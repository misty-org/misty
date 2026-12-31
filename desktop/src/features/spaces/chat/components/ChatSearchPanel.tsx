import { useCallback, useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { ArrowLeft, Filter } from "lucide-react";
import {
  Button,
  Checkbox,
  DateTimeField,
  Field,
  IconButton,
  Label,
  OptionSelect,
  SearchField,
  Segment,
  SegmentTrack,
  Surface,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  MessageAttachment,
  SpaceConversation,
  SpaceMember,
  SpaceMessage,
} from "@/features/spaces/api/dto/entities";
import { MessageContextPreview } from "@/features/spaces/search/MessageContextPreview";
import { conversationPath, spaceChatPath } from "@/features/spaces/chat/chatRoute";
import { ChatSearchResults } from "./ChatSearchResults";
export { ChatSearchHeader } from "./ChatSearchHeader";

export function ChatSearchPanel({
  spaceId,
  conversationId,
  generalName,
  conversations,
  members,
  initialTab = "messages",
  onJumpToLocalMessage,
}: {
  spaceId: string;
  conversationId: string;
  generalName: string;
  conversations: SpaceConversation[];
  members: SpaceMember[];
  initialTab?: "messages" | "shared";
  onJumpToLocalMessage: (messageId: string) => void;
}) {
  const navigate = useNavigate();
  const [tab, setTab] = useState<"messages" | "shared">(initialTab);
  useEffect(() => setTab(initialTab), [initialTab]);

  // Message search state
  const [query, setQuery] = useState("");
  const [showFilters, setShowFilters] = useState(false);
  const [fromUserId, setFromUserId] = useState("");
  const [inConv, setInConv] = useState("");
  const [mentionsUserId, setMentionsUserId] = useState("");
  const [hasKind, setHasKind] = useState("");
  const [authorKind, setAuthorKind] = useState<"" | "person" | "bot">("");
  const [pinnedOnly, setPinnedOnly] = useState(false);
  const [afterMs, setAfterMs] = useState<number | null>(null);
  const [beforeMs, setBeforeMs] = useState<number | null>(null);
  const [sortBy, setSortBy] = useState<"relevance" | "newest">("relevance");
  const [results, setResults] = useState<SpaceMessage[]>([]);
  const [total, setTotal] = useState(0);
  const [hasMore, setHasMore] = useState(false);
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState("");
  const [selectedMessage, setSelectedMessage] = useState<SpaceMessage | null>(null);

  // Shared files & links state
  const [sharedKind, setSharedKind] = useState<"files" | "links">("files");
  const [sharedQuery, setSharedQuery] = useState("");
  const [sharedFrom, setSharedFrom] = useState("");
  const [sharedFiles, setSharedFiles] = useState<
    Array<{
      attachment: MessageAttachment;
      message_id: string;
      sender_user_id: string;
      sender_name: string;
      created_at: string;
    }>
  >([]);
  const [sharedLinks, setSharedLinks] = useState<
    Array<{
      url: string;
      message_id: string;
      sender_user_id: string;
      sender_name: string;
      preview: string;
      created_at: string;
    }>
  >([]);
  const [loadingShared, setLoadingShared] = useState(false);

  const hasCriteria = Boolean(
    query.trim() ||
    fromUserId ||
    inConv ||
    mentionsUserId ||
    hasKind ||
    authorKind ||
    pinnedOnly ||
    afterMs !== null ||
    beforeMs !== null,
  );

  const runSearch = useCallback(
    async (offset = 0, append = false) => {
      if (!hasCriteria) {
        setResults([]);
        setTotal(0);
        setHasMore(false);
        return;
      }
      setSearching(true);
      setSearchError("");
      try {
        const res = await spacesAPI.searchSpaceMessages(spaceId, {
          q: query.trim() || undefined,
          from: fromUserId || undefined,
          in: inConv || undefined,
          mentions: mentionsUserId || undefined,
          has: hasKind || undefined,
          author_kind: authorKind || undefined,
          pinned: pinnedOnly || undefined,
          after: afterMs !== null ? new Date(afterMs).toISOString() : undefined,
          before: beforeMs !== null ? new Date(beforeMs + 86_400_000).toISOString() : undefined,
          sort: sortBy,
          limit: 25,
          offset,
        });
        setResults((current) => (append ? [...current, ...res.messages] : res.messages));
        setTotal(res.total);
        setHasMore(res.has_more);
      } catch (err) {
        setSearchError(err instanceof Error ? err.message : "Search failed.");
      } finally {
        setSearching(false);
      }
    },
    [
      afterMs,
      authorKind,
      beforeMs,
      fromUserId,
      hasCriteria,
      hasKind,
      inConv,
      mentionsUserId,
      pinnedOnly,
      query,
      sortBy,
      spaceId,
    ],
  );

  useEffect(() => {
    if (tab !== "messages") return;
    const timer = window.setTimeout(() => void runSearch(0, false), 220);
    return () => window.clearTimeout(timer);
  }, [tab, runSearch]);

  useEffect(() => {
    if (tab !== "shared") return;
    let active = true;
    setLoadingShared(true);
    const timer = window.setTimeout(() => {
      void spacesAPI
        .sharedMedia(spaceId, conversationId, {
          kind: sharedKind,
          q: sharedQuery.trim() || undefined,
          from: sharedFrom || undefined,
        })
        .then((res) => {
          if (!active) return;
          setSharedFiles(res.files ?? []);
          setSharedLinks(res.links ?? []);
        })
        .catch(() => undefined)
        .finally(() => {
          if (active) setLoadingShared(false);
        });
    }, 180);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [tab, spaceId, conversationId, sharedKind, sharedQuery, sharedFrom]);

  const convTitleMap = useMemo(() => {
    const map = new Map<string, string>();
    map.set("", `#${generalName || "general"}`);
    for (const c of conversations) {
      map.set(c.id, c.audience === "space" ? `#${c.title}` : c.title || "Direct chat");
    }
    return map;
  }, [conversations, generalName]);

  const jumpTo = (msgConversationId: string, messageId: string) => {
    if (msgConversationId === conversationId) {
      onJumpToLocalMessage(messageId);
      return;
    }
    const base = msgConversationId
      ? conversationPath(spaceId, { id: msgConversationId })
      : spaceChatPath(spaceId);
    navigate(`${base}${base.includes("?") ? "&" : "?"}message=${encodeURIComponent(messageId)}`);
  };

  if (selectedMessage) {
    const label = convTitleMap.get(selectedMessage.conversation_id ?? "") ?? "Channel";
    return (
      <section aria-label="Message context" className="flex min-h-0 flex-1 flex-col">
        <div className="flex items-center justify-between gap-2 border-b border-edge-faint px-3 py-2">
          <Button
            type="button"
            variant="quiet"
            icon={ArrowLeft}
            onClick={() => setSelectedMessage(null)}
          >
            Back to results
          </Button>
          <Button
            type="button"
            variant="secondary"
            onClick={() => jumpTo(selectedMessage.conversation_id ?? "", selectedMessage.id)}
          >
            {`Jump to ${label}`}
          </Button>
        </div>
        <div className="min-h-0 flex-1 overflow-hidden px-6">
          <MessageContextPreview spaceId={spaceId} messageId={selectedMessage.id} />
        </div>
      </section>
    );
  }

  return (
    <section aria-label="Search panel" className="flex min-h-0 flex-1 flex-col">
      <div className="flex flex-col gap-2 border-b border-edge-faint px-3 py-2.5">
        <SegmentTrack role="tablist" aria-label="Search mode">
          <Segment role="tab" aria-selected={tab === "messages"} onClick={() => setTab("messages")}>
            Messages
          </Segment>
          <Segment role="tab" aria-selected={tab === "shared"} onClick={() => setTab("shared")}>
            Files &amp; links
          </Segment>
        </SegmentTrack>

        {tab === "messages" ? (
          <>
            <div className="flex items-center gap-1.5">
              <SearchField
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onClear={() => setQuery("")}
                placeholder="Search messages in this Space"
                aria-label="Search Space messages"
                className="min-w-0 flex-1"
              />
              <IconButton
                label="Toggle filters"
                aria-pressed={showFilters}
                onClick={() => setShowFilters((v) => !v)}
              >
                <Filter />
              </IconButton>
            </div>
            {showFilters ? (
              <Surface tone="card" radius="md" className="grid grid-cols-2 gap-2 p-2.5">
                <Field label="From">
                  <OptionSelect
                    value={fromUserId}
                    onValueChange={setFromUserId}
                    options={[
                      { value: "", label: "Anyone" },
                      ...members.map((m) => ({ value: m.user_id, label: m.username })),
                    ]}
                  />
                </Field>
                <Field label="In">
                  <OptionSelect
                    value={inConv}
                    onValueChange={setInConv}
                    options={[
                      { value: "", label: "All channels" },
                      { value: "general", label: `#${generalName || "general"}` },
                      ...conversations
                        .filter((c) => c.readable !== false && c.kind !== "voice")
                        .map((c) => ({
                          value: c.id,
                          label: c.audience === "space" ? `#${c.title}` : c.title || "Direct chat",
                        })),
                    ]}
                  />
                </Field>
                <Field label="Mentions">
                  <OptionSelect
                    value={mentionsUserId}
                    onValueChange={setMentionsUserId}
                    options={[
                      { value: "", label: "Anyone" },
                      ...members.map((m) => ({ value: m.user_id, label: m.username })),
                    ]}
                  />
                </Field>
                <Field label="Has">
                  <OptionSelect
                    value={hasKind}
                    onValueChange={setHasKind}
                    options={[
                      { value: "", label: "Anything" },
                      { value: "image", label: "Picture" },
                      { value: "video", label: "Video" },
                      { value: "audio", label: "Sound" },
                      { value: "file", label: "File" },
                      { value: "link", label: "Link" },
                      { value: "forward", label: "Forward" },
                      { value: "poll", label: "Poll" },
                      { value: "sticker", label: "Sticker" },
                    ]}
                  />
                </Field>
                <Field label="Author">
                  <OptionSelect
                    value={authorKind}
                    onValueChange={(val) => setAuthorKind(val as "" | "person" | "bot")}
                    options={[
                      { value: "", label: "People & Bots" },
                      { value: "person", label: "People only" },
                      { value: "bot", label: "Bots only" },
                    ]}
                  />
                </Field>
                <Field label="Sort">
                  <OptionSelect
                    value={sortBy}
                    onValueChange={(val) => setSortBy(val as "relevance" | "newest")}
                    options={[
                      { value: "relevance", label: "Best match" },
                      { value: "newest", label: "Newest first" },
                    ]}
                  />
                </Field>
                <Field label="After">
                  <DateTimeField dateOnly value={afterMs} onChange={setAfterMs} />
                </Field>
                <Field label="Before">
                  <DateTimeField dateOnly value={beforeMs} onChange={setBeforeMs} />
                </Field>
                <div className="col-span-2 flex items-center justify-between pt-1">
                  <div className="flex items-center gap-2">
                    <Checkbox
                      id="search-pinned-only"
                      checked={pinnedOnly}
                      onCheckedChange={(v) => setPinnedOnly(v === true)}
                    />
                    <Label htmlFor="search-pinned-only">Pinned only</Label>
                  </div>
                  <Button
                    type="button"
                    variant="quiet"
                    onClick={() => {
                      setFromUserId("");
                      setInConv("");
                      setMentionsUserId("");
                      setHasKind("");
                      setAuthorKind("");
                      setPinnedOnly(false);
                      setAfterMs(null);
                      setBeforeMs(null);
                    }}
                  >
                    Clear filters
                  </Button>
                </div>
              </Surface>
            ) : null}
          </>
        ) : (
          <div className="flex flex-col gap-2">
            <SegmentTrack role="tablist" aria-label="Shared type">
              <Segment
                role="tab"
                aria-selected={sharedKind === "files"}
                onClick={() => setSharedKind("files")}
              >
                Files
              </Segment>
              <Segment
                role="tab"
                aria-selected={sharedKind === "links"}
                onClick={() => setSharedKind("links")}
              >
                Links
              </Segment>
            </SegmentTrack>
            <div className="flex items-center gap-1.5">
              <SearchField
                value={sharedQuery}
                onChange={(event) => setSharedQuery(event.target.value)}
                onClear={() => setSharedQuery("")}
                placeholder={sharedKind === "files" ? "Filter by filename" : "Filter by link"}
                aria-label="Filter shared items"
                className="min-w-0 flex-1"
              />
              <OptionSelect
                value={sharedFrom}
                onValueChange={setSharedFrom}
                options={[
                  { value: "", label: "Anyone" },
                  ...members.map((m) => ({ value: m.user_id, label: m.username })),
                ]}
              />
            </div>
          </div>
        )}
      </div>

      <div className="misty-scrollbar-flush min-h-0 flex-1 overflow-y-auto px-2.5 py-2">
        <ChatSearchResults
          tab={tab}
          hasCriteria={hasCriteria}
          searching={searching}
          searchError={searchError}
          results={results}
          total={total}
          hasMore={hasMore}
          sortBy={sortBy}
          setSortBy={setSortBy}
          convTitleMap={convTitleMap}
          onSelectMessage={setSelectedMessage}
          onLoadMore={() => void runSearch(results.length, true)}
          loadingShared={loadingShared}
          sharedKind={sharedKind}
          sharedFiles={sharedFiles}
          sharedLinks={sharedLinks}
          conversationId={conversationId}
          jumpTo={jumpTo}
        />
      </div>
    </section>
  );
}
