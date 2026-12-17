// Adapted from T3 Code threadPopoutActions.ts and threadPopoutStore.ts at
// 3230a8a3 (MIT © 2026 T3 Tools Inc.). The source stays mounted with its drafts.
import { useEffect } from "react";
import { notify } from "@misty/ui";
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import {
  currentProfile,
  currentWindowId,
  spaceWindow,
  takeThreadWindow,
  changeThreadWindow,
  onThreadReturn,
  type ThreadWindowRoute,
} from "@/features/app-windows";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isMobileApp } from "@/shared/platform/mobile";
import { agentThreadPath } from "./thread_route";
import { threadAPI } from "./thread_api";
import type { ThreadPlace } from "./thread_types";

function windowOwner(account: string, space: string) {
  if (
    !account ||
    !space ||
    readAPIAccountId() !== account ||
    spaceWindow().spaceId !== space ||
    isAPISessionTransitioning() ||
    isAPISignedOut() ||
    !hasTauriInternals() ||
    isMobileApp()
  )
    return;
  return JSON.stringify([
    account,
    readAPISessionGeneration(),
    space,
    currentProfile().id,
    currentWindowId(),
  ]);
}
function sameThread(a: ThreadWindowRoute, b: ThreadPlace) {
  return (
    a.spaceId === b.spaceId &&
    a.channelId === b.channelId &&
    a.agentId === b.agentId &&
    a.threadId === b.threadId &&
    a.projectId === b.projectId
  );
}
let incoming: { route: ThreadWindowRoute; owner: string } | undefined;
let initial: Promise<ThreadWindowRoute | undefined> | undefined;
let consumed = false;
const tickets = new Map<string, { owner: string; route: ThreadWindowRoute }>();
const pending = new Set<string>();

export function returningThread(account: string, place: ThreadPlace) {
  return (
    !!incoming &&
    incoming.owner === windowOwner(account, place.spaceId) &&
    sameThread(incoming.route, place)
  );
}

async function verify(route: ThreadWindowRoute, valid: () => boolean) {
  const { spaceId, agentId, channelId, threadId, projectId } = route;
  if (!valid() || route.profile !== currentProfile().id) throw Error();
  const { conversations } = await spacesGateway.get().conversations(spaceId);
  if (!valid()) throw Error();
  const found = conversations.filter((row) => row.id === channelId);
  const channel = found[0];
  if (
    found.length !== 1 ||
    channel.space_id !== spaceId ||
    channel.kind !== "agent" ||
    channel.agent_id !== agentId ||
    (channel.project_id ?? "") !== projectId ||
    channel.archived_at ||
    channel.agent_unavailable ||
    channel.project_member === false ||
    !channel.readable ||
    !channel.permissions?.includes("messages.read")
  )
    throw Error();
  const { threads } = await threadAPI.list(spaceId, channelId);
  if (!valid()) throw Error();
  const matches = threads.filter((row) => row.id === threadId);
  if (
    matches.length !== 1 ||
    matches[0].space_id !== spaceId ||
    matches[0].conversation_id !== channelId ||
    matches[0].importing ||
    !matches[0].last_seq
  )
    throw Error();
}

function failed() {
  notify({
    tone: "error",
    message: "Couldn’t open this thread window. Check the original window and thread access.",
  });
}

export async function switchThreadWindow(
  account: string,
  place: ThreadPlace,
  current: () => boolean,
) {
  const owner = windowOwner(account, place.spaceId);
  if (!owner || !current()) return;
  // Explicitly allow only identifiers even if the caller has extra properties.
  const { spaceId, projectId, channelId, agentId, threadId } = place;
  const route = {
    account,
    profile: currentProfile().id,
    spaceId,
    projectId,
    channelId,
    agentId,
    threadId,
  };
  const key = JSON.stringify([owner, threadId]);
  if (pending.has(key)) return;
  const valid = () => owner === windowOwner(account, spaceId) && current();
  pending.add(key);
  let ticket = "";
  try {
    await verify(route, valid);
    if (!valid()) return;
    const returning = returningThread(account, place);
    ticket = crypto.randomUUID();
    if (!returning) tickets.set(ticket, { owner, route });
    await changeThreadWindow(route, ticket, returning);
  } catch {
    tickets.delete(ticket);
    if (valid()) failed();
  } finally {
    pending.delete(key);
  }
}

// Bootstrap only after the existing workspace and its authenticated Space are ready.
export function useThreadWindowRoutes(account: string, space: string) {
  const owner = windowOwner(account, space);
  useEffect(() => {
    if (!owner) return;
    let live = true;
    let stop: (() => void) | undefined;
    let latest = 0;
    const current = () => live && owner === windowOwner(account, space);
    const open = async (route: ThreadWindowRoute, first: boolean) => {
      if (
        !current() ||
        route.account !== account ||
        route.spaceId !== space ||
        route.profile !== currentProfile().id
      )
        return;
      const revision = ++latest;
      const valid = () => current() && revision === latest;
      try {
        await verify(route, valid);
        if (
          !valid() ||
          document.activeElement?.closest(
            ".xterm,[data-terminal-pane],[data-herdr-stage],.cm-editor,[data-browser-shortcuts],[role=dialog],[role=alertdialog]",
          )
        )
          return;
        if (first) incoming = { owner, route };
        requestOpenRoute(agentThreadPath(space, route.channelId, route.threadId));
      } catch {
        if (valid()) failed();
      }
    };
    void onThreadReturn((ticket) => {
      const known = tickets.get(ticket);
      if (known?.owner === owner && current()) void open(known.route, false);
    })
      .then((release) => {
        if (live) stop = release;
        else release();
      })
      .catch(() => undefined);
    if (!consumed) {
      initial ??= takeThreadWindow();
      void initial
        .then((route) => {
          if (!current() || consumed) return;
          consumed = true;
          if (route) void open(route, true);
        })
        .catch(() => {
          if (current()) consumed = true;
        });
    }
    return () => {
      live = false;
      stop?.();
      for (const [ticket, record] of tickets) if (record.owner === owner) tickets.delete(ticket);
    };
  }, [owner, space, account]);
}
