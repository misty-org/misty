import { useCallback, useEffect, useRef, useState } from "react";
import { Paperclip, Search, SmilePlus, Users, X } from "lucide-react";
import {
  FramedBar,
  FramedPage,
  Button,
  ChannelMessage,
  ChannelMessageText,
  ChannelReactions,
  EmptyState,
  IconButton,
  MessageComposer,
  MessageComposerSend,
  PaneLoading,
  ReactionChip,
  SearchField,
  Text,
  notify,
} from "@misty/ui";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import { useMemberPicture } from "@/features/spaces/members/member_pictures";
import { downloadProtectedFile } from "@/features/spaces/api/protected_download";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import {
  directName,
  directPath,
  mergeMessages,
  socialAPI,
  type ChatPage,
  type ChatPost,
  type Direct,
  type DirectSend,
  type Friend,
} from "./social_api";
import { refreshDirectory, useDirectory } from "./social_directory";
import { PickAttachment, ConversationMembers } from "./DirectOptions";

interface Props {
  dm: Direct;
  friends: Friend[];
  me: string;
  focused: boolean;
  close: () => void;
}

const failed = () =>
  notify({ message: "That didn’t go through. Check your access and try again.", tone: "error" });
const formatter = new Intl.DateTimeFormat(undefined, {
  hour: "numeric",
  minute: "2-digit",
  month: "short",
  day: "numeric",
});

function Post({
  dm,
  post,
  me,
  refresh,
}: {
  dm: Direct;
  post: ChatPost;
  me: string;
  refresh: () => void;
}) {
  const person = dm.members.find((p) => p.user_id === post.sender_user_id);
  const url = useMemberPicture(person?.user_id ?? "", person?.avatar_version ?? 0);
  const name = person?.username ?? "Former member";
  const [adding, setAdding] = useState(false);
  const [pending, setPending] = useState(false);
  const emoji = [...new Set((post.reactions ?? []).map((r) => r.emoji))];
  async function toggle(value: string) {
    if (pending) return;
    setPending(true);
    try {
      await socialAPI.react(
        dm.id,
        post.id,
        value,
        !!post.reactions?.some((r) => r.user_id === me && r.emoji === value),
      );
      setAdding(false);
      refresh();
    } catch {
      failed();
    } finally {
      setPending(false);
    }
  }
  return (
    <ChannelMessage
      avatar={<ChatAvatar id={post.sender_user_id} name={name} size="lg" src={url ?? undefined} />}
      name={name}
      time={formatter.format(new Date(post.created_at))}
      dateTime={post.created_at}
      after={
        <>
          {post.attachments?.map((file) => (
            <Button
              key={file.id}
              size="sm"
              variant="secondary"
              onClick={() =>
                void downloadProtectedFile(
                  directPath(dm.id) + "/attachments/" + encodeURIComponent(file.id),
                  file.name,
                  { cache: "no-store" },
                ).catch(failed)
              }
            >
              <Paperclip />
              {file.name}
            </Button>
          ))}
          <ChannelReactions
            add={
              <IconButton label="React" onClick={() => setAdding((v) => !v)}>
                <SmilePlus />
              </IconButton>
            }
          >
            {emoji.map((value) => (
              <ReactionChip
                key={value}
                emoji={value}
                count={post.reactions?.filter((r) => r.emoji === value).length ?? 0}
                mine={post.reactions?.some((r) => r.user_id === me && r.emoji === value)}
                disabled={pending}
                onToggle={() => void toggle(value)}
              />
            ))}
            {adding &&
              ["👍", "❤️", "😂", "🎉", "👀"].map((value) => (
                <Button
                  key={value}
                  size="sm"
                  variant="quiet"
                  disabled={pending}
                  onClick={() => void toggle(value)}
                >
                  {value}
                </Button>
              ))}
          </ChannelReactions>
        </>
      }
    >
      <ChannelMessageText>{post.body}</ChannelMessageText>
    </ChannelMessage>
  );
}

