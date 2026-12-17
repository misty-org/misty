import { useCallback, useEffect, useRef, useState } from "react";
import { Paperclip, Reply, Search, Smile, Users, X } from "lucide-react";
import {
  ChannelHeader,
  ChannelWelcome,
  FramedPage,
  Button,
  ComposerDock,
  ComposerStatusRow,
  composerScrollClass,
  cn,
  EmptyState,
  IconButton,
  MessageComposer,
  MessageComposerSend,
  PaneLoading,
  SearchField,
  Separator,
  Text,
  notify,
} from "@misty/ui";
import { ChatEmojiPicker } from "@/features/spaces/chat/emoji/ChatEmojiPicker";
import { insertEmoji } from "@/features/spaces/chat/emoji/insert_emoji";
import { DirectMessageRow } from "./DirectMessageRow";
import { FriendFace } from "./FriendFace";
import {
  directName,
  mergeMessages,
  socialAPI,
  type ChatPage,
  type Direct,
  type Friend,
} from "./social_api";
import { refreshDirectory, useDirectory } from "./social_directory";
import { PickAttachment, ConversationMembers } from "./DirectOptions";
import { useDirectDraft } from "./use_direct_draft";

interface Props {
  dm: Direct;
  friends: Friend[];
  me: string;
  focused: boolean;
  close: () => void;
}

const failed = () =>
  notify({ message: "That didn’t go through. Check your access and try again.", tone: "error" });
