// Adapted from T3 Code LinkedThreadPane and linkedThread.ts (3230a8a3,
// MIT © 2026 T3 Tools Inc.). Misty's existing account is the only reader.
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ArrowLeft, Bot, ExternalLink, Link2, RefreshCw, UserRound } from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  Badge,
  Button,
  ChannelMessage,
  ChannelMessageText,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  PaneLoading,
  Separator,
  Text,
} from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { agentThreadEvent, agentThreadPath } from "@/features/agents";
import { linkedThreadLink, type LinkedThread } from "@/shared/lib/linked_thread_route";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { copyShareLink } from "./share_links";
import {
  currentLinkedOwner,
  linkedOwner,
  readLinkedThread,
  type PreviewPage,
} from "./linked_thread";

type Action = "earlier" | "open" | "refresh" | "retry";
type State = { page?: PreviewPage; busy?: Action };
type EventDetail = {
  type?: string;
  space_id?: string;
  payload?: { thread_id?: string; conversation_id?: string; removed_user_ids?: string[] };
};

// The owner and exact route key this component. Neither raw history nor
// messages are written to a global store, an offline cache or a saved tab.
export function LinkedThreadPreview({
  account,
  target,
  onBack,
  item,
}: {
  account: string;
  target: LinkedThread;
  onBack?: () => void;
  item?: { note: ReactNode; onOpened(): void };
}) {
  const opened = useRef(item?.onOpened);
  useLayoutEffect(() => {
    opened.current = item?.onOpened;
  });
  const [scope] = useState(() => linkedOwner(account, target.spaceId));
  const [{ page, busy }, setState] = useState<State>({ busy: "refresh" });
  const run = useRef<(action: Action) => void>(() => {});
  const viewport = useRef<HTMLDivElement>(null);
  const scroll = useRef<{ height: number; top: number } | "end" | undefined>(undefined);
  const { spaceId, channelId, threadId, owner } = target;

  useLayoutEffect(() => {
    let session: AbortController | undefined;
    let previous: PreviewPage | undefined;
    let timer: number | undefined;
    let disposed = false;
    const cancel = () => {
      window.clearTimeout(timer);
      session?.abort();
      session = undefined;
      previous = undefined;
      scroll.current = undefined;
    };
    const drop = () => {
      cancel();
      setState({});
    };
    const available = () => !disposed && !document.hidden && currentLinkedOwner(scope);
    const load = async (action: Action) => {
      if (disposed || session || (action === "earlier" && !previous?.earlier)) return;
      if (!available()) return drop();
      const controller = new AbortController();
      session = controller;
      const before = action === "earlier" ? previous?.rows[0]?.row.seq : undefined;
      setState({ page: previous, busy: action });
      try {
        const next = await readLinkedThread(
          scope,
          { spaceId, channelId, threadId, owner },
          controller.signal,
          previous,
          before,
        );
        if (controller.signal.aborted) return;
        if (!available()) return drop();
        const node = viewport.current;
        if (node && before) scroll.current = { height: node.scrollHeight, top: node.scrollTop };
        else if (!previous || (node && node.scrollHeight - node.scrollTop - node.clientHeight < 24))
          scroll.current = "end";
        previous = next;
        setState({ page: next });
        if (action === "open") {
          requestOpenRoute(agentThreadPath(spaceId, channelId, threadId), true);
          opened.current?.();
        }
      } catch {
        if (!controller.signal.aborted) drop();
      } finally {
        if (session === controller) session = undefined;
      }
    };
    run.current = (action) => void load(action);
    const refresh = () => {
      if (previous) void load("refresh");
    };
    const schedule = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(refresh, 550);
    };
    const changes = (event: Event) => {
      const { space_id, type, payload } = (event as CustomEvent<EventDetail>).detail ?? {};
      if (space_id !== spaceId || payload?.conversation_id !== channelId) return;
      if (event.type === agentThreadEvent && payload.thread_id !== threadId) return;
      if (
        type === "agent_thread.deleted" ||
        type === "conversation.deleted" ||
        payload.removed_user_ids?.includes(account)
      )
        return drop();
      if (type === "agent_thread.updated" || type?.startsWith("conversation.")) {
        cancel();
        void load("refresh");
      } else if (type === "agent_thread.message" || type === "agent_thread.message_updated")
        schedule();
    };
    const visibility = () => {
      if (document.hidden) drop();
      else void load("refresh");
    };
    const interval = window.setInterval(refresh, 30_000);
    window.addEventListener(agentThreadEvent, changes);
    window.addEventListener("misty:space-conversation-event", changes);
    window.addEventListener(apiSessionInvalidEvent, drop);
    window.addEventListener("offline", drop);
    window.addEventListener("focus", refresh);
    document.addEventListener("visibilitychange", visibility);
    void load("refresh");
    return () => {
      disposed = true;
      cancel();
      window.clearInterval(interval);
      window.removeEventListener(agentThreadEvent, changes);
      window.removeEventListener("misty:space-conversation-event", changes);
      window.removeEventListener(apiSessionInvalidEvent, drop);
      window.removeEventListener("offline", drop);
      window.removeEventListener("focus", refresh);
      document.removeEventListener("visibilitychange", visibility);
    };
  }, [account, scope, spaceId, channelId, threadId, owner]);

  useLayoutEffect(() => {
    const node = viewport.current;
    const anchor = scroll.current;
    if (node && anchor)
      node.scrollTop =
        anchor === "end" ? node.scrollHeight : node.scrollHeight - anchor.height + anchor.top;
    scroll.current = undefined;
  }, [page]);

  return (
    <main aria-label="Thread preview" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <FramedBar
        start={
          <>
            {onBack && (
              <IconButton label="Back to threads" onClick={onBack}>
                <ArrowLeft />
              </IconButton>
            )}
            <Text weight="semibold" className="min-w-0">
              {page?.title ?? "Thread preview"}
            </Text>
          </>
        }
      >
        <Badge>Read only</Badge>
        {page && (
          <>
            <IconButton
              label="Copy preview link for this account"
              disabled={!!busy}
              onClick={() => {
                if (!document.hidden && currentLinkedOwner(scope))
                  void copyShareLink(linkedThreadLink(target), "Preview link");
              }}
            >
              <Link2 />
            </IconButton>
            <IconButton
              label="Refresh preview"
              disabled={!!busy}
              onClick={() => run.current("refresh")}
            >
              <RefreshCw />
            </IconButton>
            <IconButton
              label="Open original thread"
              disabled={!!busy}
              onClick={() => run.current("open")}
            >
              <ExternalLink />
            </IconButton>
          </>
        )}
      </FramedBar>
      <Separator />
      {!page ? (
        busy ? (
          <PaneLoading label="Opening thread preview" />
        ) : (
          <ErrorState
            title="Preview unavailable"
            action={{ label: "Retry", onClick: () => run.current("retry") }}
          />
        )
      ) : (
        <div ref={viewport} className="min-h-0 flex-1 overflow-y-auto">
          <div className="mx-auto flex max-w-3xl flex-col gap-3 py-3">
            {page.earlier && (
              <Button
                className="self-center"
                variant="quiet"
                disabled={!!busy}
                onClick={() => run.current("earlier")}
              >
                Load earlier messages
              </Button>
            )}
            {!page.visible.length && <EmptyState title="No messages to preview" />}
            {page.visible.map(({ row, name, text, bot }) => (
              <ChannelMessage
                key={row.id}
                name={name}
                dateTime={row.created_at}
                time={new Date(row.created_at).toLocaleString()}
                avatar={
                  <Avatar size="lg" aria-hidden>
                    <AvatarFallback>{bot ? <Bot /> : <UserRound />}</AvatarFallback>
                  </Avatar>
                }
                badge={row.kind === "comment" ? <Badge>Comment</Badge> : undefined}
              >
                <ChannelMessageText>{text}</ChannelMessageText>
              </ChannelMessage>
            ))}
          </div>
        </div>
      )}
      {page && item?.note}
    </main>
  );
}
