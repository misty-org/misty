import {
  Badge,
  BottomSheet,
  Button,
  ChoiceGroup,
  ConfirmSheet,
  EmptyState,
  Icon,
  IconButton,
  Notice,
  Press,
  Spinner,
  Text,
  TextField,
} from "@misty-ui/mobile";
import { Check, MessageSquare, RotateCcw, Trash2 } from "lucide-react-native";
import { useCallback, useEffect, useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { Face } from "@/features/spaces/chats/Face";
import { useChats } from "@/state/chatStore";
import type { Person } from "@/state/chatTypes";
import type { LibraryFile } from "@/state/libraryTypes";
import { reasonOf } from "@/state/reason";
import { server } from "@/state/server";
import {
  activeMentionQuery,
  anchorSummary,
  commentTypeForFile,
  mentionUserIds,
  type ArtifactCommentReply,
  type ArtifactCommentThread,
  type CommentFilter,
} from "./artifactCommentsHelpers";
import { agoText, titleOf } from "./kinds";

function MentionPicker({
  text,
  people,
  onPick,
}: {
  text: string;
  people: readonly Person[];
  onPick(nextText: string): void;
}) {
  const query = useMemo(() => activeMentionQuery(text), [text]);
  const matches = useMemo(() => {
    if (!query) return [];
    const asked = query.query.toLowerCase();
    return people
      .filter((person) => !person.ownerId && (!asked || person.name.toLowerCase().includes(asked)))
      .slice(0, 5);
  }, [people, query]);

  if (!query || !matches.length) return null;
  return (
    <ScrollView horizontal showsHorizontalScrollIndicator={false} className="mb-1.5">
      <View className="flex-row gap-1.5">
        {matches.map((person) => (
          <Press
            key={person.id}
            accessibilityLabel={`Mention ${person.name}`}
            wash="rounded-full bg-control-active"
            className="flex-row items-center gap-1.5 rounded-full border border-charcoal-border bg-charcoal-card px-2.5 py-1"
            onPress={() => onPick(`${text.slice(0, query.start)}@${person.name} `)}
          >
            <Face person={person} size="xs" />
            <Text size="caption" weight="medium">
              @{person.name}
            </Text>
          </Press>
        ))}
      </View>
    </ScrollView>
  );
}

function CommentLine({
  userId,
  authorName,
  body,
  createdAt,
  people,
}: {
  userId?: string;
  authorName?: string;
  body: string;
  createdAt: string;
  people: readonly Person[];
}) {
  const person = people.find((item) => item.id === userId) ?? {
    id: userId ?? "someone",
    name: authorName || "Someone",
    presence: "offline" as const,
  };
  const at = Date.parse(createdAt);
  return (
    <View className="flex-row gap-2">
      <Face person={person} size="xs" />
      <View className="min-w-0 flex-1">
        <View className="flex-row items-baseline gap-1.5">
          <Text size="meta" weight="medium" oneLine className="shrink">
            {person.name}
          </Text>
          {Number.isFinite(at) ? (
            <Text size="caption" tone="muted">
              {agoText(at)}
            </Text>
          ) : null}
        </View>
        <Text className="mt-0.5">{body}</Text>
      </View>
    </View>
  );
}

/** Mobile bottom sheet for reading, replying to, mentioning in, resolving, and reopening artifact comments. */
export function ArtifactCommentsSheet({
  file,
  open,
  onClose,
}: {
  file: LibraryFile;
  open: boolean;
  onClose: () => void;
}) {
  const people = useChats((state) => state.people);
  const [threads, setThreads] = useState<ArtifactCommentThread[]>([]);
  const [loading, setLoading] = useState(false);
  const [problem, setProblem] = useState<string>();
  const [filter, setFilter] = useState<CommentFilter>("open");
  const [activeThreadId, setActiveThreadId] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [replyDraft, setReplyDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<ArtifactCommentThread | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setProblem(undefined);
    try {
      const res = await server<{ threads?: ArtifactCommentThread[] }>(
        `/spaces/${encodeURIComponent(file.spaceId)}/artifacts/${encodeURIComponent(file.id)}/comments?status=all`,
      );
      setThreads(Array.isArray(res?.threads) ? res.threads : []);
    } catch (cause) {
      setProblem(reasonOf(cause));
    } finally {
      setLoading(false);
    }
  }, [file.id, file.spaceId]);

  useEffect(() => {
    if (open) void load();
  }, [load, open]);

  const openCount = threads.filter((item) => item.status === "open").length;
  const resolvedCount = threads.filter((item) => item.status === "resolved").length;
  const visible = useMemo(() => {
    if (filter === "all") return threads;
    return threads.filter((item) => item.status === filter || item.id === activeThreadId);
  }, [activeThreadId, filter, threads]);

  const handleCreate = async () => {
    const body = draft.trim();
    if (!body || busy) return;
    setBusy(true);
    setProblem(undefined);
    try {
      const created = await server<ArtifactCommentThread>(
        `/spaces/${encodeURIComponent(file.spaceId)}/artifacts/${encodeURIComponent(file.id)}/comments`,
        {
          method: "POST",
          body: JSON.stringify({
            artifact_type: commentTypeForFile(file),
            anchor: { kind: "general" },
            body,
            mentions: mentionUserIds(body, people),
          }),
        },
      );
      setThreads((prev) => [...prev, created]);
      setDraft("");
      setActiveThreadId(created.id);
      if (filter === "resolved") setFilter("open");
    } catch (cause) {
      setProblem(reasonOf(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleReply = async (threadId: string) => {
    const body = replyDraft.trim();
    if (!body || busy) return;
    setBusy(true);
    setProblem(undefined);
    try {
      const reply = await server<ArtifactCommentReply>(
        `/spaces/${encodeURIComponent(file.spaceId)}/comments/${encodeURIComponent(threadId)}/replies`,
        {
          method: "POST",
          body: JSON.stringify({
            body,
            mentions: mentionUserIds(body, people),
          }),
        },
      );
      setThreads((prev) =>
        prev.map((item) =>
          item.id === threadId ? { ...item, replies: [...item.replies, reply] } : item,
        ),
      );
      setReplyDraft("");
    } catch (cause) {
      setProblem(reasonOf(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleToggleStatus = async (thread: ArtifactCommentThread) => {
    if (busy) return;
    const action = thread.status === "resolved" ? "reopen" : "resolve";
    setBusy(true);
    setProblem(undefined);
    try {
      const updated = await server<ArtifactCommentThread>(
        `/spaces/${encodeURIComponent(file.spaceId)}/comments/${encodeURIComponent(thread.id)}/${action}`,
        { method: "POST", body: JSON.stringify({}) },
      );
      setThreads((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
    } catch (cause) {
      setProblem(reasonOf(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async (thread: ArtifactCommentThread) => {
    await server(
      `/spaces/${encodeURIComponent(file.spaceId)}/comments/${encodeURIComponent(thread.id)}`,
      { method: "DELETE" },
    );
    setThreads((prev) => prev.filter((item) => item.id !== thread.id));
    if (activeThreadId === thread.id) setActiveThreadId(null);
  };

  return (
    <>
      <BottomSheet
        open={open}
        onClose={onClose}
        title={`Comments · ${titleOf(file.name)}`}
        full
        footer={
          <View className="border-t border-charcoal-border px-4 pt-2.5">
            <MentionPicker text={draft} people={people} onPick={setDraft} />
            <View className="flex-row items-end gap-2">
              <View className="flex-1">
                <TextField
                  label="Add a comment (type @ to mention)"
                  value={draft}
                  onChangeText={setDraft}
                  multiline
                />
              </View>
              <Button
                label="Post"
                variant="primary"
                busy={busy}
                disabled={!draft.trim()}
                onPress={() => void handleCreate()}
              />
            </View>
          </View>
        }
      >
        <View className="gap-3 px-4 pt-1 pb-4">
          <ChoiceGroup
            label="Filter comments"
            value={filter}
            onChange={setFilter}
            options={[
              { value: "open", label: "Open", count: openCount },
              { value: "resolved", label: "Resolved", count: resolvedCount },
              { value: "all", label: "All", count: threads.length },
            ]}
          />

          {problem ? (
            <Notice
              tone="error"
              message={problem}
              action={{ label: "Try again", onPress: () => void load() }}
            />
          ) : null}

          {loading && !threads.length ? (
            <View className="items-center py-10">
              <Spinner label="Loading comments" />
            </View>
          ) : visible.length ? (
            visible.map((thread) => {
              const selected = activeThreadId === thread.id;
              const resolved = thread.status === "resolved";
              const anchor = anchorSummary(thread.anchor);
              return (
                <View
                  key={thread.id}
                  className="gap-2.5 rounded-xl border border-charcoal-border bg-charcoal-card p-3"
                >
                  <View className="flex-row items-center justify-between gap-2">
                    <View className="min-w-0 flex-1 flex-row flex-wrap items-center gap-1.5">
                      {anchor ? <Badge label={anchor} tone="blue" /> : null}
                      {resolved ? <Badge label="Resolved" tone="green" /> : null}
                    </View>
                    <View className="flex-row items-center gap-1">
                      <IconButton
                        label={resolved ? "Reopen thread" : "Resolve thread"}
                        icon={resolved ? RotateCcw : Check}
                        disabled={busy}
                        onPress={() => void handleToggleStatus(thread)}
                      />
                      {thread.can_delete ? (
                        <IconButton
                          label="Delete thread"
                          icon={Trash2}
                          disabled={busy}
                          onPress={() => setPendingDelete(thread)}
                        />
                      ) : null}
                    </View>
                  </View>

                  <CommentLine
                    userId={thread.author_user_id}
                    authorName={thread.author_name}
                    body={thread.body}
                    createdAt={thread.created_at}
                    people={people}
                  />

                  {thread.replies.length ? (
                    <View className="ml-3 gap-2 border-l border-charcoal-border pl-2.5">
                      {thread.replies.map((reply) => (
                        <CommentLine
                          key={reply.id}
                          userId={reply.author_user_id}
                          authorName={reply.author_name}
                          body={reply.body}
                          createdAt={reply.created_at}
                          people={people}
                        />
                      ))}
                    </View>
                  ) : null}

                  {selected ? (
                    <View className="pt-1">
                      <MentionPicker text={replyDraft} people={people} onPick={setReplyDraft} />
                      <View className="flex-row items-end gap-2">
                        <View className="flex-1">
                          <TextField
                            label="Write a reply…"
                            value={replyDraft}
                            onChangeText={setReplyDraft}
                            multiline
                          />
                        </View>
                        <Button
                          label="Reply"
                          variant="primary"
                          size="sm"
                          busy={busy}
                          disabled={!replyDraft.trim()}
                          onPress={() => void handleReply(thread.id)}
                        />
                      </View>
                    </View>
                  ) : (
                    <Press
                      accessibilityLabel="Reply to thread"
                      wash="rounded-md bg-row-hover"
                      className="self-start px-1 py-0.5"
                      onPress={() => {
                        setActiveThreadId(thread.id);
                        setReplyDraft("");
                      }}
                    >
                      <Text size="meta" tone="muted">
                        {thread.replies.length
                          ? `${thread.replies.length} ${thread.replies.length === 1 ? "reply" : "replies"} · Reply`
                          : "Reply"}
                      </Text>
                    </Press>
                  )}
                </View>
              );
            })
          ) : (
            <EmptyState
              title={filter === "resolved" ? "Nothing resolved yet" : "No comments yet"}
              line="Start a discussion below. Type @ to notify a teammate."
              mark={<Icon icon={MessageSquare} size={28} color="cream-muted" />}
            />
          )}
        </View>
      </BottomSheet>

      <ConfirmSheet
        open={Boolean(pendingDelete)}
        onClose={() => setPendingDelete(null)}
        title="Delete comment thread?"
        body="This removes the thread and all of its replies."
        confirm="Delete"
        danger
        onConfirm={async () => {
          if (pendingDelete) await handleDelete(pendingDelete);
        }}
      />
    </>
  );
}
