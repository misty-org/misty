// T3 Code GuestShareControls and GuestShareDecider, 3230a8a3 (MIT © 2026 T3 Tools Inc.).
// Guest comments stay in history. Only a human may quote one in the original draft.
import { type RefObject } from "react";
import { create } from "zustand";
import { GuestCommentTray, type GuestCommentEntry, type GuestCommentFile } from "@misty/ui";
import { panelIdentity, panelThread } from "@/features/agents/context-panel/panes/panel_thread";
import {
  useSpaceInfo,
  type SpaceChannelInfo,
} from "@/features/agents/spaces-gateway/spaces_gateway";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import {
  readThreadDraft,
  threadDraftKey,
  writeThreadDraft,
} from "@/features/agents/conversations/composer/prompt_stash";
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { useThreadTurns } from "@/features/agents/conversations/view/thread_rewind";
import { guestTarget } from "./guest_links";
import { browserNonce, guestCommentFiles, guestId } from "./guest_comment_files";
import { decodeBody, threadPromptLengthError } from "./thread_body";
import { useThreadStore } from "./thread_store";
import type { OpenedMessage, ThreadPlace } from "./thread_types";

export type GuestComposer = {
  channel: SpaceChannelInfo;
  field: RefObject<HTMLTextAreaElement | null>;
};
type Decision = Exclude<GuestCommentEntry["status"], "pending">;
type Decisions = ReadonlyMap<string, Decision>;
// Only opaque message IDs and their decisions, scoped to one window and login.
const useGuestReviews = create<{ owner?: string; decisions: Decisions }>(() => ({
  decisions: new Map(),
}));
const empty: Decisions = new Map();
const changed = "The comment or thread changed. Reopen guest comments in the original thread.";

function guestComment(
  message: OpenedMessage,
  account: string,
  thread: string,
): Omit<GuestCommentEntry, "status"> | undefined {
  const { row, text } = message;
  if (
    row.kind !== "comment" ||
    row.thread_id !== thread ||
    row.sender_user_id !== account ||
    !row.id ||
    row.edited_at ||
    message.failed ||
    !text?.trim() ||
    !row.client_nonce ||
    !(guestId.test(row.client_nonce) || browserNonce.test(row.client_nonce))
  )
    return;
  const body = decodeBody<Record<string, unknown>>(row.body);
  const files = guestCommentFiles(message);
  if (
    !body ||
    files === null ||
    Object.keys(body).length !== (files ? 4 : 3) ||
    body.text !== text ||
    typeof body.guest_link_id !== "string" ||
    !guestId.test(body.guest_link_id) ||
    typeof body.guest_name !== "string"
  )
    return;
  const alias = body.guest_name
    .replace(/[\p{Cc}\p{Cf}]/gu, "")
    .replace(/\s+/gu, " ")
    .trim()
    .slice(0, 80);
  return {
    id: row.id,
    name: alias && alias !== "Guest" ? "Guest (" + alias + ")" : "Guest",
    text: text.replace(/\r\n?|[\u2028\u2029]/g, "\n"),
    ...(files ? { files } : {}),
  };
}

function quotedText(message: GuestCommentEntry, files: readonly GuestCommentFile[]) {
  // Attribute the speaker before any possible slash command, including multiline text.
  return [
    "Comment from " + message.name,
    ...message.text.split("\n").map((line) => "> " + line),
    ...files.flatMap((file) => [
      ">",
      "> Guest file " + file.name,
      ...file.text.split(/\r\n?|[\n\u2028\u2029]/).map((line) => "> " + line),
    ]),
  ].join("\n");
}

export function GuestCommentReview({
  channel,
  field,
  account,
  place,
}: GuestComposer & { account: string; place: ThreadPlace }) {
  const shown = useWorkspaceViewShown();
  const space = useSpaceInfo(place.spaceId);
  const entry = useThreadStore((state) => state.threads[place.threadId]);
  const listing = useThreadStore((state) => state.channels[place.channelId]);
  const reviews = useGuestReviews();
  if (
    !shown ||
    !entry?.loaded ||
    entry.error ||
    !entry.messages.some((item) => item.row.kind === "comment")
  )
    return null;

  const identity = panelIdentity();
  const origin = { account, origin: place, writable: true, single: false };
  const scope = threadDraftKey(account, place);
  const owner = JSON.stringify([identity, account]);
  const key = (id: string) => JSON.stringify([scope, place.agentId, place.projectId, id]);
  const current = () => {
    const store = useThreadStore.getState();
    return (
      channel.id === place.channelId &&
      channel.agent_id === place.agentId &&
      (channel.project_id ?? "") === place.projectId &&
      store.channels[place.channelId] === listing &&
      store.threads[place.threadId] === entry &&
      !useThreadTurns.getState().moving[place.threadId] &&
      !!guestTarget(account, space, channel, panelThread(origin, place.threadId, identity))
    );
  };
  if (!current()) return null;
  const decisions = reviews.owner === owner ? reviews.decisions : empty;
  const unique = new Set<string>();
  const ambiguous = new Set<string>();
  for (const { row } of entry.messages) {
    if (unique.has(row.id)) ambiguous.add(row.id);
    unique.add(row.id);
  }
  const messages = entry.messages.flatMap((item) => {
    if (ambiguous.has(item.row.id)) return [];
    const comment = guestComment(item, account, place.threadId);
    return comment
      ? [{ ...comment, status: decisions.get(key(comment.id)) ?? ("pending" as const) }]
      : [];
  });
  if (!messages.length) return null;

  const activeField = () => {
    const node = field.current;
    return current() &&
      document.visibilityState !== "hidden" &&
      node?.isConnected &&
      !node.disabled &&
      !node.readOnly &&
      !node.closest("[hidden],[data-tab-kept]")
      ? node
      : undefined;
  };
  return (
    <GuestCommentTray
      key={key(owner)}
      messages={messages}
      onReturnToDraft={() => activeField()?.focus()}
      onResolve={(message, action, included = []) => {
        const node = activeField();
        if (
          !node ||
          useGuestReviews.getState() !== reviews ||
          !messages.includes(message) ||
          included.some((file) => !message.files?.includes(file)) ||
          new Set(included).size !== included.length ||
          (action === "restore") !== (message.status !== "pending")
        )
          return changed;

        if (action === "quote") {
          const state = useMistyStore.getState();
          if (state.accountId !== account || (!state.queryScope && state.query)) return changed;
          const previous = readThreadDraft(state, scope);
          if (node.value !== previous)
            return "Your draft changed. Check it before quoting this comment.";
          const quote = quotedText(message, included);
          if (
            containsReviewCredential(quote) ||
            /[\p{Bidi_Control}\p{Cc}]/u.test(quote.replace(/[\n\t]/g, ""))
          )
            return "This comment may contain credentials or hidden controls. It can’t be added to a draft.";
          if (previous.includes(quote)) return "This comment is already in your draft.";
          const next = previous ? previous + "\n\n" + quote : quote;
          const issue = threadPromptLengthError(next);
          if (issue) return issue;
          useMistyStore.setState(writeThreadDraft(state, scope, next));
        }

        const updated = new Map(decisions);
        if (action === "restore") updated.delete(key(message.id));
        else updated.set(key(message.id), action === "quote" ? "quoted" : "dismissed");
        useGuestReviews.setState({ owner, decisions: updated });
      }}
    />
  );
}
