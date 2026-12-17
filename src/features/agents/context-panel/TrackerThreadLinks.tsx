import { useContext, useLayoutEffect, useRef, useState } from "react";
import { Link2 } from "lucide-react";
import { ActivityRow, Button, PrivateThreadLinksDialog } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isMobileApp } from "@/shared/platform/mobile";
import { SideChatAccess } from "@/features/agents/conversations/view/side_chat_drafts";
import {
  trackerItem,
  type TrackerKind,
  type TrackerQuery,
} from "@/features/agents/conversations/ask/linked_tracker_keys";
import {
  privateTrackerLinks,
  trackerOwner,
  type LinkView,
  type LinkCommand,
} from "@/features/agents/conversations/ask/linked_trackers";

type Owner = NonNullable<ReturnType<typeof trackerOwner>>;
function LinkLauncher({ owner, query }: { owner: Owner; query: TrackerQuery }) {
  const [visible, show] = useState(false);
  const [result, setResult] = useState<LinkView>();
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const request = useRef<symbol | null>(null);
  const opener = useRef<HTMLDivElement>(null);
  const forward = "kind" in query;
  function close() {
    request.current = null;
    show(false);
    setResult(undefined);
    setBusy(false);
  }
  useLayoutEffect(() => {
    if (!visible) return;
    const clear = () => {
      if (document.hidden || !owner.current()) close();
    };
    const detach = onSpaceWindowSwitch(close);
    document.addEventListener("visibilitychange", clear);
    window.addEventListener(apiSessionInvalidEvent, close);
    window.addEventListener("focus", clear);
    return () => {
      detach();
      document.removeEventListener("visibilitychange", clear);
      window.removeEventListener(apiSessionInvalidEvent, close);
      window.removeEventListener("focus", clear);
    };
  }, [visible, owner]);
  useLayoutEffect(
    () => () => {
      request.current = null;
    },
    [],
  );
  async function load(command?: LinkCommand) {
    if (request.current) return;
    const id = Symbol();
    request.current = id;
    const current = () =>
      request.current === id &&
      !!opener.current?.isConnected &&
      !opener.current.closest("[hidden],[data-tab-kept]") &&
      !document.hidden;
    show(true);
    setBusy(true);
    setFailed(false);
    setResult(undefined);
    try {
      const view = await privateTrackerLinks(owner, query, current, command);
      if (!current()) return;
      if (command?.kind === "open") close();
      else setResult(view);
    } catch {
      if (current()) setFailed(true);
    } finally {
      if (request.current === id) {
        if (!current() || !owner.current()) close();
        request.current = null;
        setBusy(false);
      }
    }
  }
  const title = forward
    ? "Private threads for " +
      (query.kind !== "pr"
        ? "issue"
        : query.repository.startsWith("gitlab.com/")
          ? "merge request"
          : "pull request") +
      " #" +
      query.number
    : "Linked issues and pull requests";
  return (
    <div ref={opener} className="min-w-0 shrink-0">
      {forward ? (
        <Button size="sm" variant="quiet" icon={Link2} onClick={() => void load()}>
          Link private thread
        </Button>
      ) : (
        <ActivityRow icon={Link2} label={title} onOpen={() => void load()} />
      )}
      {visible && (
        <PrivateThreadLinksDialog
          title={title}
          linked={result?.linked ?? []}
          available={forward ? (result?.available ?? []) : undefined}
          busy={busy}
          failed={failed}
          onAction={(action) => void load(action)}
          onReload={() => void load()}
          onClose={close}
        />
      )}
    </div>
  );
}

function PrivateLinks({ spaceId, query }: { spaceId: string; query: TrackerQuery }) {
  if (!hasTauriInternals() || isMobileApp()) return null;
  const owner = trackerOwner(spaceId);
  if (!owner) return null;
  return (
    <LinkLauncher
      key={JSON.stringify([owner.scope, owner.lifetime, query])}
      owner={owner}
      query={query}
    />
  );
}
export function TrackerThreadLinks({
  spaceId,
  projectId,
  kind,
  item,
}: {
  spaceId?: string;
  projectId?: string;
  kind: TrackerKind;
  item: { number: number; url: string };
}) {
  const query = trackerItem(projectId, kind, item.url, item.number);
  return spaceId && query ? <PrivateLinks spaceId={spaceId} query={query} /> : null;
}
export function ThreadTrackerLinks({
  channelId,
  conversationId,
  agentId,
}: {
  channelId?: string;
  conversationId: string;
  agentId: string;
}) {
  const access = useContext(SideChatAccess);
  const origin = access?.origin;
  if (
    !access?.single ||
    !access.writable ||
    !origin?.projectId ||
    origin.agentId !== agentId ||
    origin.threadId !== conversationId ||
    origin.channelId !== channelId
  )
    return null;
  const { spaceId, projectId, threadId } = origin;
  return <PrivateLinks spaceId={spaceId} query={{ agentId, projectId, threadId, channelId }} />;
}