export function DirectConversation({ dm, me, friends, focused, close }: Props) {
  const name = directName(dm, me);
  const [query, setQuery] = useState("");
  const [search, setSearch] = useState(false);
  const [members, setMembers] = useState(false);
  const [files, setFiles] = useState(false);
  const [attachment, setAttachment] = useState<Artifact>();
  const [draft, setDraft] = useState("");
  const [page, setPage] = useState<ChatPage>();
  const [more, setMore] = useState(false);
  const [error, setError] = useState("");
  const [retry, setRetry] = useState(0);
  const [sending, setSending] = useState(false);
  const [unsure, setUnsure] = useState<DirectSend>();
  const revision = useDirectory((s) => s.revision);
  const [visible, setVisible] = useState(document.visibilityState === "visible");
  const transcript = useRef<HTMLDivElement>(null);
  const atEnd = useRef(true);
  const requestId = useRef(0);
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
    if (sending || (!draft.trim() && !attachment) || !active) return;
    const message = unsure ?? {
      body: draft.trim(),
      client_nonce: crypto.randomUUID(),
      attachments: attachment
        ? [{ artifact_id: attachment.id, version: attachment.current_version }]
        : [],
    };
    setSending(true);
    try {
      const saved = await socialAPI.send(dm.id, message);
      setDraft("");
      setAttachment(undefined);
      setUnsure(undefined);
      atEnd.current = true;
      setPage((prev) => ({ ...prev, messages: mergeMessages(prev?.messages ?? [], [saved]) }));
      void refreshDirectory();
    } catch {
      setUnsure(message);
      failed();
    } finally {
      setSending(false);
    }
  }
  function changeQuery(next: string) {
    setQuery(next);
    setPage(undefined);
    setError("");
    atEnd.current = true;
  }
  const deliveryStatus =
    attachment || unsure ? (
      <>
        {attachment && (
          <div className="flex items-center gap-1">
            <Text size="meta" wrap>
              {attachment.name} (v{attachment.current_version}) will be copied for everyone in{" "}
              {name}
              {dm.kind === "group" ? ", including future members" : ""}. Revoking Library access
              won’t remove this copy.
            </Text>
            <IconButton
              label="Remove file"
              disabled={sending}
              onClick={() => {
                setAttachment(undefined);
                setUnsure(undefined);
              }}
            >
              <X />
            </IconButton>
          </div>
        )}
        {unsure && <Text wrap>Send unconfirmed. Retry to check delivery.</Text>}
      </>
    ) : undefined;
  return (
    <FramedPage
      toolbar={
        <FramedBar
          start={
            <Text size="page" weight="semibold">
              {name}
            </Text>
          }
        >
          <IconButton
            label="Search messages"
            onClick={() => {
              setSearch(!search);
              changeQuery("");
            }}
          >
            <Search />
          </IconButton>
          <IconButton label="Conversation members" onClick={() => setMembers(true)}>
            <Users />
          </IconButton>
        </FramedBar>
      }
    >
      <div className="flex h-full min-h-0 flex-col gap-1">
        {search && (
          <div className="px-3">
            <SearchField
              aria-label="Search in conversation"
              placeholder="Find a message"
              value={query}
              onChange={(e) => changeQuery(e.target.value)}
            />
          </div>
        )}
        <div
          ref={transcript}
          role="log"
          aria-label="Conversation"
          className="min-h-0 flex-1 overflow-y-auto py-2"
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
            <>
              {page.next_before && (
                <Button variant="quiet" disabled={more} onClick={() => void older()}>
                  Earlier messages
                </Button>
              )}
              {!page.messages.length && (
                <EmptyState
                  title={query ? "No matching messages" : "Say hello"}
                  line={
                    query
                      ? "Try another word."
                      : dm.kind === "group"
                        ? "Anyone added later can read the full history."
                        : "Only you and " + name + " are in this chat."
                  }
                />
              )}
              {page.messages.map((post) => (
                <Post key={post.id} post={post} dm={dm} me={me} refresh={refresh} />
              ))}
            </>
          )}
        </div>
        {!search && (
          <div className="px-2 pb-2">
            {deliveryStatus}
            <MessageComposer
              variant="channel"
              inputProps={{
                "aria-label": "Message " + name,
                placeholder: "Message " + name,
                value: draft,
                readOnly: sending,
                onChange: (e) => {
                  setDraft(e.target.value);
                  setUnsure(undefined);
                },
                onKeyDown: (e) => {
                  if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                    e.preventDefault();
                    void send();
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
                  <MessageComposerSend
                    label={unsure ? "Retry send" : "Send"}
                    busy={sending}
                    disabled={(!draft.trim() && !attachment) || !page || !!error}
                    onClick={() => void send()}
                  />
                </>
              }
            />
          </div>
        )}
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
              setUnsure(undefined);
              setFiles(false);
            }}
          />
        )}
      </div>
    </FramedPage>
  );
}
