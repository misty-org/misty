// Adapted from T3 Code packages/client-runtime/src/composerThreadItems.ts and
// packages/shared/src/composerContextReferences.ts at 3230a8a3.
// MIT, Copyright (c) 2026 T3 Tools Inc. See NOTICE.
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { useEffect, useMemo, useState } from "react";
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { useThreadStore, type ChannelEntry } from "@/features/agents/channel-threads/thread_store";
import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";
import { spaceWindow } from "@/features/app-windows";
import { linkedThreadFor, linkedThreadLink } from "@/shared/lib/linked_thread_route";
import { isMobileApp } from "@/shared/platform/mobile";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { threadDraftKey } from "@/features/agents/conversations/composer/prompt_stash";
import { normalizeSearchQuery, scoreQueryMatch } from "./search_ranking";

const COMPOSER_THREAD_RESULT_LIMIT = 5;

// A title can come from another participant. Never turn it into a file
// mention, model hint, command or extra line in the prompt.
export function threadLabel(title: string) {
  const clean = title
    .normalize("NFC")
    .replace(/[^\p{L}\p{M}\p{N} .,'’_+&-]+/gu, " ")
    .replace(/\s+/g, " ")
    .trim();
  return Array.from(clean).slice(0, 120).join("");
}

export function matchComposerThreadItems(channel: ChannelEntry, place: ThreadPlace, query: string) {
  const term = normalizeSearchQuery(query.normalize("NFC"));
  if (!term || term.length > 256) return [];
  const visible = channel.threads.filter(
    (row) =>
      row.space_id === place.spaceId &&
      row.conversation_id === place.channelId &&
      row.open &&
      !row.importing,
  );
  if (!visible.some((row) => row.id === place.threadId)) return [];
  return visible
    .flatMap((row) => {
      if (!row.id || row.id === place.threadId || containsReviewCredential(row.title || ""))
        return [];
      const name = threadLabel(row.title || (row.main ? "Main thread" : "New thread"));
      const score = scoreQueryMatch({
        value: normalizeSearchQuery(name),
        query: term,
        exactBase: 0,
        prefixBase: 1,
        boundaryBase: 2,
        includesBase: 3,
        ignorePosition: true,
      });
      return score === null
        ? []
        : [{ name, id: row.id, score, updated: Date.parse(row.updated_at) || 0 }];
    })
    .sort((a, b) => a.score - b.score || b.updated - a.updated || a.id.localeCompare(b.id))
    .slice(0, COMPOSER_THREAD_RESULT_LIMIT);
}

export function currentReferenceChannel(channel: ChannelEntry, place: ThreadPlace, scope: string) {
  const session = channel.referenceSession;
  return (
    !!session?.accountId &&
    channel.loaded &&
    !channel.error &&
    channel.place.spaceId === place.spaceId &&
    channel.place.channelId === place.channelId &&
    !isAPISessionTransitioning() &&
    !isAPISignedOut() &&
    session.accountId === readAPIAccountId() &&
    session.generation === readAPISessionGeneration() &&
    threadDraftKey(session.accountId, place) === scope &&
    spaceWindow().spaceId === place.spaceId &&
    useThreadStore.getState().channels[place.channelId] === channel
  );
}

// Prepare up to five account-bound links locally. Neither searching nor
// selecting a reference opens a thread or reads its messages.
async function references(channel: ChannelEntry, place: ThreadPlace, scope: string, query: string) {
  const account = channel.referenceSession?.accountId;
  if (!account) return [];
  const results = matchComposerThreadItems(channel, place, query);
  return Promise.all(
    results.map(async ({ name, id }) => {
      const target = await linkedThreadFor(account, {
        spaceId: place.spaceId,
        channelId: place.channelId,
        threadId: id,
      });
      return {
        key: `thread:${place.spaceId}:${place.channelId}:${id}`,
        name,
        description: results.some((row) => row.id !== id && row.name === name) ? id.slice(-8) : "",
        icon: "thread" as const,
        source: "Thread",
        insert: `Thread “${name}” (${linkedThreadLink(target)}) `,
        current: () => currentReferenceChannel(channel, place, scope),
      };
    }),
  );
}

export function useThreadMentions(query: string, scope?: string, place?: ThreadPlace) {
  const channel = useThreadStore((state) =>
    query && scope && place ? state.channels[place.channelId] : undefined,
  );
  const request = useMemo(() => {
    if (
      !channel ||
      !scope ||
      !place ||
      isMobileApp() ||
      !hasTauriInternals() ||
      !currentReferenceChannel(channel, place, scope)
    )
      return;
    return { channel, place, scope, query };
  }, [channel, place, query, scope]);
  const [result, setResult] = useState<{
    request: typeof request;
    matches: Awaited<ReturnType<typeof references>>;
  }>();
  useEffect(() => {
    if (!request) {
      setResult(undefined);
      return;
    }
    let live = true;
    const { channel, place, scope, query } = request;
    void references(channel, place, scope, query)
      .catch(() => [])
      .then((matches) => {
        if (live) setResult({ request, matches });
      });
    return () => {
      live = false;
    };
  }, [request]);
  const ready = request && result?.request === request;
  return {
    pending: !!request && !ready,
    matches: ready ? result.matches.filter((item) => item.current()) : [],
  };
}