export function DirectConversation({ dm, me, friends, focused, close }: Props) {
  const name = directName(dm, me);
  const [query, setQuery] = useState("");
  const [emojiOpen, setEmojiOpen] = useState(false);
  const [search, setSearch] = useState(false);
  const [members, setMembers] = useState(false);
  const [files, setFiles] = useState(false);
  const {
    text: draft,
    setText: setDraft,
    attachment,
    setAttachment,
    sending,
    unsure,
    reply,
    setReply,
    error: validationMessage,
    beginSend,
  } = useDirectDraft(me, dm.id);
  const [page, setPage] = useState<ChatPage>();
  const [more, setMore] = useState(false);
  const [error, setError] = useState("");
  const [retry, setRetry] = useState(0);
  const revision = useDirectory((s) => s.revision);
  const [visible, setVisible] = useState(document.visibilityState === "visible");
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const searchToggle = useRef<HTMLButtonElement>(null);
  const transcript = useRef<HTMLDivElement>(null);
  const atEnd = useRef(true);
  const requestId = useRef(0);
  const [firstUnread] = useState(() => (dm.read_seq < dm.last_seq ? dm.read_seq + 1 : null));
  const lastRead = useRef(dm.read_seq);
  const active = focused && visible;
  const refresh = () => setRetry((n) => n + 1);
  useEffect(() => {
    const update = () => setVisible(document.visibilityState === "visible");
    document.addEventListener("visibilitychange", update);
    return () => document.removeEventListener("visibilitychange", update);
  }, []);
  useEffect(() => {
    if (!active) {
      setPage(undefined);
      setEmojiOpen(false);
      return;
    }
    const request = ++requestId.current;
    const c = new AbortController();
    const timer = window.setTimeout(
      () => {
        void socialAPI
          .messages(dm.id, query, undefined, c.signal)
          .then((next) => {
            if (c.signal.aborted || request !== requestId.current) return;
            setPage((prev) => {
              if (
                !prev ||
                query ||
                !next.messages.length ||
                !prev.messages.some((row) => row.seq === next.messages[0].seq)
              )
                return next;
              return {
                messages: mergeMessages(prev.messages, next.messages),
                next_before: prev.next_before,
              };
            });
            setError("");
          })
          .catch(() => {
            if (!c.signal.aborted) {
              setPage(undefined);
              setError("Couldn’t open this conversation.");
            }
          });
      },
      query ? 180 : 0,
    );
    return () => {
      c.abort();
      clearTimeout(timer);
      requestId.current = request + 1;
    };
  }, [dm.id, revision, query, retry, active]);
  const latest = page?.messages.at(-1)?.seq ?? 0;
  useEffect(() => {
    if (!active || query || !latest || !atEnd.current) return;
    const node = transcript.current;
    if (node) node.scrollTop = node.scrollHeight;
  }, [active, latest, query]);
  const markRead = useCallback(() => {
    if (
      !active ||
      query ||
      !latest ||
      latest <= lastRead.current ||
      !atEnd.current ||
      members ||
      files
    )
      return;
    lastRead.current = latest;
    void socialAPI
      .read(dm.id, latest)
      .then(() => refreshDirectory())
      .catch(() => {
        lastRead.current = dm.read_seq;
      });
  }, [active, latest, files, members, query, dm.id, dm.read_seq]);
  useEffect(markRead, [markRead]);
  async function older() {
    if (!page?.next_before || more) return;
    const token = requestId.current;
    const node = transcript.current;
    const height = node?.scrollHeight ?? 0;
    setMore(true);
    try {
      const prior = await socialAPI.messages(dm.id, query, page.next_before);
      if (token !== requestId.current) return;
      setPage({
        messages: mergeMessages(prior.messages, page.messages),
        next_before: prior.next_before,
      });
      if (node)
        requestAnimationFrame(() => {
          if (requestId.current === token) node.scrollTop += node.scrollHeight - height;
        });
    } catch {
      failed();
    } finally {
      setMore(false);
    }
  }
  async function send() {
    if (!active || !page || error) return;
    const request = beginSend();
    if (!request) return;
    try {
      const saved = await socialAPI.send(dm.id, request.message);
      if (!request.finish(true)) return;
      atEnd.current = true;
      setPage((prev) => ({ ...prev, messages: mergeMessages(prev?.messages ?? [], [saved]) }));
      void refreshDirectory();
    } catch {
      if (request.finish(false)) failed();
    }
  }
  function changeQuery(next: string) {
    // Toggling search with an empty query does not trigger a reload.
    if (query === next) return;
    setQuery(next);
    setPage(undefined);
    setError("");
    atEnd.current = true;
  }
  const peer =
    dm.kind === "direct"
      ? (dm.members.find((person) => person.user_id !== me) ?? dm.members[0])
      : undefined;
  const deliveryStatus =
    attachment || unsure ? (
      <>
        {attachment && (
          <div className="flex items-start gap-1">
            <div className="min-w-0 flex-1">
              <div className="flex min-w-0 items-center gap-1">
                <Text size="meta" weight="semibold" full className="min-w-0">
                  {attachment.name}
                </Text>
                <Text size="meta" tone="muted" className="shrink-0">
                  v{attachment.current_version}
                </Text>
              </div>
              <Text size="meta" wrap>
                {dm.kind === "group"
                  ? "Everyone in this group, including future members, keeps a copy even if you revoke Library access."
                  : "Everyone in this chat keeps a copy even if you revoke Library access."}
              </Text>
            </div>
            <IconButton
              label="Remove file"
              disabled={sending}
              onClick={() => setAttachment(undefined)}
            >
              <X />
            </IconButton>
          </div>
        )}
        {unsure && <Text wrap>Send unconfirmed. Retry to check delivery.</Text>}
      </>
    ) : undefined;
  const quiet = Boolean(page && !page.messages.length && !query);
  return (
    <FramedPage
      toolbar={
        <ChannelHeader
          icon={peer ? undefined : Users}
          leading={peer ? <FriendFace person={peer} size="xs" /> : undefined}
          name={name}
          actions={[
            {
              id: "members",
              icon: Users,
              label: "Conversation members",
              priority: 5,
              pressed: members,
              onSelect: () => setMembers(true),
            },
          ]}
          end={
            <IconButton
              ref={searchToggle}
              label="Search messages"
              aria-pressed={search}
              onClick={() => {
                setSearch(!search);
                changeQuery("");
              }}
            >
              <Search />
            </IconButton>
          }
        />
      }
    >
      <div className="flex h-full min-h-0 min-w-0 flex-col">
        {search && (
          <>
            <div className="shrink-0 px-3 py-2">
              <SearchField
                autoFocus
                aria-label="Search in conversation"
                placeholder="Find a message"
                value={query}
                onChange={(e) => changeQuery(e.target.value)}
                onKeyDown={(event) => {
                  if (event.key !== "Escape" || event.currentTarget.value) return;
                  event.preventDefault();
                  event.stopPropagation();
                  setSearch(false);
                  searchToggle.current?.focus();
                }}
              />
            </div>
            <Separator />
          </>
        )}
        <div
          ref={transcript}
          role="log"
          aria-label="Conversation"
          className={cn(
            "misty-scrollbar-flush misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto overscroll-contain [overflow-anchor:none]",
            composerScrollClass,
          )}
          onScroll={(e) => {
            const el = e.currentTarget;
            atEnd.current = el.scrollHeight - el.scrollTop - el.clientHeight < 32;
            markRead();
          }}
        >
          {error ? (
            <EmptyState title={error} action={{ label: "Retry", onClick: refresh }} />
          ) : !page ? (
            <PaneLoading label="Loading messages" />
          ) : (
            <div className={cn(quiet ? "my-auto" : "mt-auto", "flex min-w-0 flex-col pt-4 pb-6")}>
              {page.next_before && (
                <div className="flex justify-center px-4 pb-2">
                  <Button variant="quiet" disabled={more} onClick={() => void older()}>
                    Earlier messages
                  </Button>
                </div>
              )}
              {!page.next_before && !query ? (
                <div className="px-4">
                  <ChannelWelcome
                    mark={peer ? <FriendFace person={peer} size="xl" /> : undefined}
                    icon={peer ? undefined : Users}
                    title={page.messages.length ? name : "Say hello"}
                    line={
                      dm.kind === "group"
                        ? "Anyone added later can read the full history."
                        : dm.agents?.length
                          ? "See conversation members for linked agents."
                          : "Only you and " + name + " are in this chat."
                    }
                  />
                </div>
              ) : !page.messages.length ? (
                <EmptyState title="No matching messages" line="Try another word." />
              ) : null}
              {page.messages.map((post, index) => (
                <DirectMessageRow
                  key={post.id}
                  post={post}
                  dm={dm}
                  me={me}
                  refresh={refresh}
                  previous={page.messages[index - 1]}
                  unread={!query && post.seq === firstUnread}
                  onReply={
                    sending || !active
                      ? undefined
                      : (next) => {
                          if (!setReply(next)) return;
                          setSearch(false);
                          changeQuery("");
                          requestAnimationFrame(() => inputRef.current?.focus());
                        }
                  }
                />
              ))}
            </div>
          )}
        </div>
        <ComposerDock aria-label="Message composer">
          {deliveryStatus}
          <MessageComposer
            variant="dock"
            inputRef={inputRef}
            validationMessage={validationMessage}
            status={
              reply && page && !error ? (
                <ComposerStatusRow
                  icon={Reply}
                  label="Quoting"
                  actions={
                    <IconButton
                      label="Cancel reply"
                      disabled={sending}
                      onClick={() => {
                        setReply();
                        inputRef.current?.focus();
                      }}
                    >
                      <X />
                    </IconButton>
                  }
                >
                  <span>{reply.author}</span>
                  <Text bare as="span" size="meta" tone="muted" className="ml-2">
                    {reply.excerpt}
                  </Text>
                </ComposerStatusRow>
              ) : undefined
            }
            inputProps={{
              "aria-label": "Message " + name,
              placeholder: "Message " + name,
              value: draft,
              readOnly: sending,
              onChange: (e) => setDraft(e.target.value),
              onKeyDown: (e) => {
                if (e.nativeEvent.isComposing || e.keyCode === 229) return;
                if (e.key === "Escape" && reply && !e.shiftKey) {
                  e.preventDefault();
                  e.stopPropagation();
                  setReply();
                  return;
                }
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  if (!e.repeat) void send();
                }
              },
            }}
            end={
              <>
                <IconButton
                  label="Attach a copy from My Library"
                  disabled={sending}
                  onClick={() => setFiles(true)}
                >
                  <Paperclip />
                </IconButton>
                <ChatEmojiPicker
                  side="top"
                  align="end"
                  open={emojiOpen}
                  onOpenChange={setEmojiOpen}
                  onSelect={(emoji) => insertEmoji(inputRef.current, draft, emoji, setDraft)}
                >
                  <IconButton label="Emoji" disabled={sending} aria-pressed={emojiOpen}>
                    <Smile />
                  </IconButton>
                </ChatEmojiPicker>
                <MessageComposerSend
                  label={unsure ? "Retry send" : "Send"}
                  busy={sending}
                  disabled={
                    (!draft.trim() && !attachment) || !page || !!error || !!validationMessage
                  }
                  onClick={() => void send()}
                />
              </>
            }
          />
        </ComposerDock>
        {members && (
          <ConversationMembers
            dm={dm}
            friends={friends}
            me={me}
            close={() => setMembers(false)}
            leave={close}
          />
        )}
        {files && (
          <PickAttachment
            close={() => setFiles(false)}
            pick={(item) => {
              setAttachment(item);
              setFiles(false);
            }}
          />
        )}
      </div>
    </FramedPage>
  );
}
